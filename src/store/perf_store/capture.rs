//! Opt-in, bounded UI diagnostics. Disk writes run outside the UI thread.
use std::{
    fs::File,
    io::{BufWriter, Write},
    sync::{
        OnceLock,
        atomic::{AtomicU64, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
    time::{Instant, SystemTime, UNIX_EPOCH},
};

static SINK: OnceLock<SyncSender<String>> = OnceLock::new();
static LOGGER: FrameLogger = FrameLogger;
static ORIGIN: OnceLock<Instant> = OnceLock::new();
static DROPPED: AtomicU64 = AtomicU64::new(0);

pub fn init() {
    let Some(path) = std::env::var_os("AVIO_UI_TRACE") else {
        return;
    };
    let file = match File::create(path) {
        Ok(file) => file,
        Err(error) => {
            eprintln!("Cannot open AVIO_UI_TRACE: {error}");
            return;
        }
    };
    let (tx, rx) = sync_channel::<String>(2048);
    std::thread::Builder::new()
        .name("ui-trace".into())
        .spawn(move || {
            let mut file = BufWriter::new(file);
            while let Ok(line) = rx.recv() {
                if writeln!(file, "{line}").and_then(|_| file.flush()).is_err() {
                    break;
                }
            }
        })
        .expect("Failed to start UI trace writer");
    let _ = ORIGIN.set(Instant::now());
    let _ = SINK.set(tx);
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(log::LevelFilter::Info);
    }
    event("trace_start");
}

pub fn enabled() -> bool {
    SINK.get().is_some()
}

pub fn event(message: &str) {
    if let Some(sink) = SINK.get() {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros();
        // Never block the foreground executor when the capture cannot keep up.
        let elapsed = ORIGIN
            .get()
            .map_or(0, |origin| origin.elapsed().as_micros());
        let dropped = DROPPED.load(Ordering::Relaxed);
        if sink
            .try_send(format!(
                "{timestamp} elapsed_us={elapsed} dropped={dropped} {message}"
            ))
            .is_err()
        {
            DROPPED.fetch_add(1, Ordering::Relaxed);
        }
    }
}

pub struct Span {
    name: &'static str,
    start: Option<Instant>,
}

impl Span {
    pub fn new(name: &'static str) -> Self {
        let start = enabled().then(Instant::now);
        if start.is_some() {
            event(&format!("{name} begin"));
        }
        Self { name, start }
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        if let Some(start) = self.start {
            event(&format!(
                "{} end duration_us={}",
                self.name,
                start.elapsed().as_micros()
            ));
        }
    }
}

struct FrameLogger;
impl log::Log for FrameLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.target() == "gpui_frame_timing"
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            event(&record.args().to_string());
        }
    }
    fn flush(&self) {}
}
