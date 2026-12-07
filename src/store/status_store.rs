use std::sync::{Arc, Mutex, OnceLock};

use gpui::{Context, Entity, EventEmitter, Global, Image, ImageFormat};
use tokio::sync::mpsc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use crate::projection::driver::aa::commands::{aa_media_key, aa_resume, aa_send_touch};
use crate::projection::driver::aa::session_handle;
use crate::projection::driver::aa::stack::channels::input_channel::button_key;
use crate::projection::driver::aa::stack::channels::media_info_channel::{
    MediaPlaybackMetadata, MediaPlaybackState, MediaPlaybackStatus,
};
use crate::runtime;

static REPLIES: OnceLock<mpsc::UnboundedSender<Reply>> = OnceLock::new();
// Size of the main window in pixels, as last reported by the UI
static DISPLAY_SIZE: Mutex<Option<(u32, u32)>> = Mutex::new(None);

// A finger on the touch layer: the UI's id for it, the small id Android Auto gets, and where it is
// (normalised 0..1)
struct Finger {
    ui_id: i32,
    aa_id: u32,
    x: f64,
    y: f64,
}

// Radio and Android Auto state. Read-only from the UI; services call the free functions below
// and the values land on the UI thread.
pub struct StatusStore {
    usb_storage_status: String,
    radio_fm: bool,
    // "" when there's no DAB hardware, else the backend ("WelleIo" or "WradioC100")
    pub(crate) radio_dab: String,
    // "disconnected", "connected" or "host-ui"
    aa_status: String,
    aa_device_name: String,
    // What the phone last reported as playing; reset when the session drops
    media_origin: Option<MediaOrigin>,
    media_status: MediaPlaybackStatus,
    media_metadata: MediaPlaybackMetadata,
    // Fingers currently down on the Android Auto touch layer, in the order they went down
    fingers: Vec<Finger>,
}

// Where the current media comes from; no origin means nothing is playing. Only Android Auto
// reports any so far.
#[derive(Clone, Copy)]
#[allow(dead_code)]
pub enum MediaOrigin {
    AndroidAuto,
    Bluetooth,
    Usb,
}

impl MediaOrigin {
    fn as_str(self) -> &'static str {
        match self {
            Self::AndroidAuto => "android-auto",
            Self::Bluetooth => "bluetooth",
            Self::Usb => "usb",
        }
    }
}

impl Default for StatusStore {
    fn default() -> Self {
        Self {
            radio_fm: false,
            radio_dab: String::new(),
            aa_status: "disconnected".to_string(),
            aa_device_name: String::new(),
            media_origin: None,
            media_status: MediaPlaybackStatus::default(),
            media_metadata: MediaPlaybackMetadata::default(),
            usb_storage_status: "disconnected".to_string(),
            fingers: Vec::new(),
        }
    }
}

pub struct AppStatusStore(pub Entity<StatusStore>);

impl Global for AppStatusStore {}

// Emitted when Rust wants the main window to take focus back, see `request_focus`
pub struct FocusRequested;

impl EventEmitter<FocusRequested> for StatusStore {}

// Emitted for every USB device that attaches or detaches ("attach" / "detach"), except the
// wireless dongle
#[derive(Clone, Debug)]
pub struct UsbEvent {
    pub kind: String,
    pub vendor_id: u32,
    pub product_id: u32,
    pub device_name: String,
}

impl EventEmitter<UsbEvent> for StatusStore {}

// What the services report, applied on the UI thread by `StatusStore::init`
#[derive(Debug)]
enum Reply {
    RadioHardware { fm: bool, dab: String },
    UsbStorage(String),
    AaStatus { status: String, device_name: String },
    AaMediaStatus(MediaPlaybackStatus),
    AaMediaMetadata(MediaPlaybackMetadata),
    Focus,
    Usb(UsbEvent),
}

impl StatusStore {
    pub fn radio_fm(&self) -> bool {
        self.radio_fm
    }

    pub fn radio_dab(&self) -> String {
        self.radio_dab.clone()
    }

    pub fn radio_available(&self) -> bool {
        self.radio_fm || !self.radio_dab.is_empty()
    }

    pub fn aa_status(&self) -> String {
        self.aa_status.clone()
    }

    pub fn aa_device_name(&self) -> String {
        self.aa_device_name.clone()
    }

    pub fn usb_storage_status(&self) -> String {
        self.usb_storage_status.clone()
    }

    pub fn media_available(&self) -> bool {
        self.media_origin.is_some()
    }

    pub fn media_origin(&self) -> String {
        self.media_origin
            .map(MediaOrigin::as_str)
            .unwrap_or_default()
            .to_string()
    }

    pub fn media_state(&self) -> String {
        match self.media_status.state {
            MediaPlaybackState::Unknown => "unknown",
            MediaPlaybackState::Stopped => "stopped",
            MediaPlaybackState::Playing => "playing",
            MediaPlaybackState::Paused => "paused",
        }
        .to_string()
    }

    pub fn media_source(&self) -> String {
        self.media_status.media_source.clone().unwrap_or_default()
    }

    pub fn media_position_seconds(&self) -> u32 {
        self.media_status.playback_seconds.unwrap_or_default()
    }

    pub fn media_shuffle(&self) -> bool {
        self.media_status.shuffle.unwrap_or_default()
    }

    pub fn media_repeat(&self) -> bool {
        self.media_status.repeat.unwrap_or_default()
    }

    pub fn media_repeat_one(&self) -> bool {
        self.media_status.repeat_one.unwrap_or_default()
    }

    pub fn media_song(&self) -> String {
        self.media_metadata.song.clone().unwrap_or_default()
    }

    pub fn media_artist(&self) -> String {
        self.media_metadata.artist.clone().unwrap_or_default()
    }

    pub fn media_album(&self) -> String {
        self.media_metadata.album.clone().unwrap_or_default()
    }

    pub fn media_playlist(&self) -> String {
        self.media_metadata.playlist.clone().unwrap_or_default()
    }

    pub fn media_duration_seconds(&self) -> u32 {
        self.media_metadata.duration_seconds.unwrap_or_default()
    }

    pub fn media_rating(&self) -> i32 {
        self.media_metadata.rating.unwrap_or_default()
    }

    // The cover as something gpui can draw, None when the phone sent none
    pub fn media_album_art_image(&self) -> Option<Arc<Image>> {
        let art = self
            .media_metadata
            .album_art
            .as_deref()
            .filter(|a| !a.is_empty())?;
        let format = if art.starts_with(&[0x89, b'P', b'N', b'G']) {
            ImageFormat::Png
        } else {
            ImageFormat::Jpeg
        };
        Some(Arc::new(Image::from_bytes(format, art.to_vec())))
    }

    pub fn media_album_art(&self) -> String {
        let Some(art) = self
            .media_metadata
            .album_art
            .as_deref()
            .filter(|a| !a.is_empty())
        else {
            return String::new();
        };
        let mime = if art.starts_with(&[0x89, b'P', b'N', b'G']) {
            "image/png"
        } else {
            "image/jpeg"
        };
        format!("data:{mime};base64,{}", STANDARD.encode(art))
    }

    // Call once when the store is created: starts applying what the services report on the UI
    // thread
    pub fn init(&self, cx: &mut Context<Self>) {
        let (tx, mut replies) = mpsc::unbounded_channel();
        REPLIES
            .set(tx)
            .unwrap_or_else(|_| panic!("StatusStore::init called twice"));

        cx.spawn(async move |this, cx| {
            while let Some(reply) = replies.recv().await {
                crate::debug_log!("Reply: {reply:#?}");
                if let Err(error) = this.update(cx, |store, cx| store.apply(reply, cx)) {
                    eprintln!("Failed to update store: {error:#?}");
                    break;
                }
            }
        })
        .detach();
    }

    fn apply(&mut self, reply: Reply, cx: &mut Context<Self>) {
        match reply {
            Reply::RadioHardware { fm, dab } => {
                self.radio_fm = fm;
                self.radio_dab = dab;
            }
            Reply::UsbStorage(status) => self.usb_storage_status = status,
            Reply::AaStatus {
                status,
                device_name,
            } => {
                // Nothing is playing once the phone is gone
                if status == "disconnected" {
                    self.media_origin = None;
                    self.media_status = MediaPlaybackStatus::default();
                    self.media_metadata = MediaPlaybackMetadata::default();
                }
                self.aa_status = status;
                self.aa_device_name = device_name;
            }
            Reply::AaMediaStatus(status) => {
                self.media_origin = Some(MediaOrigin::AndroidAuto);
                // Updates are partial (a position-only one is common), so merge, don't replace
                self.media_status.merge(status);
            }
            Reply::AaMediaMetadata(metadata) => {
                self.media_origin = Some(MediaOrigin::AndroidAuto);
                self.media_metadata = metadata;
            }
            Reply::Focus => cx.emit(FocusRequested),
            Reply::Usb(event) => cx.emit(event),
        }
        cx.notify();
    }

    // The UI reports the main window's size whenever it changes
    fn set_display_size(&self, width: u32, height: u32) {
        *DISPLAY_SIZE.lock().expect("display size lock poisoned") = Some((width, height));
    }

    // The touch layer reports each finger as it goes down, moves and lifts (x/y normalised 0..1);
    // this turns that into the multi-touch gestures the phone expects.
    pub fn touch_down(&mut self, id: i32, x: f64, y: f64) {
        if self.fingers.iter().any(|f| f.ui_id == id) {
            return;
        }
        // The lowest id not in use, so they stay small like the phone's pointer ids
        let aa_id = (0..)
            .find(|n| self.fingers.iter().all(|f| f.aa_id != *n))
            .unwrap_or(0);
        self.fingers.push(Finger {
            ui_id: id,
            aa_id,
            x,
            y,
        });

        // A second (or third...) finger going down while others are active is a POINTER_DOWN on the
        // existing gesture, not a fresh DOWN - a plain DOWN would reset the phone's touch state
        // machine instead of adding a pointer to it.
        let phase = if self.fingers.len() == 1 {
            "down"
        } else {
            "pointerdown"
        };
        self.send_touch(phase, self.fingers.len() - 1);
    }

    pub fn touch_move(&mut self, id: i32, x: f64, y: f64) {
        let Some(finger) = self.fingers.iter_mut().find(|f| f.ui_id == id) else {
            return;
        };
        finger.x = x;
        finger.y = y;
        self.send_touch("move", 0);
    }

    pub fn touch_up(&mut self, id: i32, x: f64, y: f64) {
        let Some(index) = self.fingers.iter().position(|f| f.ui_id == id) else {
            return;
        };
        self.fingers[index].x = x;
        self.fingers[index].y = y;
        // The phone needs the pointer set as it stood just before the lift, with the action index
        // pointing at the one that went up (POINTER_UP), or a plain UP once every finger is off
        let phase = if self.fingers.len() == 1 {
            "up"
        } else {
            "pointerup"
        };
        self.send_touch(phase, index);
        self.fingers.remove(index);
    }

    // The phone kicked the display back to its own UI ("host-ui"); take projection back
    pub fn resume(&self) {
        runtime::spawn(async {
            if let Err(e) = aa_resume(&session_handle::shared()).await {
                eprintln!("aa resume: {e}");
            }
        });
    }

    pub fn media_play_pause(&self) {
        send_media_key(button_key::MEDIA_PLAY_PAUSE);
    }

    pub fn media_next(&self) {
        send_media_key(button_key::MEDIA_NEXT);
    }

    pub fn media_previous(&self) {
        send_media_key(button_key::MEDIA_PREV);
    }

    fn send_touch(&self, phase: &'static str, action_index: usize) {
        let touches = self.fingers.iter().map(|f| (f.x, f.y, f.aa_id)).collect();
        runtime::spawn(async move {
            let handle = session_handle::shared();
            if let Err(e) =
                aa_send_touch(&handle, touches, phase.to_string(), action_index as u32).await
            {
                eprintln!("aa touch: {e}");
            }
        });
    }
}

fn send_media_key(key: u32) {
    runtime::spawn(async move {
        if let Err(e) = aa_media_key(&session_handle::shared(), key).await {
            eprintln!("aa media key: {e}");
        }
    });
}

// Safe from any thread. Dropped if the store hasn't been initialised yet.
fn send(reply: Reply) {
    let Some(replies) = REPLIES.get() else {
        eprintln!("status: reply before the store was initialised");
        return;
    };
    if replies.send(reply).is_err() {
        eprintln!("status: reply channel closed");
    }
}

pub fn set_radio_hardware(fm: bool, dab: Option<&str>) {
    send(Reply::RadioHardware {
        fm,
        dab: dab.unwrap_or_default().to_string(),
    });
}

pub fn set_usb_storage_status(status: &str) {
    send(Reply::UsbStorage(status.to_string()));
}

pub fn set_aa_status(status: &str, device_name: Option<&str>) {
    send(Reply::AaStatus {
        status: status.to_string(),
        device_name: device_name.unwrap_or_default().to_string(),
    });
}

pub fn set_aa_media_status(status: MediaPlaybackStatus) {
    send(Reply::AaMediaStatus(status));
}

pub fn set_aa_media_metadata(metadata: MediaPlaybackMetadata) {
    send(Reply::AaMediaMetadata(metadata));
}

pub fn usb_event(kind: &str, vendor_id: u32, product_id: u32, device_name: &str) {
    send(Reply::Usb(UsbEvent {
        kind: kind.to_string(),
        vendor_id,
        product_id,
        device_name: device_name.to_string(),
    }));
}

// The main window's size, once the UI has reported it
pub fn display_size() -> Option<(u32, u32)> {
    *DISPLAY_SIZE.lock().expect("display size lock poisoned")
}

// Asks the UI to re-activate the main window, e.g. after the video toplevel stole focus
pub fn request_focus() {
    send(Reply::Focus);
}
