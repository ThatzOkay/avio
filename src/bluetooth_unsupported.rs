// BlueZ only exists on Linux. Elsewhere the settings page just never gets a state pushed.
pub enum Command {
    Refresh,
    Connect { mac: String },
    Disconnect { mac: String },
    SetPowered { enabled: bool },
}

pub fn send(_command: Command) {}

pub fn confirm_pairing(_accept: bool) {}

pub fn start() {}
