use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering},
};
use std::time::Duration;

use gpui::{Context, Entity, EventEmitter, Global};
use serde_json::{Value, json};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
use tokio::sync::mpsc;
use tokio::time;

use crate::runtime;

pub mod capture;

const ENV_VAR: &str = "AVIO_PERF";
const SAMPLE_INTERVAL: Duration = Duration::from_secs(1);
const MIB: f64 = 1024.0 * 1024.0;

// Numbers for the performance overlay. Only sampled while it is switched on: with AVIO_PERF=1 or the
// perf setting at launch, or from the settings at any time.
pub struct PerfStore {
    enabled: bool,
    stats: Value,
}

impl Default for PerfStore {
    fn default() -> Self {
        Self {
            enabled: std::env::var(ENV_VAR).as_deref() == Ok("1")
                || crate::store::settings_store::snapshot().perf,
            stats: Value::Null,
        }
    }
}

pub struct AppPerfStore(pub Entity<PerfStore>);

impl Global for AppPerfStore {}

static REPLIES: OnceLock<mpsc::UnboundedSender<Value>> = OnceLock::new();
// Which sampler is the current one, so a stopped one ends and a restarted one doesn't double up
static SAMPLER: AtomicU64 = AtomicU64::new(0);

// Sent when the overlay is switched on or off
pub struct PerfToggled;

impl EventEmitter<PerfToggled> for PerfStore {}

impl PerfStore {
    pub fn enabled(&self) -> bool {
        self.enabled
    }

    pub fn stats(&self) -> Value {
        self.stats.clone()
    }

    // Call once when the store is created: starts the sampler when enabled and applies its
    // numbers on the UI thread
    pub fn init(&self, cx: &mut Context<Self>) {
        capture::init();
        let (tx, mut replies) = mpsc::unbounded_channel();
        REPLIES
            .set(tx)
            .unwrap_or_else(|_| panic!("PerfStore::init called twice"));

        cx.spawn(async move |this, cx| {
            while let Some(stats) = replies.recv().await {
                if this.update(cx, |store, cx| store.apply(stats, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        if self.enabled {
            start_sampler();
        }
    }

    // Switches the overlay on or off while the app runs
    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.enabled == enabled {
            return;
        }
        self.enabled = enabled;
        if enabled {
            start_sampler();
        } else {
            // Ends the running sampler
            SAMPLER.fetch_add(1, Ordering::SeqCst);
            self.stats = Value::Null;
        }
        cx.emit(PerfToggled);
        cx.notify();
    }

    fn apply(&mut self, stats: Value, cx: &mut Context<Self>) {
        capture::event("perf_apply notify");
        self.stats = stats;
        cx.notify();
    }
}

// The hottest thermal zone in °C, if the system exposes any
fn temperature() -> Option<f64> {
    std::fs::read_dir("/sys/class/thermal")
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("thermal_zone"))
        .filter_map(|e| std::fs::read_to_string(e.path().join("temp")).ok())
        .filter_map(|t| t.trim().parse::<f64>().ok())
        .map(|millidegrees| millidegrees / 1000.0)
        .reduce(f64::max)
}

// Current frequency of the first core in MHz, if cpufreq is available
fn cpu_mhz() -> Option<f64> {
    let khz =
        std::fs::read_to_string("/sys/devices/system/cpu/cpu0/cpufreq/scaling_cur_freq").ok()?;
    Some(khz.trim().parse::<f64>().ok()? / 1000.0)
}

fn start_sampler() {
    let id = SAMPLER.fetch_add(1, Ordering::SeqCst) + 1;
    runtime::spawn(sample(id));
}

async fn sample(id: u64) {
    let Ok(pid) = sysinfo::get_current_pid() else {
        eprintln!("perf: can't tell which process this is");
        return;
    };
    let process_kind = ProcessRefreshKind::nothing().with_cpu().with_memory();
    let Ok(mut system) = System::new() else {
        eprintln!("perf: can't read system info");
        return;
    };
    let mut tick = time::interval(SAMPLE_INTERVAL);

    loop {
        tick.tick().await;
        if SAMPLER.load(Ordering::SeqCst) != id {
            return;
        }
        system.refresh_cpu_usage();
        system.refresh_memory();
        system.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, process_kind);

        let process = system.process(pid);
        let stats = json!({
            // Whole machine, 0-100
            "cpu": system.global_cpu_usage(),
            // This app; 100 is one fully used core, so it can go past that on a multi-core CPU
            "processCpu": process.map(|p| p.cpu_usage()),
            "cores": system.cpus().len(),
            "processMemoryMb": process.map(|p| p.memory() as f64 / MIB),
            "usedMemoryMb": system.used_memory() as f64 / MIB,
            "totalMemoryMb": system.total_memory() as f64 / MIB,
            "load": System::load_average().ok().map(|l| l.one),
            "cpuMhz": cpu_mhz(),
            "temperature": temperature(),
        });

        if capture::enabled() {
            capture::event(&format!("perf_sample {stats}"));
        }

        let Some(replies) = REPLIES.get() else { return };
        if replies.send(stats).is_err() {
            // The store is gone, nothing left to sample for
            return;
        }
    }
}
