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

static RUNNING: AtomicBool = AtomicBool::new(false);

/// `AVIO_LINK_KEY` or `<config dir>/avio/avio-link.key`.
fn key_path() -> PathBuf {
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
        let present = tokio::task::spawn_blocking(|| matches!(avio_link::find(), Ok(Some(_))))
            .await
            .unwrap_or(false);
        if !present {
            break;
        }
        tokio::time::sleep(RETRY).await;
    }
    RUNNING.store(false, Ordering::SeqCst);
}
