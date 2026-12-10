//! The debug switch: verbose diagnostics on stderr and in a log file, on from the settings at any
//! time, with AVIO_DEBUG=1 or by the saved setting at launch.
//!
//! It also installs the `log` backend, so what the libraries report (gpui, wgpu, ...) lands in the
//! same two places. AVIO_LOG sets the level (error, warn, info, debug, trace; default info).

use std::{
    fs::{File, OpenOptions},
    io::Write,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

static ENABLED: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<Option<File>> = Mutex::new(None);
static LOGGER: DebugLogger = DebugLogger;

// Next to settings.json
pub fn log_path() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join(env!("CARGO_PKG_NAME"))
            .join("avio-debug.log"),
    )
}

pub fn init() {
    let level = std::env::var("AVIO_LOG")
        .ok()
        .and_then(|level| level.parse().ok())
        .unwrap_or(log::LevelFilter::Info);
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(level);
    }
    let on = std::env::var("AVIO_DEBUG").as_deref() == Ok("1")
        || crate::store::settings_store::snapshot().debug;
    set_enabled(on);
}

pub fn set_enabled(enabled: bool) {
    let mut file = FILE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *file = if enabled { open_log_file() } else { None };
    ENABLED.store(enabled, Ordering::Relaxed);
    if enabled && let Some(path) = log_path() {
        eprintln!("debug: logging to {}", path.display());
    }
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

fn open_log_file() -> Option<File> {
    let path = log_path()?;
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    match OpenOptions::new().create(true).append(true).open(&path) {
        Ok(file) => Some(file),
        Err(error) => {
            eprintln!("Cannot open {}: {error}", path.display());
            None
        }
    }
}

// One line to stderr and to the file; the file is flushed per line so a crash loses nothing
pub fn write_line(line: &str) {
    eprintln!("{line}");
    let mut file = FILE.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(file) = file.as_mut() {
        let _ = writeln!(file, "{line}");
    }
}

struct DebugLogger;

impl log::Log for DebugLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::max_level()
    }

    fn log(&self, record: &log::Record<'_>) {
        // The UI trace keeps its own file and only wants the frame timings
        if record.target() == "gpui_frame_timing" {
            crate::store::perf_store::capture::event(&record.args().to_string());
            return;
        }
        if enabled() && self.enabled(record.metadata()) {
            write_line(&format!(
                "{} {}: {}",
                record.level(),
                record.target(),
                record.args()
            ));
        }
    }

    fn flush(&self) {}
}

// Prints like `eprintln!`, but only while debug is on
#[macro_export]
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if $crate::debug::enabled() {
            $crate::debug::write_line(&format!("debug: {}", format_args!($($arg)*)));
        }
    };
}
