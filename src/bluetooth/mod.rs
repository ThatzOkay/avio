use std::{
    sync::{Mutex, MutexGuard, OnceLock},
    time::Duration,
};

use bluez_async::{BluetoothSession, MacAddress};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::{
    sync::{mpsc, oneshot},
    time,
};

mod agent;

const DISCOVERY_TIME: Duration = Duration::from_secs(5);
const PAIR_TIMEOUT: Duration = Duration::from_secs(30);
const AGENT_PATH: &str = "/avio/bluetooth/agent";

pub enum Command {
    Refresh,
    Connect { mac: String },
    Disconnect { mac: String },
    SetPowered { enabled: bool },
}

#[derive(Clone, Serialize, Deserialize)]
struct Device {
    mac: String,
    name: String,
    paired: bool,
    connected: bool,
    rssi: Option<i16>,
    // BlueZ's freedesktop icon name for the device type, e.g. "audio-headset" or "phone"
    icon: Option<String>,
}

pub struct BluetoothService {
    error: Option<String>,
    devices: Vec<Device>,
    session: BluetoothSession,
    scanning: bool,
    powered: bool,
    // Keeps the pairing agent registered on the bus for as long as the service lives
    _agent_connection: Option<zbus::Connection>,
}

// The agent runs while a connect is still waiting on pairing, so it can't go through the service
// loop. What it and the service both publish lives here instead.
struct PairingRequest {
    mac: String,
    name: String,
    passkey: u32,
    reply: oneshot::Sender<bool>,
}

#[derive(Default)]
struct Snapshot {
    devices: Vec<Device>,
    error: Option<String>,
    scanning: bool,
    powered: bool,
}

static PAIRING: Mutex<Option<PairingRequest>> = Mutex::new(None);
static SNAPSHOT: Mutex<Snapshot> = Mutex::new(Snapshot {
    devices: Vec::new(),
    error: None,
    scanning: false,
    powered: false,
});

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn snapshot_name(mac: &str) -> String {
    lock(&SNAPSHOT)
        .devices
        .iter()
        .find(|d| d.mac.eq_ignore_ascii_case(mac))
        .map_or_else(|| mac.to_string(), |d| d.name.clone())
}

fn emit() {
    let snapshot = lock(&SNAPSHOT);
    let pairing = lock(&PAIRING);
    crate::store::bluetooth_store::set_state(json!({
        "devices": snapshot.devices,
        "error": snapshot.error,
        "scanning": snapshot.scanning,
        "powered": snapshot.powered,
        "pairing": pairing.as_ref().map(|p| json!({
            "mac": p.mac,
            "name": p.name,
            "passkey": p.passkey,
        })),
    }));
}

// The user's answer to a numeric-comparison pairing request
pub fn confirm_pairing(accept: bool) {
    if let Some(request) = lock(&PAIRING).take() {
        let _ = request.reply.send(accept);
    }
    emit();
}

async fn register_agent() -> Result<zbus::Connection, zbus::Error> {
    let connection = zbus::Connection::system().await?;
    connection
        .object_server()
        .at(AGENT_PATH, agent::Agent)
        .await?;

    let path = zbus::zvariant::ObjectPath::try_from(AGENT_PATH)?;
    connection
        .call_method(
            Some("org.bluez"),
            "/org/bluez",
            Some("org.bluez.AgentManager1"),
            "RegisterAgent",
            &(&path, "DisplayYesNo"),
        )
        .await?;
    connection
        .call_method(
            Some("org.bluez"),
            "/org/bluez",
            Some("org.bluez.AgentManager1"),
            "RequestDefaultAgent",
            &(&path,),
        )
        .await?;
    Ok(connection)
}

static COMMANDS: OnceLock<mpsc::UnboundedSender<Command>> = OnceLock::new();

pub fn send(command: Command) {
    let Some(commands) = COMMANDS.get() else {
        eprintln!("bluetooth service not started");
        return;
    };
    if commands.send(command).is_err() {
        eprintln!("bluetooth service stopped");
    }
}

pub fn start() {
    let (tx, rx) = mpsc::unbounded_channel();
    COMMANDS
        .set(tx)
        .unwrap_or_else(|_| panic!("bluetooth::start called twice"));
    crate::runtime::spawn(run(rx));
}

async fn run(mut commands: mpsc::UnboundedReceiver<Command>) {
    let mut service = match BluetoothService::new().await {
        Ok(service) => service,
        Err(e) => {
            eprintln!("Failed to create bluetooth service: {e}");
            return;
        }
    };
    service.publish();

    while let Some(command) = commands.recv().await {
        service.handle(command).await;
        service.publish();
    }
}

impl BluetoothService {
    pub async fn new() -> Result<Self, String> {
        let (session_task, session) = BluetoothSession::new()
            .await
            .map_err(|e| format!("Failed to open Bluetooth session: {e}"))?;

        // The D-Bus connection only makes progress while this future is polled
        crate::runtime::spawn(async move {
            if let Err(e) = session_task.await {
                eprintln!("Bluetooth session ended: {e}");
            }
        });

        // Without an agent, pairing that needs a confirmation fails, but connecting to known
        // devices still works, so this isn't fatal
        let agent_connection = register_agent()
            .await
            .map_err(|e| eprintln!("Failed to register Bluetooth pairing agent: {e}"))
            .ok();

        let mut service = Self {
            error: None,
            devices: Vec::new(),
            session,
            scanning: false,
            powered: false,
            _agent_connection: agent_connection,
        };
        // Known devices only; discovery waits for an explicit Refresh
        service.load_devices().await?;
        service.load_powered().await?;
        Ok(service)
    }

    async fn load_devices(&mut self) -> Result<(), String> {
        let devices = self
            .session
            .get_devices()
            .await
            .map_err(|e| format!("Failed to list Bluetooth devices: {e}"))?;

        self.devices = devices
            .into_iter()
            .map(|d| Device {
                mac: d.mac_address.to_string(),
                name: d
                    .alias
                    .or(d.name)
                    .unwrap_or_else(|| d.mac_address.to_string()),
                paired: d.paired,
                connected: d.connected,
                rssi: d.rssi,
                icon: d.icon,
            })
            .collect();
        Ok(())
    }

    // On when any adapter is powered
    async fn load_powered(&mut self) -> Result<(), String> {
        let adapters = self
            .session
            .get_adapters()
            .await
            .map_err(|e| format!("Failed to list Bluetooth adapters: {e}"))?;

        self.powered = adapters.iter().any(|a| a.powered);
        Ok(())
    }

    async fn set_powered(&self, enabled: bool) -> Result<(), String> {
        let adapters = self
            .session
            .get_adapters()
            .await
            .map_err(|e| format!("Failed to list Bluetooth adapters: {e}"))?;

        for adapter in adapters {
            self.session
                .set_powered(&adapter.id, enabled)
                .await
                .map_err(|e| {
                    format!(
                        "Failed to power Bluetooth {}: {e}",
                        if enabled { "on" } else { "off" }
                    )
                })?;
        }
        Ok(())
    }

    async fn discover(&self) -> Result<(), String> {
        self.session
            .start_discovery()
            .await
            .map_err(|e| format!("Failed to start discovery: {e}"))?;
        time::sleep(DISCOVERY_TIME).await;
        self.session
            .stop_discovery()
            .await
            .map_err(|e| format!("Failed to stop discovery: {e}"))
    }

    async fn device_id(&self, mac: &str) -> Result<bluez_async::DeviceId, String> {
        let mac: MacAddress = mac
            .parse()
            .map_err(|_| format!("Invalid MAC address '{mac}'"))?;
        self.session
            .get_devices()
            .await
            .map_err(|e| format!("Failed to list Bluetooth devices: {e}"))?
            .into_iter()
            .find(|d| d.mac_address == mac)
            .map(|d| d.id)
            .ok_or_else(|| format!("Device {mac} not found"))
    }

    async fn connect(&self, mac: &str) -> Result<(), String> {
        let id = self.device_id(mac).await?;
        let info = self
            .session
            .get_device_info(&id)
            .await
            .map_err(|e| format!("Failed to read device: {e}"))?;

        if !info.paired {
            self.session
                .pair_with_timeout(&id, PAIR_TIMEOUT)
                .await
                .map_err(|e| format!("Failed to pair: {e}"))?;
        }
        self.session
            .connect(&id)
            .await
            .map_err(|e| format!("Failed to connect: {e}"))
    }

    async fn disconnect(&self, mac: &str) -> Result<(), String> {
        let id = self.device_id(mac).await?;
        self.session
            .disconnect(&id)
            .await
            .map_err(|e| format!("Failed to disconnect: {e}"))
    }

    fn publish(&self) {
        *lock(&SNAPSHOT) = Snapshot {
            devices: self.devices.clone(),
            error: self.error.clone(),
            scanning: self.scanning,
            powered: self.powered,
        };
        emit();
    }

    async fn handle(&mut self, command: Command) {
        let result = match command {
            // start_discovery powers every adapter on, which would undo a switched-off Bluetooth
            Command::Refresh if !self.powered => Ok(()),
            Command::Refresh => {
                self.scanning = true;
                self.publish();
                let result = self.discover().await;
                self.scanning = false;
                result
            }
            Command::Connect { mac } => self.connect(&mac).await,
            Command::Disconnect { mac } => self.disconnect(&mac).await,
            Command::SetPowered { enabled } => {
                let result = self.set_powered(enabled).await;
                if enabled && result.is_ok() {
                    // Fill the list straight away instead of showing an empty one
                    self.powered = true;
                    self.scanning = true;
                    self.publish();
                    let result = self.discover().await;
                    self.scanning = false;
                    result
                } else {
                    result
                }
            }
        };

        // Re-read the flags so paired/connected match BlueZ, whatever the outcome
        let reload = self.load_devices().await.and(self.load_powered().await);
        self.error = result.err().or(reload.err());
    }
}
