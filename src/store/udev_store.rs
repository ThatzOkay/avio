use std::sync::OnceLock;

use gpui::{Context, Entity, Global};
use tokio::sync::mpsc;

use crate::runtime;
use crate::usb::udev_rule::{self, RuleStatus};

static REPLIES: OnceLock<mpsc::UnboundedSender<String>> = OnceLock::new();

// State of the USB permission (udev) rule, for the dialog the UI shows about it:
// "ok" nothing to ask, "missing" / "outdated" waiting for the user to accept the install,
// "installing" pkexec is running, "failed" it was cancelled or errored, "installed" restart needed
pub struct UdevStore {
    state: String,
    rule_file: String,
}

impl Default for UdevStore {
    fn default() -> Self {
        Self {
            state: "ok".to_string(),
            rule_file: udev_rule::rule_file().to_string(),
        }
    }
}

pub struct AppUdevStore(pub Entity<UdevStore>);

impl Global for AppUdevStore {}

impl UdevStore {
    pub fn state(&self) -> String {
        self.state.clone()
    }

    pub fn rule_file(&self) -> String {
        self.rule_file.clone()
    }

    // Call once when the store is created: registers for replies and checks the installed rule
    pub fn init(&self, cx: &mut Context<Self>) {
        let (tx, mut replies) = mpsc::unbounded_channel();
        REPLIES
            .set(tx)
            .unwrap_or_else(|_| panic!("UdevStore::init called twice"));

        cx.spawn(async move |this, cx| {
            while let Some(state) = replies.recv().await {
                if this.update(cx, |store, cx| store.apply(state, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();

        runtime::spawn(async {
            let state = match tokio::task::spawn_blocking(udev_rule::rule_status).await {
                Ok(RuleStatus::Missing) => "missing",
                Ok(RuleStatus::Outdated) => "outdated",
                _ => "ok",
            };
            // Nothing to ask the user if the rule can't be installed from here (an image
            // without polkit, not running as root): it has to ship in the image
            if state != "ok" && !udev_rule::can_install() {
                eprintln!(
                    "udev rule is {state} and can't be installed from here (no root, no pkexec)"
                );
                return;
            }
            set_state(state);
        });
    }

    // The user accepted the install (or retry) prompt
    pub fn install(&mut self, cx: &mut Context<Self>) {
        self.apply("installing".to_string(), cx);
        runtime::spawn(async {
            match udev_rule::install_rule().await {
                Ok(()) => set_state("installed"),
                Err(e) => {
                    eprintln!("Failed to install udev rule: {:?}", e);
                    set_state("failed");
                }
            }
        });
    }

    pub fn skip(&mut self, cx: &mut Context<Self>) {
        self.apply("ok".to_string(), cx);
    }

    pub fn restart(&self) {
        udev_rule::restart_app();
    }

    fn apply(&mut self, state: String, cx: &mut Context<Self>) {
        self.state = state;
        cx.notify();
    }
}

// Safe from any thread. Dropped if the store hasn't been initialised yet.
fn set_state(state: &str) {
    let Some(replies) = REPLIES.get() else {
        eprintln!("udev: state pushed before the store was initialised");
        return;
    };
    if replies.send(state.to_string()).is_err() {
        eprintln!("udev: reply channel closed");
    }
}
