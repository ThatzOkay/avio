//! Prints what the connected avio-link dongle reports about itself.
//!
//!     cargo run -p avio-link --example dongle_version
//!     cargo run -p avio-link --example dongle_version -- ~/.config/avio/dongle.key
//!
//! The key (default `~/.config/avio/dongle.key`) is created on first use and given to the
//! dongle if it is not paired yet.

use std::{path::PathBuf, time::Duration};

use avio_link::{
    DongleInfo, PROTO_VERSION, connect, find, is_dongle, load_or_create_key, read_info,
};

fn main() -> Result<(), avio_link::Error> {
    let dev = find()?.ok_or("no avio-link dongle found")?;
    println!(
        "found {:04x}:{:04x} {:?} (matches default id: {})",
        dev.vendor_id(),
        dev.product_id(),
        dev.product_string(),
        is_dongle(&dev)
    );

    let key_file = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
                .join(".config/avio/dongle.key")
        });
    let key = load_or_create_key(&key_file)?;

    let mut dongle = connect(&key, Duration::from_secs(3))?;
    let DongleInfo {
        firmware,
        kernel,
        uptime_s,
        phone,
    } = read_info(&mut dongle)?;
    println!("firmware: {firmware}");
    println!("kernel:   {kernel}");
    println!("uptime:   {uptime_s} s");
    println!("phone:    {phone:?}");
    println!("protocol: this client speaks {PROTO_VERSION}");
    Ok(())
}
