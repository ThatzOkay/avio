use std::sync::{Mutex, OnceLock};

use crate::{
    bluetooth::{self, Command},
    persisted_setter,
};

use gpui::{Context, Entity, Global};
use serde_json::Value;
use tokio::sync::mpsc;

#[derive(Default)]
pub struct BluetoothStore {
    state: Value,
}

pub struct AppBluetoothStore(pub Entity<BluetoothStore>);

impl Global for AppBluetoothStore {}

static REPLIES: OnceLock<mpsc::UnboundedSender<Value>> = OnceLock::new();
// The worker starts before the store exists, so its first state waits here until `init`. The lock
// also covers `REPLIES`, which keeps a newer state from being overtaken by the waiting one.
static PENDING: Mutex<Option<Value>> = Mutex::new(None);

impl BluetoothStore {
    pub fn state(&self) -> Value {
        self.state.clone()
    }

    pub fn init(&self, cx: &mut Context<Self>) {
        let (tx, mut replies) = mpsc::unbounded_channel();
        {
            let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(state) = pending.take() {
                tx.send(state).ok();
            }
            REPLIES
                .set(tx)
                .unwrap_or_else(|_| panic!("BluetoothStore::init called twice"));
        }

        cx.spawn(async move |this, cx| {
            while let Some(reply) = replies.recv().await {
                if this.update(cx, |store, cx| store.apply(reply, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        bluetooth::send(Command::Refresh);
    }

    pub fn rescan_devices(&self, cx: &mut Context<Self>) {
        cx.notify();
        bluetooth::send(Command::Refresh);
    }

    pub fn connect(&self, mac: String, cx: &mut Context<Self>) {
        cx.notify();
        bluetooth::send(Command::Connect { mac });
    }

    pub fn disconnect(&self, mac: String, cx: &mut Context<Self>) {
        cx.notify();
        bluetooth::send(Command::Disconnect { mac });
    }

    pub fn set_powered(&self, enabled: bool, cx: &mut Context<Self>) {
        cx.notify();
        bluetooth::send(Command::SetPowered { enabled });
    }

    pub fn confirm_pairing(&self, accept: bool, cx: &mut Context<Self>) {
        cx.notify();
        bluetooth::confirm_pairing(accept);
    }

    persisted_setter!(state_set, state, Value);

    fn apply(&mut self, state: Value, cx: &mut Context<Self>) {
        self.state = state;
        cx.notify();
    }
}

// Safe from any thread. Kept until the store is initialised if it comes before that.
pub fn set_state(state: Value) {
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(replies) = REPLIES.get() else {
        *pending = Some(state);
        return;
    };
    if replies.send(state).is_err() {
        eprintln!("bluetooth: reply channel closed");
    }
}
