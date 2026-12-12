//! Android Auto through an avio-link dongle: asks the dongle for a session, then tunnels the
//! phone's byte stream (`avio_link::connect_android`) into the same loopback socket the AA
//! `Session` uses for a directly attached phone.

use std::io;
use std::net::{Shutdown, TcpListener, TcpStream as StdTcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::net::TcpStream;

use std::sync::Arc;

use super::stack::session::config::{BluetoothPairer, PairOutcome};
use super::wired_driver::run_session;

/// Pause before the next attempt after a session or a failed open.
const RETRY: Duration = Duration::from_secs(3);

/// How long the wait for a phone listens before it checks that the dongle is still plugged in.
const WATCH_SLICE: Duration = Duration::from_secs(5);

static RUNNING: AtomicBool = AtomicBool::new(false);
// Set once the dongle turned out not to report phone changes (older firmware): back to asking
// for a session over and over
static NO_PHONE_EVENTS: AtomicBool = AtomicBool::new(false);

/// What `wait_for_phone` found.
enum Presence {
    /// A phone is attached, or the dongle cannot tell: try for a session.
    TryNow,
    /// The dongle was unplugged.
    DongleGone,
}

/// Blocks until the dongle reports a phone, so a session is only asked for (which resets the
/// phone) when there is one to serve. Falls back to trying right away on a dongle that cannot
/// report it.
fn wait_for_phone() -> Presence {
    let dongle_present = || matches!(avio_link::find(), Ok(Some(_)));
    if !dongle_present() {
        return Presence::DongleGone;
    }
    if NO_PHONE_EVENTS.load(Ordering::Relaxed) {
        return Presence::TryNow;
    }
    let Ok(key) = avio_link::load_or_create_key(&key_path()) else {
        return Presence::TryNow;
    };
    let (mut watcher, state) = match avio_link::watch_phone(&key, Duration::from_secs(5)) {
        Ok(watching) => watching,
        Err(e) => {
            eprintln!("[AA avio-link] dongle does not report phone changes, polling: {e}");
            NO_PHONE_EVENTS.store(true, Ordering::Relaxed);
            return Presence::TryNow;
        }
    };
    if state != avio_link::PhoneState::None {
        return Presence::TryNow;
    }
    crate::debug_log!("[AA avio-link] waiting for a phone on the dongle");
    loop {
        match watcher.next(WATCH_SLICE) {
            Ok(Some(avio_link::PhoneState::None)) | Ok(None) => {
                if !dongle_present() {
                    return Presence::DongleGone;
                }
            }
            Ok(Some(_)) => return Presence::TryNow,
            // The connection broke: the dongle may have been replugged, look again.
            Err(_) => return if dongle_present() { Presence::TryNow } else { Presence::DongleGone },
        }
    }
}

/// `AVIO_LINK_KEY` or `<config dir>/avio/avio-link.key`.
pub(crate) fn key_path() -> PathBuf {
    std::env::var_os("AVIO_LINK_KEY")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::config_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("avio/avio-link.key")
        })
}

/// Opens a session through the dongle and returns the loopback socket the AA `Session` talks
/// to; two threads move the bytes between it and the tunnel.
fn open_tunnel() -> io::Result<StdTcpStream> {
    let key = avio_link::load_or_create_key(&key_path())?;
    let (mut from_phone, mut to_phone) = avio_link::connect_android(&key, Duration::from_secs(5))?;

    let listener = TcpListener::bind(("127.0.0.1", 0))?;
    let session_side = StdTcpStream::connect(listener.local_addr()?)?;
    let (pump_side, _) = listener.accept()?;
    session_side.set_nodelay(true)?;
    pump_side.set_nodelay(true)?;

    let mut to_session = pump_side.try_clone()?;
    let mut from_session = pump_side;
    std::thread::spawn(move || {
        let _ = io::copy(&mut from_phone, &mut to_session);
        let _ = to_session.shutdown(Shutdown::Both);
    });
    std::thread::spawn(move || {
        let _ = io::copy(&mut from_session, &mut to_phone);
        // The session is over: end the tunnel so the dongle resets the phone.
        let _ = to_phone.shutdown();
    });
    Ok(session_side)
}

/// The dongle's Bluetooth address, advertised to the phone as the car's.
fn dongle_address() -> Option<String> {
    let key = avio_link::load_or_create_key(&key_path()).ok()?;
    match avio_link::bluetooth_address(&key, Duration::from_secs(5)) {
        Ok(address) => address,
        Err(e) => {
            eprintln!("[AA avio-link] dongle bluetooth address: {e}");
            None
        }
    }
}

/// Pairing requests of the phone go to the dongle, which owns the Bluetooth radio.
fn dongle_pairer() -> BluetoothPairer {
    BluetoothPairer(Arc::new(|address, method| {
        let result = avio_link::load_or_create_key(&key_path())
            .and_then(|key| avio_link::bluetooth_pair(&key, address, method, Duration::from_secs(5)));
        match result {
            Ok(avio_link::PairResult::Paired { already_paired }) => PairOutcome::Paired { already_paired },
            Ok(avio_link::PairResult::Unavailable) => PairOutcome::Unavailable,
            Ok(avio_link::PairResult::Failed) => PairOutcome::Failed,
            Err(e) => {
                eprintln!("[AA avio-link] bluetooth pairing through the dongle: {e}");
                PairOutcome::Failed
            }
        }
    }))
}

/// Serves Android Auto through the dongle for as long as it is plugged in.
pub async fn connect_avio_link() {
    if RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    loop {
        match tokio::task::spawn_blocking(wait_for_phone).await {
            Ok(Presence::DongleGone) => break,
            Ok(Presence::TryNow) | Err(_) => {}
        }
        match tokio::task::spawn_blocking(open_tunnel).await {
            Ok(Ok(socket)) => {
                let car_address = tokio::task::spawn_blocking(dongle_address).await.ok().flatten();
                crate::debug_log!("[AA avio-link] session open, phone is on the tunnel");
                if socket.set_nonblocking(true).is_ok()
                    && let Ok(socket) = TcpStream::from_std(socket)
                {
                    run_session(socket, Some((dongle_pairer(), car_address))).await;
                }
                crate::debug_log!("[AA avio-link] session ended");
            }
            Ok(Err(e)) => eprintln!("[AA avio-link] no session: {e}"),
            Err(e) => eprintln!("[AA avio-link] tunnel task failed: {e}"),
        }
        tokio::time::sleep(RETRY).await;
    }
    RUNNING.store(false, Ordering::SeqCst);
}
