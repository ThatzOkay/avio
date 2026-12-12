//! Client for the avio-link dongle (https://github.com/ThatzOkay/avio-bridge).
//!
//! The dongle shows up on USB as a network gadget (NCM) and serves its control channel on
//! [`CONTROL_ADDR`], see `avio-link-proto`. Use [`find`] to notice a plug-in, then
//! [`connect`], which authenticates (and pairs a dongle it has not met yet) and returns a
//! connection to send commands over.

use std::{io, path::Path, time::Duration};

use avio_link_proto::{
    auth::Key,
    client::Init,
    commands::{
        android::{self, AndroidCommand, BluetoothPair, PAIR_TIMEOUT, PairStatus},
        system::{self, SystemCommand},
    },
};
use nusb::{DeviceInfo, MaybeFuture};

pub use avio_link_proto::{
    client::{Connection, DataReader, DataWriter},
    commands::android::PhoneState,
    shared::PROTO_VERSION,
};

/// Development id: the pid.codes test PID. The product string is checked as well.
pub const VENDOR_ID: u16 = 0x1209;
pub const PRODUCT_ID: u16 = 0x0001;
pub const PRODUCT_NAME: &str = "Avio Link";

/// Where the dongle serves its control channel.
pub const CONTROL_ADDR: &str = "10.10.10.1:42069";

pub type Error = Box<dyn std::error::Error + Send + Sync>;

/// What the dongle reported about itself.
#[derive(Clone, Debug)]
pub struct DongleInfo {
    /// avio-link firmware version, for example `0.1.0+abc1234`.
    pub firmware: String,
    /// Linux kernel release on the dongle.
    pub kernel: String,
    /// Seconds since the dongle booted.
    pub uptime_s: u32,
    /// State of the phone side of the Android Auto relay.
    pub phone: PhoneState,
}

/// True for an avio-link dongle: the default id plus the product string.
pub fn is_dongle(d: &DeviceInfo) -> bool {
    d.vendor_id() == VENDOR_ID
        && d.product_id() == PRODUCT_ID
        && d.product_string() == Some(PRODUCT_NAME)
}

/// Finds the first connected dongle.
pub fn find() -> Result<Option<DeviceInfo>, Error> {
    Ok(nusb::list_devices().wait()?.find(is_dongle))
}

/// The key shared with the dongle: read from `path`, or generated and stored there the
/// first time (the dongle gets it when it is paired).
pub fn load_or_create_key(path: &Path) -> io::Result<Key> {
    match Key::load(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            let key = Key::generate()?;
            key.save(path)?;
            Ok(key)
        }
        other => other,
    }
}

/// Connects to the dongle and authenticates. A dongle without a key yet is paired with `key`
/// first (this is how a new dongle is taken into use; it only works while the dongle is
/// unpaired, see `avio-link-proto`).
pub fn connect(key: &Key, timeout: Duration) -> io::Result<Connection> {
    let mut dongle = Connection::connect(CONTROL_ADDR)?;
    dongle.set_timeout(timeout)?;
    if dongle.init(key)? == Init::Unpaired {
        dongle.pair(key)?;
        dongle.init(key)?;
    }
    Ok(dongle)
}

/// Opens the Android Auto byte stream: authenticates like [`connect`], asks the dongle for a
/// fresh phone session (this takes seconds, and fails with `NotConnected` when no phone shows
/// up), then tunnels the phone's bytes over the same connection (`Data` frames). Read what the
/// phone sends from the first half, write what Avio sends to the phone into the second; it
/// replaces the USB bulk endpoints of a wired setup. Dropping both ends the session and the
/// dongle resets the phone.
pub fn connect_android(key: &Key, timeout: Duration) -> io::Result<(DataReader, DataWriter)> {
    let mut dongle = connect(key, timeout)?;
    if dongle.open_android()? != PhoneState::Armed {
        return Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "no phone on the dongle",
        ));
    }
    dongle.into_data()
}

/// A connection to the dongle that reports phone state changes, so nobody has to poll for a
/// phone. Needs firmware that knows `PhoneEvents`; an older one fails [`watch_phone`].
pub struct PhoneWatcher {
    dongle: Connection,
}

/// Subscribes to the dongle's phone state; returns the watcher and the state right now.
pub fn watch_phone(key: &Key, timeout: Duration) -> io::Result<(PhoneWatcher, PhoneState)> {
    let mut dongle = connect(key, timeout)?;
    let state = dongle.watch_phone()?;
    Ok((PhoneWatcher { dongle }, state))
}

impl PhoneWatcher {
    /// Waits up to `wait` for the phone state to change; `None` when it did not.
    pub fn next(&mut self, wait: Duration) -> io::Result<Option<PhoneState>> {
        self.dongle.set_timeout(wait)?;
        match self.dongle.next_phone_event() {
            Ok(state) => Ok(Some(state)),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// What the dongle answered to a Bluetooth pairing request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PairResult {
    Paired { already_paired: bool },
    /// The dongle has no usable Bluetooth stack.
    Unavailable,
    Failed,
}

/// Has the dongle pair its Bluetooth with the phone at `address` (`AA:BB:CC:DD:EE:FF`), the
/// request an Android Auto phone makes of its head unit. Uses a connection of its own: the one
/// carrying the Android Auto bytes cannot send commands. Blocks for up to [`PAIR_TIMEOUT`].
pub fn bluetooth_pair(key: &Key, address: &str, method: i32, timeout: Duration) -> io::Result<PairResult> {
    let mut dongle = connect(key, timeout)?;
    dongle.set_timeout(PAIR_TIMEOUT + timeout)?;
    let request = BluetoothPair { address: address.to_owned(), method };
    let answer = dongle.request(android::COMMAND_TYPE, AndroidCommand::BluetoothPair as u8, &request.encode())?;
    match answer.payload.first().copied().map(PairStatus::from_u8) {
        Some(PairStatus::Ok) => Ok(PairResult::Paired { already_paired: answer.payload.get(1) == Some(&1) }),
        Some(PairStatus::Unavailable) => Ok(PairResult::Unavailable),
        _ => Ok(PairResult::Failed),
    }
}

/// The dongle's Bluetooth adapter address (`AA:BB:CC:DD:EE:FF`), the car address to tell the
/// phone; `None` when the dongle has no usable Bluetooth stack. Uses a connection of its own.
pub fn bluetooth_address(key: &Key, timeout: Duration) -> io::Result<Option<String>> {
    let mut dongle = connect(key, timeout)?;
    let answer = dongle.request(android::COMMAND_TYPE, AndroidCommand::BluetoothAddress as u8, &[])?;
    let text = String::from_utf8_lossy(&answer.payload).trim().to_owned();
    Ok((!text.is_empty()).then_some(text))
}

/// Has the dongle reset its phone side (the phone is dropped and re-armed for a fresh session).
pub fn reset_session(key: &Key, timeout: Duration) -> io::Result<()> {
    let mut dongle = connect(key, timeout)?;
    dongle.request(android::COMMAND_TYPE, AndroidCommand::ResetSession as u8, &[])?;
    Ok(())
}

/// Asks the dongle for its firmware, kernel, uptime and phone state.
pub fn read_info(dongle: &mut Connection) -> io::Result<DongleInfo> {
    let mut text = |cmd: SystemCommand| -> io::Result<String> {
        let answer = dongle.request(system::COMMAND_TYPE, cmd as u8, &[])?;
        Ok(String::from_utf8_lossy(&answer.payload).into_owned())
    };
    let firmware = text(SystemCommand::FirmwareVersion)?;
    let kernel = text(SystemCommand::KernelVersion)?;

    let uptime = dongle.request(system::COMMAND_TYPE, SystemCommand::Uptime as u8, &[])?;
    let uptime_s = <[u8; 4]>::try_from(&uptime.payload[..])
        .map(|b| f32::from_le_bytes(b) as u32)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "uptime payload is not 4 bytes"))?;

    let phone = dongle.request(android::COMMAND_TYPE, AndroidCommand::PhoneState as u8, &[])?;
    let phone = phone
        .payload
        .first()
        .copied()
        .map_or(PhoneState::None, PhoneState::from_u8);

    Ok(DongleInfo {
        firmware,
        kernel,
        uptime_s,
        phone,
    })
}
