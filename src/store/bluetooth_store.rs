use std::sync::OnceLock;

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

impl BluetoothStore {
    pub fn state(&self) -> Value {
        self.state.clone()
    }

    pub fn init(&self, cx: &mut Context<Self>) {
        let (tx, mut replies) = mpsc::unbounded_channel();
        REPLIES
            .set(tx)
            .unwrap_or_else(|_| panic!("BluetoothStore::init called twice"));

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

// Safe from any thread. Dropped if the store hasn't been initialised yet.
pub fn set_state(state: Value) {
    let Some(replies) = REPLIES.get() else {
        eprintln!("bluetooth: state pushed before the store was initialised");
        return;
    };
    if replies.send(state).is_err() {
        eprintln!("bluetooth: reply channel closed");
    }
}
