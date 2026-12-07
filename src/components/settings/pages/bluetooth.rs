use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, prelude::FluentBuilder, px};
use serde_json::Value;

use crate::{
    components::settings::{
        card::card,
        controls::{caption, page_title, switch},
        divider::divider,
        row::row_with,
        subheader::subheader,
    },
    store::bluetooth_store::AppBluetoothStore,
    theme::colors,
};

// BlueZ names the device type with a freedesktop icon name; map it to the icons we ship
fn device_icon(icon: &str) -> &'static str {
    match icon {
        "phone" => "icons/mdi/cellphone.svg",
        "computer" => "icons/mdi/monitor.svg",
        "audio-card" => "icons/mdi/speaker.svg",
        "audio-headset" | "audio-headphones" => "icons/mdi/headphones.svg",
        "input-keyboard" => "icons/mdi/keyboard.svg",
        "input-mouse" => "icons/mdi/mouse.svg",
        "input-gaming" => "icons/mdi/gamepad.svg",
        "video-display" => "icons/mdi/television.svg",
        _ => "icons/mdi/bluetooth.svg",
    }
}

pub fn bluetooth(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let store = cx.global::<AppBluetoothStore>().0.clone();
    let state = store.read(cx).state();

    let powered = state["powered"].as_bool().unwrap_or(false);
    let scanning = state["scanning"].as_bool().unwrap_or(false);
    let error = state["error"].as_str().unwrap_or_default().to_string();

    // Connected devices first, then paired ones, then the rest by signal
    let mut devices: Vec<&Value> = state["devices"]
        .as_array()
        .map(|devices| devices.iter().collect())
        .unwrap_or_default();
    devices.sort_by_key(|device| {
        (
            std::cmp::Reverse(device["connected"].as_bool().unwrap_or(false)),
            std::cmp::Reverse(device["paired"].as_bool().unwrap_or(false)),
            std::cmp::Reverse(device["rssi"].as_i64().unwrap_or(-999)),
        )
    });

    let power_card = card(cx).child(row_with(
        cx,
        "bluetooth-power",
        "icons/mdi/bluetooth.svg",
        "Bluetooth",
        if powered { "On" } else { "Off" },
        false,
        Some(
            switch("bluetooth-switch", powered, true, colors, {
                let store = store.clone();
                // The switch only follows what BlueZ reports
                move |enabled, cx| store.update(cx, |store, cx| store.set_powered(enabled, cx))
            })
            .into_any_element(),
        ),
        None,
    ));

    let device_rows: Vec<AnyElement> = devices
        .iter()
        .enumerate()
        .flat_map(|(index, device)| {
            let name = device["name"].as_str().unwrap_or_default();
            let mac = device["mac"].as_str().unwrap_or_default().to_string();
            let connected = device["connected"].as_bool().unwrap_or(false);
            let paired = device["paired"].as_bool().unwrap_or(false);
            let store = store.clone();

            let mut parts = Vec::new();
            if index > 0 {
                parts.push(divider(cx).into_any_element());
            }
            parts.push(
                row_with(
                    cx,
                    format!("bluetooth-device-{mac}"),
                    device_icon(device["icon"].as_str().unwrap_or_default()),
                    name,
                    if connected {
                        "Connected"
                    } else if paired {
                        "Paired"
                    } else {
                        "Available"
                    },
                    connected,
                    None,
                    // Tapping connects it (pairing first when needed) or disconnects it
                    Some(Box::new(move |_, cx| {
                        let mac = mac.clone();
                        store.update(cx, |store, cx| {
                            if connected {
                                store.disconnect(mac, cx)
                            } else {
                                store.connect(mac, cx)
                            }
                        })
                    })),
                )
                .into_any_element(),
            );
            parts
        })
        .collect();

    let devices_card = card(cx)
        .child(subheader(
            "Bluetooth Devices",
            Some("icons/mdi/refresh.svg"),
            scanning,
            {
                let store = store.clone();
                move |_, cx| store.update(cx, |store, cx| store.rescan_devices(cx))
            },
            window,
            cx,
        ))
        .when(device_rows.is_empty(), |card| {
            card.child(caption(colors, "No devices found"))
        })
        .children(device_rows);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(page_title(colors, "Bluetooth"))
        .child(power_card)
        .when(powered, |page| page.child(devices_card))
        .when(!error.is_empty(), |page| {
            page.child(div().w_full().text_size(px(14.0)).text_color(colors.error).child(error))
        })
}
