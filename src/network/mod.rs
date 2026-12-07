use std::sync::OnceLock;

use nmrs::{NetworkManager, RadioState, WifiSecurity};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::mpsc;

pub enum Command {
    Refresh,
    Connect {
        ssid: String,
        password: Option<String>,
    },
    Disconnect,
    SetWifiEnabled {
        enabled: bool,
    },
}

#[derive(Clone, Serialize, Deserialize)]
struct Network {
    ssid: String,
    signal_strength: i32,
    security: String,
    is_active: bool,
}

pub struct NetworkService {
    error: Option<String>,
    busy: bool,
    // None until NetworkManager has answered, or when it can't say
    radio: Option<RadioState>,
    networks: Vec<Network>,
    current_network: Option<Network>,
    network_manager: NetworkManager,
}

static COMMANDS: OnceLock<mpsc::UnboundedSender<Command>> = OnceLock::new();

pub fn send(command: Command) {
    let Some(commands) = COMMANDS.get() else {
        eprintln!("network service not started");
        return;
    };
    if commands.send(command).is_err() {
        eprintln!("network service stopped");
    }
}

pub fn start() {
    let (tx, rx) = mpsc::unbounded_channel();
    COMMANDS
        .set(tx)
        .unwrap_or_else(|_| panic!("network::start called twice"));
    crate::runtime::spawn(run(rx));
}

async fn run(mut commands: mpsc::UnboundedReceiver<Command>) {
    let mut service = match NetworkService::new().await {
        Ok(service) => service,
        Err(e) => {
            eprintln!("Failed to create network service: {e}");
            return;
        }
    };
    service.publish();

    while let Some(command) = commands.recv().await {
        service.handle(command).await;
        service.publish();
    }
}

impl NetworkService {
    pub async fn new() -> Result<Self, String> {
        let network_manager = NetworkManager::new()
            .await
            .map_err(|e| format!("Failed to initialize NetworkManager: {:?}", e))?;

        let mut service = Self {
            error: None,
            busy: false,
            radio: None,
            networks: Vec::new(),
            current_network: None,
            network_manager,
        };
        service.load_radio().await;
        service.rescan_networks().await;
        Ok(service)
    }

    async fn load_radio(&mut self) {
        self.radio = match self.network_manager.wifi_state().await {
            Ok(radio) => Some(radio),
            Err(e) => {
                eprintln!("Failed to read Wi-Fi state: {e:?}");
                None
            }
        };
    }

    // Unknown counts as on, so a failed state read doesn't lock the page
    fn wifi_enabled(&self) -> bool {
        self.radio.is_none_or(|r| r.enabled && r.hardware_enabled)
    }

    async fn set_wifi_enabled(&self, enabled: bool) -> Result<(), String> {
        self.network_manager
            .set_wireless_enabled(enabled)
            .await
            .map_err(|e| {
                format!(
                    "Failed to switch Wi-Fi {}: {:?}",
                    if enabled { "on" } else { "off" },
                    e
                )
            })?;

        if enabled {
            // The device takes a moment to come back before it can scan
            let _ = self.network_manager.wait_for_wifi_ready().await;
        }
        Ok(())
    }

    async fn rescan_networks(&mut self) {
        // Scanning with the radio off only errors
        if !self.wifi_enabled() {
            self.networks.clear();
            self.current_network = None;
            return;
        }

        match Self::scan_networks(&self.network_manager).await {
            Ok(networks) => {
                self.networks = networks;
                self.current_network = self.networks.iter().find(|n| n.is_active).cloned();
            }
            Err(e) => eprintln!("{e}"),
        }
    }

    async fn scan_networks(network_manager: &NetworkManager) -> Result<Vec<Network>, String> {
        network_manager
            .scan_networks(None)
            .await
            .map_err(|e| format!("Failed to scan networks: {:?}", e))?;

        let networks = network_manager
            .list_networks(None)
            .await
            .map_err(|e| format!("Failed to list networks: {:?}", e))?;

        Ok(networks
            .into_iter()
            .map(|n| Network {
                security: if n.is_eap {
                    "EAP"
                } else if n.is_psk {
                    "PSK"
                } else if n.secured {
                    "Secured"
                } else {
                    "Open"
                }
                .to_string(),
                ssid: n.ssid,
                signal_strength: n.strength.map_or(0, i32::from),
                is_active: n.is_active,
            })
            .collect())
    }

    async fn connect(&self, ssid: &str, password: Option<String>) -> Result<(), String> {
        let creds = match password {
            Some(psk) => WifiSecurity::WpaPsk { psk },
            None => WifiSecurity::Open,
        };

        self.network_manager
            .connect(ssid, None, creds)
            .await
            .map_err(|e| format!("Failed to connect to network: {:?}", e))
    }

    async fn disconnect(&self) -> Result<(), String> {
        self.network_manager
            .disconnect(None)
            .await
            .map_err(|e| format!("Failed to disconnect from network: {:?}", e))
    }

    fn publish(&self) {
        crate::store::network_store::set_state(json!({
            "networks": self.networks,
            "current_network": self.current_network,
            "error": self.error,
            "busy": self.busy,
            "wifi_present": self.radio.is_none_or(|r| r.present),
            "wifi_enabled": self.radio.is_none_or(|r| r.enabled),
            "wifi_hardware_enabled": self.radio.is_none_or(|r| r.hardware_enabled),
        }));
    }

    async fn handle(&mut self, command: Command) {
        // Connecting and scanning both take a while; let the UI show it
        self.busy = true;
        self.publish();

        let result = match command {
            Command::Connect { ssid, password } => self.connect(&ssid, password).await,
            Command::Disconnect => self.disconnect().await,
            Command::SetWifiEnabled { enabled } => self.set_wifi_enabled(enabled).await,
            Command::Refresh => Ok(()),
        };

        // Refresh the list on every command so is_active and current_network
        // reflect NetworkManager's state, whether or not the command succeeded
        self.load_radio().await;
        self.rescan_networks().await;
        self.busy = false;
        self.error = result.err();
    }
}
