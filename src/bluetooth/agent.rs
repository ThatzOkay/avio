use std::time::Duration;

use tokio::{sync::oneshot, time};
use zbus::{DBusError, interface, zvariant::ObjectPath};

use super::{PAIRING, PairingRequest, emit, lock, snapshot_name};

// BlueZ gives up on its own after this, so there's no point waiting for the user longer
const CONFIRM_TIMEOUT: Duration = Duration::from_secs(25);
// Legacy-PIN devices (older headsets) almost always take this
const DEFAULT_PIN: &str = "0000";

#[derive(Debug, DBusError)]
#[zbus(prefix = "org.bluez.Error")]
pub enum AgentError {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

fn rejected() -> AgentError {
    AgentError::Rejected("Rejected".into())
}

// "/org/bluez/hci0/dev_AA_BB_CC_DD_EE_FF" -> "AA:BB:CC:DD:EE:FF"
fn mac_from_path(path: &ObjectPath<'_>) -> String {
    path.as_str()
        .rsplit('/')
        .next()
        .and_then(|segment| segment.strip_prefix("dev_"))
        .unwrap_or_default()
        .replace('_', ":")
}

// The pairing agent BlueZ calls into while a device pairs. A head unit has no keyboard, so PIN
// and passkey entry aren't offered; numeric comparison goes to the UI and everything else that
// only asks for permission is allowed.
pub struct Agent;

#[interface(name = "org.bluez.Agent1")]
impl Agent {
    fn release(&self) {}

    fn request_pin_code(&self, _device: ObjectPath<'_>) -> Result<String, AgentError> {
        Ok(DEFAULT_PIN.into())
    }

    fn display_pin_code(&self, _device: ObjectPath<'_>, _pincode: String) {}

    fn request_passkey(&self, _device: ObjectPath<'_>) -> Result<u32, AgentError> {
        Err(rejected())
    }

    fn display_passkey(&self, _device: ObjectPath<'_>, _passkey: u32, _entered: u16) {}

    async fn request_confirmation(
        &self,
        device: ObjectPath<'_>,
        passkey: u32,
    ) -> Result<(), AgentError> {
        let mac = mac_from_path(&device);
        let (reply, answer) = oneshot::channel();
        *lock(&PAIRING) = Some(PairingRequest {
            name: snapshot_name(&mac),
            mac,
            passkey,
            reply,
        });
        emit();

        let accepted = time::timeout(CONFIRM_TIMEOUT, answer).await;

        lock(&PAIRING).take();
        emit();

        match accepted {
            Ok(Ok(true)) => Ok(()),
            _ => Err(rejected()),
        }
    }

    fn request_authorization(&self, _device: ObjectPath<'_>) -> Result<(), AgentError> {
        Ok(())
    }

    fn authorize_service(&self, _device: ObjectPath<'_>, _uuid: String) -> Result<(), AgentError> {
        Ok(())
    }

    // Dropping the pending sender makes request_confirmation reject
    fn cancel(&self) {
        lock(&PAIRING).take();
        emit();
    }
}
