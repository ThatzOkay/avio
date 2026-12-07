//! The debug switch: verbose diagnostics on stderr, on from the settings at any time, with
//! AVIO_DEBUG=1 or by the saved setting at launch.

use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(false);

pub fn init() {
    let on = std::env::var("AVIO_DEBUG").as_deref() == Ok("1")
        || crate::store::settings_store::snapshot().debug;
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn set_enabled(enabled: bool) {
    ENABLED.store(enabled, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

// Prints like `eprintln!`, but only while debug is on
#[macro_export]
macro_rules! debug_log {
    ($($arg:tt)*) => {
        if $crate::debug::enabled() {
            eprintln!("debug: {}", format_args!($($arg)*));
        }
    };
}
