use std::sync::OnceLock;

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

impl NetworkStore {
    pub fn state(&self) -> Value {
        self.state.clone()
    }

    pub fn init(&self, cx: &mut Context<Self>) {
        let (tx, mut replies) = mpsc::unbounded_channel();
        REPLIES
            .set(tx)
            .unwrap_or_else(|_| panic!("NetworkStore::init called twice"));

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

// Safe from any thread. Dropped if the store hasn't been initialised yet.
pub fn set_state(state: Value) {
    let Some(replies) = REPLIES.get() else {
        eprintln!("network: state pushed before the store was initialised");
        return;
    };
    if replies.send(state).is_err() {
        eprintln!("network: reply channel closed");
    }
}
