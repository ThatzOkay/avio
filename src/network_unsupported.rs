// NetworkManager only exists on Linux. Elsewhere the settings page just never gets a state pushed.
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

pub fn send(_command: Command) {}

pub fn start() {}
