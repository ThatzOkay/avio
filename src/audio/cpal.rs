//! In-process audio through cpal. A stream lives on its own thread (cpal streams aren't `Send`) and
//! can be pointed at another device while it runs: the queued audio stays where it is and only the
//! device stream is rebuilt, so switching output or input never respawns anything.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpvc::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpvc::cpal::{self, FromSample, Host, Sample, SampleFormat, SizedSample, Stream, StreamConfig};

// cpvc's own `Device` shadows cpal's in its re-export, so name cpal's through the host
type Device = <Host as HostTrait>::Device;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Output,
    Input,
}

enum Command {
    SetDevice(Option<String>),
    // The device went away or errored: build the stream again for the current device
    Rebuild,
    Stop,
}

struct Registered {
    id: u64,
    direction: Direction,
    // Outputs and inputs started without a device follow the global selection below
    follows_global: bool,
    commands: Sender<Command>,
}

static OUTPUT_DEVICE: Mutex<Option<String>> = Mutex::new(None);
static INPUT_DEVICE: Mutex<Option<String>> = Mutex::new(None);
static REGISTRY: Mutex<Vec<Registered>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU64 = AtomicU64::new(1);

fn global_device(direction: Direction) -> &'static Mutex<Option<String>> {
    match direction {
        Direction::Output => &OUTPUT_DEVICE,
        Direction::Input => &INPUT_DEVICE,
    }
}

fn selected(direction: Direction) -> Option<String> {
    global_device(direction)
        .lock()
        .expect("audio device lock poisoned")
        .clone()
}

fn select(direction: Direction, name: Option<String>) {
    *global_device(direction)
        .lock()
        .expect("audio device lock poisoned") = name.clone();
    for entry in REGISTRY.lock().expect("audio registry poisoned").iter() {
        if entry.direction == direction && entry.follows_global {
            let _ = entry.commands.send(Command::SetDevice(name.clone()));
        }
    }
}

/// Points every output that follows the global selection (the ones started without a device of
/// their own) at `name`, or at the system default for `None`, without interrupting them.
pub fn set_output_device(name: Option<String>) {
    select(Direction::Output, name);
}

/// Same as `set_output_device`, for captures.
#[allow(dead_code)]
pub fn set_input_device(name: Option<String>) {
    select(Direction::Input, name);
}

pub fn output_device_names() -> Vec<String> {
    device_names(Direction::Output)
}

#[allow(dead_code)]
pub fn input_device_names() -> Vec<String> {
    device_names(Direction::Input)
}

fn device_names(direction: Direction) -> Vec<String> {
    let host = cpal::default_host();
    let devices = match direction {
        Direction::Output => host.output_devices(),
        Direction::Input => host.input_devices(),
    };
    devices
        .map(|devices| devices.map(|device| device.to_string()).collect())
        .unwrap_or_default()
}

// The named device, or the system default when there is no name or it isn't there any more
fn find_device(host: &Host, name: Option<&str>, direction: Direction) -> Option<Device> {
    let default = || match direction {
        Direction::Output => host.default_output_device(),
        Direction::Input => host.default_input_device(),
    };
    let Some(name) = name else {
        return default();
    };
    let devices = match direction {
        Direction::Output => host.output_devices(),
        Direction::Input => host.input_devices(),
    };
    devices
        .ok()
        .and_then(|mut devices| devices.find(|device| device.to_string() == name))
        .or_else(|| {
            eprintln!("[cpal] device {name:?} not found, using the default");
            default()
        })
}

fn register(direction: Direction, follows_global: bool, commands: Sender<Command>) -> u64 {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    REGISTRY
        .lock()
        .expect("audio registry poisoned")
        .push(Registered {
            id,
            direction,
            follows_global,
            commands,
        });
    id
}

fn unregister(id: u64) {
    REGISTRY
        .lock()
        .expect("audio registry poisoned")
        .retain(|entry| entry.id != id);
}

fn set_follows_global(id: u64, follows_global: bool) {
    if let Some(entry) = REGISTRY
        .lock()
        .expect("audio registry poisoned")
        .iter_mut()
        .find(|entry| entry.id == id)
    {
        entry.follows_global = follows_global;
    }
}

// Owns the device stream: builds it, and builds it again for each command until told to stop
fn run_stream(
    mut build: impl FnMut(Option<&str>) -> Result<Stream, String>,
    mut device: Option<String>,
    commands: Receiver<Command>,
    ready: Sender<Result<(), String>>,
    alive: Arc<AtomicBool>,
) {
    let mut stream = match build(device.as_deref()) {
        Ok(stream) => {
            alive.store(true, Ordering::Relaxed);
            let _ = ready.send(Ok(()));
            Some(stream)
        }
        Err(e) => {
            let _ = ready.send(Err(e));
            return;
        }
    };

    while let Ok(command) = commands.recv() {
        match command {
            Command::Stop => break,
            Command::SetDevice(next) => {
                device = next;
            }
            Command::Rebuild => {}
        }
        // Release the old stream first: some devices only open once
        drop(stream.take());
        alive.store(false, Ordering::Relaxed);
        match build(device.as_deref()) {
            Ok(next) => {
                alive.store(true, Ordering::Relaxed);
                stream = Some(next);
            }
            Err(e) => eprintln!("[cpal] switching device failed: {e}"),
        }
    }
    alive.store(false, Ordering::Relaxed);
}

// Starts `run_stream` on its own thread and waits for the first stream to come up
fn spawn_stream(
    direction: Direction,
    device: Option<String>,
    build: impl FnMut(Option<&str>) -> Result<Stream, String> + Send + 'static,
    commands: (Sender<Command>, Receiver<Command>),
    alive: Arc<AtomicBool>,
) -> Result<u64, String> {
    let (commands_tx, commands_rx) = commands;
    let follows_global = device.is_none();
    let initial = device.or_else(|| selected(direction));
    let (ready_tx, ready_rx) = mpsc::channel();

    std::thread::Builder::new()
        .name("cpal-stream".into())
        .spawn(move || run_stream(build, initial, commands_rx, ready_tx, alive))
        .map_err(|e| e.to_string())?;

    match ready_rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(())) => Ok(register(direction, follows_global, commands_tx)),
        Ok(Err(e)) => Err(e),
        Err(_) => Err("timed out opening the audio device".to_string()),
    }
}

struct Shared {
    queue: Mutex<VecDeque<i16>>,
    // Samples (all channels) the queue may hold; the oldest are dropped beyond it
    capacity: usize,
    sample_rate: u32,
    channels: usize,
}

/// Interleaved i16 PCM out to a device, at whatever format the device wants.
pub struct CpalOutput {
    shared: Arc<Shared>,
    commands: Sender<Command>,
    alive: Arc<AtomicBool>,
    id: u64,
}

impl CpalOutput {
    /// `buffer_ms` bounds how much audio may wait in the queue. `device` pins this output to a
    /// device; with `None` it follows `set_output_device`.
    pub fn start(
        sample_rate: u32,
        channels: u16,
        buffer_ms: u32,
        device: Option<String>,
    ) -> Result<Self, String> {
        let capacity =
            (sample_rate as usize * channels as usize * buffer_ms as usize / 1000).max(1);
        let shared = Arc::new(Shared {
            queue: Mutex::new(VecDeque::with_capacity(capacity)),
            capacity,
            sample_rate,
            channels: channels as usize,
        });
        let (commands_tx, commands_rx) = mpsc::channel();
        let alive = Arc::new(AtomicBool::new(false));

        let build = {
            let shared = shared.clone();
            let error_commands = commands_tx.clone();
            move |name: Option<&str>| build_output(&shared, name, error_commands.clone())
        };
        let id = spawn_stream(
            Direction::Output,
            device,
            build,
            (commands_tx.clone(), commands_rx),
            alive.clone(),
        )?;

        Ok(Self {
            shared,
            commands: commands_tx,
            alive,
            id,
        })
    }

    pub fn write(&self, samples: &[i16]) {
        let mut queue = self.shared.queue.lock().expect("audio queue poisoned");
        queue.extend(samples.iter().copied());
        let excess = queue.len().saturating_sub(self.shared.capacity);
        if excess > 0 {
            // Whole frames only, or the channels would swap places
            let excess = excess.div_ceil(self.shared.channels) * self.shared.channels;
            let len = queue.len();
            queue.drain(..excess.min(len));
        }
    }

    /// Drops everything queued, so what is written next is heard right away.
    pub fn flush(&self) {
        self.shared
            .queue
            .lock()
            .expect("audio queue poisoned")
            .clear();
    }

    /// Samples still waiting to be played.
    pub fn queued(&self) -> usize {
        self.shared
            .queue
            .lock()
            .expect("audio queue poisoned")
            .len()
    }

    /// Whether a device stream is currently open (not while it is being switched or after it failed).
    pub fn is_running(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    /// Moves this output to another device while it plays. `None` follows the global selection again.
    pub fn set_device(&self, device: Option<String>) {
        set_follows_global(self.id, device.is_none());
        let device = device.or_else(|| selected(Direction::Output));
        let _ = self.commands.send(Command::SetDevice(device));
    }
}

impl Drop for CpalOutput {
    fn drop(&mut self) {
        unregister(self.id);
        let _ = self.commands.send(Command::Stop);
    }
}

fn build_output(
    shared: &Arc<Shared>,
    name: Option<&str>,
    error_commands: Sender<Command>,
) -> Result<Stream, String> {
    let host = cpal::default_host();
    let device = find_device(&host, name, Direction::Output).ok_or("no audio output device")?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("no output config: {e}"))?;
    let format = supported.sample_format();
    let mut config = supported.config();

    // Use the stream's own rate when the device offers it in the same format, so nothing is resampled
    if let Ok(mut ranges) = device.supported_output_configs() {
        if ranges.any(|range| {
            range.sample_format() == format
                && range.channels() == config.channels
                && range.min_sample_rate() <= shared.sample_rate
                && shared.sample_rate <= range.max_sample_rate()
        }) {
            config.sample_rate = shared.sample_rate;
        }
    }

    let stream = match format {
        SampleFormat::F32 => output_stream::<f32>(&device, config, shared, error_commands),
        SampleFormat::I16 => output_stream::<i16>(&device, config, shared, error_commands),
        SampleFormat::I32 => output_stream::<i32>(&device, config, shared, error_commands),
        SampleFormat::U16 => output_stream::<u16>(&device, config, shared, error_commands),
        other => Err(format!("unsupported output sample format {other:?}")),
    }?;
    stream
        .start()
        .map_err(|e| format!("starting the stream: {e}"))?;
    Ok(stream)
}

fn output_stream<T>(
    device: &Device,
    config: StreamConfig,
    shared: &Arc<Shared>,
    error_commands: Sender<Command>,
) -> Result<Stream, String>
where
    T: SizedSample + FromSample<f32> + Send + 'static,
{
    let shared = shared.clone();
    let mut converter = Converter::new(
        shared.channels,
        shared.sample_rate,
        config.channels as usize,
        config.sample_rate,
    );
    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                // A writer holds the lock for a moment at most: play silence for this period
                // rather than block the audio thread
                match shared.queue.try_lock() {
                    Ok(mut queue) => converter.fill(&mut queue, data),
                    Err(_) => data.fill(T::from_sample(0.0f32)),
                }
            },
            move |e| {
                eprintln!("[cpal] output stream error: {e}");
                let _ = error_commands.send(Command::Rebuild);
            },
            None,
        )
        .map_err(|e| format!("opening the output stream: {e}"))
}

// Turns the queued source frames into the device's channel count and rate: linear resampling and
// a simple channel mapping, which is plenty for what has to play here.
struct Converter {
    src_channels: usize,
    dst_channels: usize,
    // Source frames consumed per output frame
    step: f64,
    frac: f64,
    prev: Vec<f32>,
    next: Vec<f32>,
}

impl Converter {
    fn new(src_channels: usize, src_rate: u32, dst_channels: usize, dst_rate: u32) -> Self {
        Self {
            src_channels,
            dst_channels,
            step: f64::from(src_rate) / f64::from(dst_rate),
            // Starts needing a frame
            frac: 1.0,
            prev: vec![0.0; src_channels],
            next: vec![0.0; src_channels],
        }
    }

    // Moves on to the source frames around the current position; false when the queue ran dry
    fn advance(&mut self, queue: &mut VecDeque<i16>) -> bool {
        while self.frac >= 1.0 {
            if queue.len() < self.src_channels {
                return false;
            }
            std::mem::swap(&mut self.prev, &mut self.next);
            for sample in self.next.iter_mut() {
                *sample = f32::from(queue.pop_front().unwrap_or(0)) / 32768.0;
            }
            self.frac -= 1.0;
        }
        true
    }

    fn mix(&self, channel: usize, t: f32) -> f32 {
        let at = |c: usize| self.prev[c] * (1.0 - t) + self.next[c] * t;
        if self.src_channels == self.dst_channels {
            at(channel)
        } else if self.src_channels == 1 {
            at(0)
        } else if self.dst_channels == 1 {
            (0..self.src_channels).map(at).sum::<f32>() / self.src_channels as f32
        } else {
            at(channel % self.src_channels)
        }
    }

    fn fill<T: SizedSample + FromSample<f32>>(&mut self, queue: &mut VecDeque<i16>, out: &mut [T]) {
        for frame in out.chunks_mut(self.dst_channels) {
            if !self.advance(queue) {
                frame.fill(T::from_sample(0.0f32));
                continue;
            }
            let t = self.frac as f32;
            for (channel, slot) in frame.iter_mut().enumerate() {
                *slot = T::from_sample(self.mix(channel, t));
            }
            self.frac += self.step;
        }
    }
}

/// Interleaved i16 PCM in from a device. The device has to offer exactly the requested rate and
/// channel count: nothing is resampled on the way in.
#[allow(dead_code)]
pub struct CpalInput {
    commands: Sender<Command>,
    alive: Arc<AtomicBool>,
    id: u64,
}

#[allow(dead_code)]
impl CpalInput {
    /// `on_data` is called on the audio thread with each captured buffer: keep it short.
    pub fn start(
        sample_rate: u32,
        channels: u16,
        device: Option<String>,
        on_data: impl Fn(&[i16]) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let on_data: Arc<dyn Fn(&[i16]) + Send + Sync> = Arc::new(on_data);
        let (commands_tx, commands_rx) = mpsc::channel();
        let alive = Arc::new(AtomicBool::new(false));

        let build = {
            let error_commands = commands_tx.clone();
            move |name: Option<&str>| {
                build_input(
                    sample_rate,
                    channels,
                    name,
                    on_data.clone(),
                    error_commands.clone(),
                )
            }
        };
        let id = spawn_stream(
            Direction::Input,
            device,
            build,
            (commands_tx.clone(), commands_rx),
            alive.clone(),
        )?;

        Ok(Self {
            commands: commands_tx,
            alive,
            id,
        })
    }

    pub fn is_running(&self) -> bool {
        self.alive.load(Ordering::Relaxed)
    }

    /// Moves this capture to another device while it runs. `None` follows the global selection again.
    pub fn set_device(&self, device: Option<String>) {
        set_follows_global(self.id, device.is_none());
        let device = device.or_else(|| selected(Direction::Input));
        let _ = self.commands.send(Command::SetDevice(device));
    }
}

impl Drop for CpalInput {
    fn drop(&mut self) {
        unregister(self.id);
        let _ = self.commands.send(Command::Stop);
    }
}

fn build_input(
    sample_rate: u32,
    channels: u16,
    name: Option<&str>,
    on_data: Arc<dyn Fn(&[i16]) + Send + Sync>,
    error_commands: Sender<Command>,
) -> Result<Stream, String> {
    let host = cpal::default_host();
    let device = find_device(&host, name, Direction::Input).ok_or("no audio input device")?;
    let range = device
        .supported_input_configs()
        .map_err(|e| format!("no input config: {e}"))?
        .find(|range| {
            range.channels() == channels
                && range.min_sample_rate() <= sample_rate
                && sample_rate <= range.max_sample_rate()
        })
        .ok_or_else(|| {
            format!("the input device has no {channels} channel {sample_rate} Hz mode")
        })?;
    let format = range.sample_format();
    let config = range
        .try_with_sample_rate(sample_rate)
        .ok_or("the input device rejected the sample rate")?
        .config();

    let stream = match format {
        SampleFormat::F32 => input_stream::<f32>(&device, config, on_data, error_commands),
        SampleFormat::I16 => input_stream::<i16>(&device, config, on_data, error_commands),
        SampleFormat::I32 => input_stream::<i32>(&device, config, on_data, error_commands),
        SampleFormat::U16 => input_stream::<u16>(&device, config, on_data, error_commands),
        other => Err(format!("unsupported input sample format {other:?}")),
    }?;
    stream
        .start()
        .map_err(|e| format!("starting the stream: {e}"))?;
    Ok(stream)
}

fn input_stream<T>(
    device: &Device,
    config: StreamConfig,
    on_data: Arc<dyn Fn(&[i16]) + Send + Sync>,
    error_commands: Sender<Command>,
) -> Result<Stream, String>
where
    T: SizedSample + Send + 'static,
    i16: FromSample<T>,
{
    let mut converted: Vec<i16> = Vec::new();
    device
        .build_input_stream(
            config,
            move |data: &[T], _| {
                converted.clear();
                converted.extend(data.iter().map(|&sample| i16::from_sample(sample)));
                on_data(&converted);
            },
            move |e| {
                eprintln!("[cpal] input stream error: {e}");
                let _ = error_commands.send(Command::Rebuild);
            },
            None,
        )
        .map_err(|e| format!("opening the input stream: {e}"))
}
