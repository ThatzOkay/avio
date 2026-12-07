use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use gpui::{App, Context, Entity, Global};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::audio::AudioBackend;
use crate::commands::{self, Commands};
use crate::settings_setter;
use crate::radio::dab::DabStation;
use crate::theme::DEFAULT_SEED;

const SAVE_DEBOUNCE_MS: u64 = 500;

// TODO: take this from the radio::fm module once it is ported; placeholder (kHz) until then
const DEFAULT_FM_FREQUENCY_KHZ: u32 = 87_500;

// Persisted settings. Unknown or missing keys fall back to the defaults, so the file can grow over time
#[derive(Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppSettings {
    pub master_volume: u8,
    pub default_sound_device: String,
    pub default_input_device: String,
    // What plays and records audio, see `AudioBackend`
    pub audio_backend: AudioBackend,
    pub brightness: u32,
    pub dark: bool,
    pub seed: String,
    // Android Auto session
    pub ao_resolution: String,
    pub ao_framerate: String,
    pub ao_dpi: f64,
    // Pick the dpi from the video tier and the screen size (see video_tier), ignoring `ao_dpi`
    pub ao_dpi_auto: bool,
    pub ao_view_area_top: u32,
    pub ao_view_area_bottom: u32,
    pub ao_view_area_left: u32,
    pub ao_view_area_right: u32,
    pub ao_safe_area_top: u32,
    pub ao_safe_area_bottom: u32,
    pub ao_safe_area_left: u32,
    pub ao_safe_area_right: u32,
    // Window
    pub kiosk: bool,
    // Shows the performance overlay, like AVIO_PERF=1
    pub perf: bool,
    // Verbose diagnostics on stderr, like AVIO_DEBUG=1
    pub debug: bool,
    // "" = host/panel default. See `window::display_mode`.
    pub display_mode: String,
    // Radio: "fm" or "dab", the last mode that was open
    pub radio_mode: String,
    pub fm_frequency: u32,
    pub fm_favorites: Vec<u32>,
    pub dab_stations: Vec<DabStation>,
    pub dab_favorites: Vec<Option<DabStation>>,
    pub dab_last: Option<DabStation>,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            master_volume: 0,
            default_sound_device: String::new(),
            default_input_device: String::new(),
            audio_backend: AudioBackend::default(),
            brightness: 0,
            dark: false,
            seed: DEFAULT_SEED.to_string(),
            ao_resolution: "auto".to_string(),
            ao_framerate: "60".to_string(),
            ao_dpi: 160.0,
            ao_dpi_auto: true,
            ao_view_area_top: 0,
            ao_view_area_bottom: 0,
            ao_view_area_left: 0,
            ao_view_area_right: 0,
            ao_safe_area_top: 0,
            ao_safe_area_bottom: 0,
            ao_safe_area_left: 0,
            ao_safe_area_right: 0,
            kiosk: false,
            perf: false,
            debug: false,
            display_mode: String::new(),
            radio_mode: "fm".to_string(),
            fm_frequency: DEFAULT_FM_FREQUENCY_KHZ,
            fm_favorites: Vec::new(),
            dab_stations: Vec::new(),
            dab_favorites: Vec::new(),
            dab_last: None,
        }
    }
}

static SETTINGS: Mutex<Option<AppSettings>> = Mutex::new(None);
static SAVE_GENERATION: AtomicU64 = AtomicU64::new(0);

fn settings_path() -> Option<PathBuf> {
    Some(
        dirs::config_dir()?
            .join(env!("CARGO_PKG_NAME"))
            .join("settings.json"),
    )
}

// Call once at startup, before the globals that read the settings (`Theme`, `SettingsStore`) are created
pub fn load() {
    let loaded = settings_path()
        .and_then(|path| match std::fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                eprintln!("settings: reading {}: {e}", path.display());
                None
            }
        })
        .and_then(|text| {
            serde_json::from_str(&text)
                .inspect_err(|e| eprintln!("settings: ignoring malformed file: {e}"))
                .ok()
        })
        .unwrap_or_default();
    *SETTINGS.lock().expect("settings lock poisoned") = Some(loaded);
}

pub fn snapshot() -> AppSettings {
    SETTINGS
        .lock()
        .expect("settings lock poisoned")
        .get_or_insert_with(AppSettings::default)
        .clone()
}

// Changes the settings and schedules a save once things have been quiet for SAVE_DEBOUNCE_MS.
// Needs a Tokio runtime context (main enters one before starting GPUI).
pub fn update(change: impl FnOnce(&mut AppSettings)) {
    change(
        SETTINGS
            .lock()
            .expect("settings lock poisoned")
            .get_or_insert_with(AppSettings::default),
    );

    let generation = SAVE_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(SAVE_DEBOUNCE_MS)).await;
        // A newer update superseded this one
        if SAVE_GENERATION.load(Ordering::SeqCst) != generation {
            return;
        }
        if let Err(e) = save(snapshot()).await {
            eprintln!("settings: save failed: {e}");
        }
    });
}

async fn save(settings: AppSettings) -> Result<(), String> {
    let path = settings_path().ok_or("no config directory on this platform")?;
    let dir = path.parent().ok_or("settings path has no parent")?;
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| e.to_string())?;

    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    // Write beside the target and rename, so a crash can't leave a half-written file
    let tmp = path.with_extension("json.tmp");
    tokio::fs::write(&tmp, text)
        .await
        .map_err(|e| e.to_string())?;
    tokio::fs::rename(&tmp, &path)
        .await
        .map_err(|e| e.to_string())
}

// Live settings state for the UI, registered as a GPUI global: read it with `SettingsStore::get(cx)`.
// Setters change the state, persist it and refresh the windows.
pub struct SettingsStore {
    pub master_volume: u8,
    pub default_sound_device: String,
    pub default_input_device: String,
    pub audio_devices: Vec<String>,
    pub input_devices: Vec<String>,
    pub brightness: u32,
    pub kiosk: bool,
    pub perf: bool,
    pub debug: bool,
    pub display_mode: String,
    pub display_modes: Vec<String>,
    pub ao_resolution: String,
    pub ao_framerate: String,
    pub ao_dpi: f64,
    pub ao_dpi_auto: bool,
    pub ao_view_area_top: u32,
    pub ao_view_area_bottom: u32,
    pub ao_view_area_left: u32,
    pub ao_view_area_right: u32,
    pub ao_safe_area_top: u32,
    pub ao_safe_area_bottom: u32,
    pub ao_safe_area_left: u32,
    pub ao_safe_area_right: u32,
}

// What the worker (commands.rs) reports back after reading the system
pub enum Reply {
    Volume(u8),
    Brightness(u32),
    DefaultSoundDevice(String),
    DefaultInputDevice(String),
    AudioDevices(Vec<String>),
    InputDevices(Vec<String>),
}

static REPLIES: OnceLock<mpsc::UnboundedSender<Reply>> = OnceLock::new();

// Called by the worker from any thread; never blocks. `SettingsStore::init` applies them on the UI thread.
pub fn reply(reply: Reply) {
    let Some(replies) = REPLIES.get() else {
        eprintln!("settings: reply before the store was initialised");
        return;
    };
    if replies.send(reply).is_err() {
        eprintln!("settings: reply channel closed");
    }
}

// Global handle to the store entity, like `AppRouter`: observe the entity to re-render on changes
pub struct AppSettingsStore(pub Entity<SettingsStore>);

impl Global for AppSettingsStore {}

// The current settings state, for use in render code
pub fn settings(cx: &App) -> &SettingsStore {
    cx.global::<AppSettingsStore>().0.read(cx)
}

// Change the store through its setters: `with_settings(cx, |s, cx| s.set_kiosk(true, cx))`
pub fn with_settings<R>(
    cx: &mut App,
    change: impl FnOnce(&mut SettingsStore, &mut Context<SettingsStore>) -> R,
) -> R {
    let store = cx.global::<AppSettingsStore>().0.clone();

    store.update(cx, change)
}

impl Default for SettingsStore {
    fn default() -> Self {
        let saved = snapshot();
        Self {
            master_volume: saved.master_volume,
            default_sound_device: saved.default_sound_device,
            default_input_device: saved.default_input_device,
            audio_devices: Vec::new(),
            input_devices: Vec::new(),
            brightness: saved.brightness,
            kiosk: saved.kiosk,
            perf: saved.perf,
            debug: saved.debug,
            display_mode: saved.display_mode,
            display_modes: crate::window::display_mode::list_host_output_modes(),
            ao_resolution: saved.ao_resolution,
            ao_framerate: saved.ao_framerate,
            ao_dpi: saved.ao_dpi,
            ao_dpi_auto: saved.ao_dpi_auto,
            ao_view_area_top: saved.ao_view_area_top,
            ao_view_area_bottom: saved.ao_view_area_bottom,
            ao_view_area_left: saved.ao_view_area_left,
            ao_view_area_right: saved.ao_view_area_right,
            ao_safe_area_top: saved.ao_safe_area_top,
            ao_safe_area_bottom: saved.ao_safe_area_bottom,
            ao_safe_area_left: saved.ao_safe_area_left,
            ao_safe_area_right: saved.ao_safe_area_right,
        }
    }
}

impl SettingsStore {
    pub fn set_master_volume(&mut self, value: u8, cx: &mut Context<Self>) {
        let value = value.min(100);
        self.master_volume = value;
        update(|s| s.master_volume = value);
        cx.notify();
        commands::send(Commands::SetVolume(value))
    }

    pub fn set_default_sound_device(&mut self, value: String, cx: &mut Context<Self>) {
        self.default_sound_device = value.clone();
        update(|s| s.default_sound_device = value.clone());
        cx.notify();
        commands::send(Commands::SetDefaultSoundDevice(value))
    }

    pub fn set_default_input_device(&mut self, value: String, cx: &mut Context<Self>) {
        self.default_input_device = value.clone();
        update(|s| s.default_input_device = value.clone());
        cx.notify();
        commands::send(Commands::SetDefaultInputDevice(value))
    }

    pub fn set_brightness(&mut self, value: u32, cx: &mut Context<Self>) {
        self.brightness = value;
        update(|s| s.brightness = value);
        cx.notify();
        commands::send(Commands::SetBrightness(value))
    }

    settings_setter!(set_kiosk, kiosk, bool);
    settings_setter!(set_perf, perf, bool);
    settings_setter!(set_debug, debug, bool);
    settings_setter!(set_display_mode, display_mode, String);
    settings_setter!(set_ao_resolution, ao_resolution, String);
    settings_setter!(set_ao_framerate, ao_framerate, String);
    settings_setter!(set_ao_dpi, ao_dpi, f64);
    settings_setter!(set_ao_dpi_auto, ao_dpi_auto, bool);
    settings_setter!(set_ao_view_area_top, ao_view_area_top, u32);
    settings_setter!(set_ao_view_area_bottom, ao_view_area_bottom, u32);
    settings_setter!(set_ao_view_area_left, ao_view_area_left, u32);
    settings_setter!(set_ao_view_area_right, ao_view_area_right, u32);
    settings_setter!(set_ao_safe_area_top, ao_safe_area_top, u32);
    settings_setter!(set_ao_safe_area_bottom, ao_safe_area_bottom, u32);
    settings_setter!(set_ao_safe_area_left, ao_safe_area_left, u32);
    settings_setter!(set_ao_safe_area_right, ao_safe_area_right, u32);

    // Call once when the store is created: starts applying the worker's replies on the UI thread
    // and asks the worker to read the current system state
    pub fn init(&mut self, cx: &mut Context<Self>) {
        let (tx, mut replies) = mpsc::unbounded_channel();
        REPLIES
            .set(tx)
            .unwrap_or_else(|_| panic!("SettingsStore::init called twice"));

        cx.spawn(async move |this, cx| {
            while let Some(reply) = replies.recv().await {
                if this.update(cx, |store, cx| store.apply(reply, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        commands::send(Commands::RefreshAll);
    }

    // Values the worker read from the system. They only update the state: no system call and no
    // save, otherwise the value would loop straight back into the system.
    fn apply(&mut self, reply: Reply, cx: &mut Context<Self>) {
        match reply {
            Reply::Volume(value) => self.master_volume = value,
            Reply::Brightness(value) => self.brightness = value,
            Reply::DefaultSoundDevice(value) => self.default_sound_device = value,
            Reply::DefaultInputDevice(value) => self.default_input_device = value,
            Reply::AudioDevices(value) => self.audio_devices = value,
            Reply::InputDevices(value) => self.input_devices = value,
        }
        cx.notify();
    }
}
