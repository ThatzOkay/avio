use std::sync::OnceLock;

use gpui::{Context, Entity, Global};
use tokio::sync::mpsc;

use crate::radio::{self, Command, Mode, RadioState};

// Everything the radio page shows lives in `state` (see `RadioService::state`), pushed whole by
// the radio service; the methods below just hand commands to it.
#[derive(Default)]
pub struct RadioStore {
    state: RadioState,
    scan_text: String,
}

pub struct AppRadioStore(pub Entity<RadioStore>);

impl Global for AppRadioStore {}

enum Reply {
    State(RadioState),
    ScanText(String),
}

static REPLIES: OnceLock<mpsc::UnboundedSender<Reply>> = OnceLock::new();

impl RadioStore {
    pub fn state(&self) -> &RadioState {
        &self.state
    }

    pub fn scan_text(&self) -> String {
        self.scan_text.clone()
    }

    // Call once when the store is created: starts applying the radio service's pushes on the UI
    // thread and asks it for the current state
    pub fn init(&self, cx: &mut Context<Self>) {
        let (tx, mut replies) = mpsc::unbounded_channel();
        REPLIES
            .set(tx)
            .unwrap_or_else(|_| panic!("RadioStore::init called twice"));

        cx.spawn(async move |this, cx| {
            while let Some(reply) = replies.recv().await {
                if this.update(cx, |store, cx| store.apply(reply, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        radio::send(Command::Refresh);
    }

    // "fm" or "dab"
    pub fn activate(&self, mode: &str) {
        match Mode::parse(mode) {
            Some(mode) => radio::send(Command::Activate(mode)),
            None => eprintln!("radio: unknown mode {mode}"),
        }
    }

    pub fn deactivate(&self) {
        radio::send(Command::Deactivate);
    }

    pub fn fm_toggle(&self) {
        radio::send(Command::FmToggle);
    }

    pub fn fm_step(&self, direction: i32, fast: bool) {
        radio::send(Command::FmStep { direction, fast });
    }

    pub fn fm_set_favorite(&self, slot: u32) {
        radio::send(Command::FmSetFavorite(slot as usize));
    }

    pub fn fm_recall_favorite(&self, slot: u32) {
        radio::send(Command::FmRecallFavorite(slot as usize));
    }

    pub fn dab_scan(&self) {
        radio::send(Command::DabScan);
    }

    pub fn dab_toggle_play(&self) {
        radio::send(Command::DabTogglePlay);
    }

    pub fn dab_tune(&self, id: u32, frequency: u32) {
        radio::send(Command::DabTune { id, frequency });
    }

    pub fn dab_set_favorite(&self, slot: u32) {
        radio::send(Command::DabSetFavorite(slot as usize));
    }

    pub fn dab_recall_favorite(&self, slot: u32) {
        radio::send(Command::DabRecallFavorite(slot as usize));
    }

    pub fn dab_export_list(&self, folder: String) {
        radio::send(Command::DabExportList(folder.into()));
    }

    pub fn dab_import_list(&self, file: String) {
        radio::send(Command::DabImportList(file.into()));
    }

    fn apply(&mut self, reply: Reply, cx: &mut Context<Self>) {
        match reply {
            Reply::State(state) => self.state = state,
            Reply::ScanText(text) => self.scan_text = text,
        }
        cx.notify();
    }
}

// Safe from any thread. Dropped if the store hasn't been initialised yet.
pub fn set_state(state: RadioState) {
    send(Reply::State(state));
}

pub fn set_scan_text(text: String) {
    send(Reply::ScanText(text));
}

fn send(reply: Reply) {
    let Some(replies) = REPLIES.get() else {
        eprintln!("radio: reply before the store was initialised");
        return;
    };
    if replies.send(reply).is_err() {
        eprintln!("radio: reply channel closed");
    }
}
