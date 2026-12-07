use std::cmp::max;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

use crate::audio::AudioBackend;
use crate::audio::cpal::CpalOutput;
use crate::audio::fdk_aac_decoder::FdkAacDecoder;
use crate::audio::rusty_aac_decoder::RustyAacDecoder;
use crate::audio::gstreamer::{audio_device_prop, audio_sink_element, launch_command};
use crate::store::settings_store;

/// Whether `AVIO_AUDIO_DEBUG` is set: turns on the periodic decoded-rate line for AAC input.
fn audio_debug() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("AVIO_AUDIO_DEBUG").is_some())
}

pub enum AudioOutputMode {
    Music,
    Realtime,
}

/// What `AudioOutput` is fed over stdin: raw PCM, or ADTS-framed AAC that GStreamer decodes
/// itself (DAB+ audio arrives compressed).
#[derive(Clone, Copy, PartialEq, Eq)]
enum AudioInput {
    Pcm,
    Adts,
    AAC,
    MP3,
    FLAC,
    WAV,
    OGG,
    ALAC,
    APE,
}

/// The in-process decoder for ADTS-framed AAC input.
pub enum AudioDecoder {
    FdkAac,
    RustyAac,
}

pub struct AudioOutputOptions {
    pub sample_rate: i32,
    pub channels: i32,
    pub mode: Option<AudioOutputMode>,
    pub device: Option<String>,
}

pub struct AudioOutput {
    backend: AudioBackend,
    decoder: Option<AudioDecoder>,
    fdk_decoder: Option<FdkAacDecoder>,
    rusty_decoder: Option<RustyAacDecoder>,
    // The in-process output, when `backend` is cpal
    cpal: Option<CpalOutput>,
    stop_grace_ms: u64,
    process: Option<tokio::process::Child>,
    stdin: Option<tokio::process::ChildStdin>,
    // A started, idle copy of the pipeline that `flush` swaps in. Only kept when `keep_spare` is set.
    spare: Option<(tokio::process::Child, Option<tokio::process::ChildStdin>)>,
    keep_spare: bool,
    sample_rate: i32,
    channels: i32,
    mode: AudioOutputMode,
    input: AudioInput,
    bytes_written: usize,
    queue: Vec<Vec<u8>>,
    writing: bool,
    write_seq: u64,
    device: Option<String>,
    // Decoded-PCM accounting for the AAC input: when the window began, and frames decoded since
    pcm_stats: Option<(std::time::Instant, u64)>,
}

impl AudioOutput {
    pub fn new(opts: AudioOutputOptions) -> Self {
        let channels = max(1, opts.channels);
        AudioOutput {
            backend: settings_store::snapshot().audio_backend,
            decoder: None,
            fdk_decoder: None,
            rusty_decoder: None,
            cpal: None,
            stop_grace_ms: 500,
            channels,
            mode: opts
                .mode
                .unwrap_or(Self::infer_mode(opts.sample_rate, channels)),
            sample_rate: opts.sample_rate,
            input: AudioInput::Pcm,
            device: opts.device,
            pcm_stats: None,
            process: None,
            stdin: None,
            spare: None,
            keep_spare: false,
            bytes_written: 0,
            queue: vec![],
            writing: false,
            write_seq: 0,
        }
    }

    /// An output that takes ADTS-framed AAC through `write_bytes` instead of PCM through `write`.
    /// Sample rate and channel count come from the stream itself (it can change mid-stream with
    /// DAB+'s SBR), so there is nothing to configure beyond the sink device.
    pub fn new_adts(device: Option<String>, decoder: AudioDecoder) -> Self {
        let mut output = Self::new(AudioOutputOptions {
            sample_rate: 48000,
            channels: 2,
            mode: Some(AudioOutputMode::Music),
            device,
        });
        output.input = AudioInput::Adts;
        output.keep_spare = true;
        match decoder {
            AudioDecoder::FdkAac => output.fdk_decoder = Some(FdkAacDecoder::new()),
            AudioDecoder::RustyAac => output.rusty_decoder = Some(RustyAacDecoder::new()),
        }
        output.decoder = Some(decoder);
        output.backend = AudioBackend::Cpal;
        output
    }

    /// Moves the output to another device. With cpal that happens while it plays; GStreamer needs
    /// `start` again to pick the new device up.
    #[allow(dead_code)]
    pub fn set_device(&mut self, device: Option<String>) {
        if let Some(cpal) = &self.cpal {
            cpal.set_device(device.clone());
        }
        self.device = device;
    }

    pub async fn start(&mut self) {
        self.kill_immediate().await;
        self.cpal = None;

        if self.backend == AudioBackend::Cpal {
            self.start_cpal();
            return;
        }

        self.bytes_written = 0;
        self.queue.clear();
        self.writing = false;
        self.write_seq = 0;

        if let Some((child, stdin)) = self.spawn_pipeline() {
            self.process = Some(child);
            self.stdin = stdin;
        }
        if self.keep_spare && self.spare.is_none() {
            self.spare = self.spawn_pipeline();
        }
    }

    fn start_cpal(&mut self) {
        let buffer_ms = match self.mode {
            AudioOutputMode::Realtime => 80,
            AudioOutputMode::Music => 400,
        };
        match CpalOutput::start(
            self.sample_rate as u32,
            self.channels as u16,
            buffer_ms,
            self.device.clone(),
        ) {
            Ok(output) => self.cpal = Some(output),
            Err(e) => eprintln!("[AudioOutput] cpal failed to start: {e}"),
        }
    }

    /// Drops everything the pipeline has buffered (its queues and the sink's buffer), so the next
    /// audio written is heard right away. gst-launch can't be told to flush, so this swaps in the
    /// spare pipeline, which has long finished starting up, and kills the old one.
    pub async fn flush(&mut self) {
        if let Some(cpal) = &self.cpal {
            cpal.flush();
            return;
        }
        let spare = self.spare.take();
        self.kill_immediate().await;
        match spare {
            Some((child, stdin)) => {
                self.process = Some(child);
                self.stdin = stdin;
            }
            None => {
                if let Some((child, stdin)) = self.spawn_pipeline() {
                    self.process = Some(child);
                    self.stdin = stdin;
                }
            }
        }
        if self.keep_spare {
            self.spare = self.spawn_pipeline();
        }
    }

    // Starts a gst-launch process for this output's pipeline and logs its stderr. The process is
    // killed when dropped.
    fn spawn_pipeline(
        &self,
    ) -> Option<(tokio::process::Child, Option<tokio::process::ChildStdin>)> {
        let os = std::env::consts::OS;
        if os != "macos" && os != "linux" && os != "windows" {
            eprintln!("[AudioOutput] Unsupported platform");
            return None;
        }

        let (cmd, env) = launch_command("gst-launch-1.0");
        let args = self.build_args();

        let mut command = tokio::process::Command::new(&cmd);
        command
            .args(&args)
            .envs(env)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true);

        let mut child = match command.spawn() {
            Ok(c) => c,
            Err(e) => {
                eprintln!("[AudioOutput] Failed to spawn: {e}");
                return None;
            }
        };

        let stdin = child.stdin.take();
        if let Some(stderr) = child.stderr.take() {
            crate::runtime::spawn(async move {
                let mut lines = BufReader::new(stderr).lines();
                while let Ok(Some(line)) = lines.next_line().await {
                    eprintln!("[AudioOutput] STDERR: {}", line.trim());
                }
            });
        }
        Some((child, stdin))
    }

    pub async fn write(&mut self, chunk: Vec<i16>) {
        if let Some(cpal) = &self.cpal {
            cpal.write(&chunk);
            return;
        }
        let proc = self.process.as_mut();
        if proc.is_none() {
            return;
        }

        self.queue
            .push(chunk.iter().flat_map(|&x| x.to_le_bytes()).collect());

        if !self.writing {
            self.flush_queue().await;
        }
    }

    /// Queues already-encoded bytes (ADTS frames) for an output made with `new_adts`.
    pub async fn write_bytes(&mut self, chunk: Vec<u8>) {
        if self.cpal.is_none() && self.process.is_none() {
            return;
        }

        self.queue.push(chunk);

        if !self.writing {
            self.flush_queue().await;
        }
    }

    /// Whether the gst-launch process is still alive (it exits if its pipeline fails, e.g. on a
    /// missing element).
    pub fn is_running(&mut self) -> bool {
        if let Some(cpal) = &self.cpal {
            return cpal.is_running();
        }
        self.process
            .as_mut()
            .is_some_and(|process| matches!(process.try_wait(), Ok(None)))
    }

    pub async fn stop(&mut self) {
        if let Some(cpal) = self.cpal.take() {
            // Let what is queued play out, up to the grace period
            let deadline =
                tokio::time::Instant::now() + std::time::Duration::from_millis(self.stop_grace_ms);
            while cpal.queued() > 0 && tokio::time::Instant::now() < deadline {
                tokio::time::sleep(std::time::Duration::from_millis(10)).await;
            }
            return;
        }
        if self.process.is_none() {
            return;
        }

        // Dropping the spare kills it
        self.spare = None;
        let mut proc = self.process.take().unwrap();
        self.end_stdin().await;

        let result = tokio::time::timeout(
            std::time::Duration::from_millis(self.stop_grace_ms),
            proc.wait(),
        )
        .await;

        match result {
            Ok(Ok(_)) => {
                // Process exited gracefully
            }
            Ok(Err(e)) => {
                eprintln!("Error waiting for audio output process: {:?}", e);
            }
            Err(_) => {
                // Timeout reached, kill the process
                let _ = proc.kill().await;
            }
        }

        self.cleanup();
    }

    #[allow(dead_code)]
    async fn dispose(&mut self) {
        self.kill_immediate().await;
    }

    async fn flush_queue(&mut self) {
        if self.cpal.is_none() && self.process.is_none() {
            self.queue.clear();
            self.writing = false;
            return;
        }
        self.writing = true;

        let chunks: Vec<Vec<u8>> = std::mem::take(&mut self.queue);

        if self.decoder.is_some() {
            let mut pcm_buffer = Vec::<i16>::new();

            for buf in chunks.into_iter().filter(|buf| !buf.is_empty()) {
                match self.decode_adts(&buf) {
                    Ok((pcm, rate, channels)) => {
                        // The cpal queue is sized and clocked for one format: when the stream's
                        // differs (or changes), reopen it, or it drains at the wrong speed
                        if (rate as i32, channels as i32) != (self.sample_rate, self.channels) {
                            eprintln!(
                                "[AudioOutput] AAC stream is {rate} Hz x{channels}, was {} Hz x{}: reopening output",
                                self.sample_rate, self.channels
                            );
                            if !pcm_buffer.is_empty() {
                                if let Some(cpal) = self.cpal.as_ref() {
                                    cpal.write(&pcm_buffer);
                                }
                                pcm_buffer.clear();
                            }
                            self.sample_rate = rate as i32;
                            self.channels = channels as i32;
                            self.start_cpal();
                            if self.cpal.is_none() {
                                self.writing = false;
                                return;
                            }
                        }
                        if audio_debug() {
                            let (since, frames) = self
                                .pcm_stats
                                .get_or_insert_with(|| (std::time::Instant::now(), 0));
                            *frames += (pcm.len() / channels.max(1)) as u64;
                            if since.elapsed() >= std::time::Duration::from_secs(5) {
                                eprintln!(
                                    "[AudioOutput] decoded {:.0} frames/s (stream says {rate} Hz x{channels}, queued {} samples)",
                                    *frames as f64 / since.elapsed().as_secs_f64(),
                                    self.cpal.as_ref().map_or(0, |c| c.queued())
                                );
                                self.pcm_stats = None;
                            }
                        }
                        pcm_buffer.extend(
                            pcm.iter()
                                .map(|&s| (s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16),
                        );
                    }
                    Err(e) => {
                        eprintln!("[AudioOutput] AAC decode failed: {e}");
                    }
                }
            }

            if !pcm_buffer.is_empty() {
                if let Some(cpal) = self.cpal.as_ref() {
                    cpal.write(&pcm_buffer);
                }
            }

            self.writing = false;
            return;
        }

        for buf in chunks {
            let Some(stdin) = self.stdin.as_mut() else {
                break;
            };
            self.bytes_written += buf.len();
            if let Err(e) = stdin.write_all(&buf).await {
                eprintln!("[AudioOutput] stdin write failed: {e} (subprocess likely dead)");
                self.writing = false;
                return;
            }
        }
        self.writing = false;
    }

    // Decodes one ADTS frame with the chosen decoder: interleaved f32 PCM, its rate and channels
    fn decode_adts(&mut self, adts: &[u8]) -> Result<(Vec<f32>, u32, usize), String> {
        match self.decoder.as_ref() {
            Some(AudioDecoder::FdkAac) => self
                .fdk_decoder
                .as_mut()
                .ok_or("FDK decoder missing")?
                .decode(adts),
            Some(AudioDecoder::RustyAac) => self
                .rusty_decoder
                .as_mut()
                .ok_or("rusty_aac decoder missing")?
                .decode(adts),
            None => Err("no AAC decoder set".to_string()),
        }
    }

    fn build_args(&self) -> Vec<String> {
        let is_realtime = matches!(self.mode, AudioOutputMode::Realtime);

        let input_queue_args = if is_realtime {
            vec![
                "queue",
                "max-size-time=40000000",
                "max-size-bytes=0",
                "max-size-buffers=0",
            ]
        } else {
            vec![
                "queue",
                "max-size-time=350000000",
                "max-size-bytes=0",
                "max-size-buffers=0",
            ]
        };

        let output_queue_args = if is_realtime {
            vec![
                "queue",
                "max-size-time=20000000",
                "max-size-bytes=0",
                "max-size-buffers=0",
            ]
        } else {
            vec![
                "queue",
                "max-size-time=200000000",
                "max-size-bytes=0",
                "max-size-buffers=0",
            ]
        };

        let sink = audio_sink_element();

        let mut sink_args: Vec<String> = if is_realtime {
            vec![sink.to_owned(), "sync=false".to_string()]
        } else if sink == "osxaudiosink" {
            vec![sink.to_owned()]
        } else {
            vec![
                sink.to_owned(),
                "buffer-time=300000".to_string(),
                "latency-time=30000".to_string(),
            ]
        };

        if let Some(device) = &self.device {
            sink_args.push(format!("{}={}", audio_device_prop(), device));
        }

        fn p(args: &mut Vec<String>, s: &str) {
            args.push(s.to_string());
        }

        let mut args: Vec<String> = Vec::new();

        p(&mut args, "fdsrc");
        p(&mut args, "fd=0");
        p(&mut args, "!");
        args.extend(input_queue_args.iter().map(|s| s.to_string()));
        p(&mut args, "!");
        match self.input {
            AudioInput::Pcm => {
                p(&mut args, "rawaudioparse");
                p(&mut args, "format=pcm");
                p(&mut args, "pcm-format=s16le");
                args.push(format!("sample-rate={}", self.sample_rate));
                args.push(format!("num-channels={}", self.channels));
            }
            AudioInput::Adts => {
                // The bundled GStreamer is trimmed and has no `playback` plugin, so there is no
                // decodebin to autoplug with - name the decoder each bundle actually ships.
                // faad handles HE-AAC (SBR), which DAB+ commonly uses.
                p(&mut args, "aacparse");
                p(&mut args, "!");
                p(
                    &mut args,
                    if std::env::consts::OS == "macos" {
                        "avdec_aac"
                    } else {
                        "faad"
                    },
                );
            }
            AudioInput::AAC => {
                p(&mut args, "aacparse");
                p(&mut args, "!");
                p(
                    &mut args,
                    if std::env::consts::OS == "macos" {
                        "avdec_aac"
                    } else {
                        "faad"
                    },
                );
            }
            AudioInput::MP3 => {
                p(&mut args, "mpegaudioparse");
                p(&mut args, "!");
                p(
                    &mut args,
                    if std::env::consts::OS == "macos" {
                        "avdec_mp3"
                    } else {
                        "mpg123audiodec"
                    },
                );
            }
            AudioInput::FLAC => {
                p(&mut args, "flacparse");
                p(&mut args, "!");
                p(
                    &mut args,
                    if std::env::consts::OS == "macos" {
                        "avdec_flac"
                    } else {
                        "flacdec"
                    },
                );
            }
            AudioInput::WAV => todo!(),
            AudioInput::OGG => todo!(),
            AudioInput::ALAC => todo!(),
            AudioInput::APE => todo!(),
        }
        p(&mut args, "!");
        p(&mut args, "audioconvert");
        p(&mut args, "!");
        p(&mut args, "audioresample");
        if std::env::consts::OS != "windows" {
            p(&mut args, "!");
            p(&mut args, "audio/x-raw,format=S16LE,rate=48000,channels=2");
        }
        p(&mut args, "!");
        args.extend(output_queue_args.iter().map(|s| s.to_string()));
        p(&mut args, "!");
        args.extend(sink_args);

        args
    }

    fn cleanup(&mut self) {
        self.process = None;
        self.bytes_written = 0;
        self.queue.clear();
        self.writing = false;
        self.write_seq = 0;
    }

    async fn kill_immediate(&mut self) {
        if self.process.is_none() {
            return;
        }

        let mut proc = self.process.take().unwrap();
        self.end_stdin().await;

        let result = proc.kill().await;

        if result.is_err() {
            eprintln!("Failed to kill audio output process: {:?}", result.err());
        }

        self.cleanup();
    }

    async fn end_stdin(&mut self) {
        if let Some(stdin) = self.stdin.as_mut() {
            let _ = stdin.flush().await;
            let _ = stdin.shutdown().await;
        }
        self.stdin = None;
    }

    fn infer_mode(sample_rate: i32, channels: i32) -> AudioOutputMode {
        if channels == 1 || sample_rate <= 24000 {
            AudioOutputMode::Realtime
        } else {
            AudioOutputMode::Music
        }
    }
}
