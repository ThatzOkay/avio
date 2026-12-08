use std::sync::{Mutex, OnceLock};

use gpui::{Context, Entity, Global};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::{
    network::{self, Command},
    persisted_setter,
};

#[derive(Default)]
pub struct NetworkStore {
    state: Value,
}

pub struct AppNetworkStore(pub Entity<NetworkStore>);

impl Global for AppNetworkStore {}

static REPLIES: OnceLock<mpsc::UnboundedSender<Value>> = OnceLock::new();
// The worker starts before the store exists, so its first state waits here until `init`. The lock
// also covers `REPLIES`, which keeps a newer state from being overtaken by the waiting one.
static PENDING: Mutex<Option<Value>> = Mutex::new(None);

impl NetworkStore {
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
                .unwrap_or_else(|_| panic!("NetworkStore::init called twice"));
        }

        cx.spawn(async move |this, cx| {
            while let Some(reply) = replies.recv().await {
                if this.update(cx, |store, cx| store.apply(reply, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        network::send(Command::Refresh);
    }

    pub fn rescan_networks(&self, cx: &mut Context<Self>) {
        cx.notify();
        network::send(Command::Refresh);
    }

    pub fn connect(&self, ssid: String, password: String, cx: &mut Context<Self>) {
        cx.notify();
        network::send(Command::Connect {
            ssid,
            password: if password.is_empty() {
                None
            } else {
                Some(password)
            },
        });
    }

    pub fn disconnect(&self, cx: &mut Context<Self>) {
        cx.notify();
        network::send(Command::Disconnect);
    }

    pub fn set_wifi_enabled(&self, enabled: bool, cx: &mut Context<Self>) {
        cx.notify();
        network::send(Command::SetWifiEnabled { enabled });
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
        eprintln!("network: reply channel closed");
    }
}
