use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    components::settings::{
        card::card,
        controls::{caption, page_title, switch, text_field, text_field_state},
        divider::divider,
        row::row_with,
        subheader::subheader,
    },
    store::network_store::AppNetworkStore,
    theme::{Colors, colors},
};

fn button(id: &'static str, label: &str, primary: bool, colors: Colors) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .h(px(40.0))
        .px(px(24.0))
        .flex()
        .items_center()
        .rounded_full()
        .cursor_pointer()
        .text_size(px(14.0))
        .bg(if primary { colors.primary } else { colors.surface_container_highest })
        .text_color(if primary { colors.on_primary } else { colors.on_surface })
        .child(label.to_string())
}

pub fn network(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let store = cx.global::<AppNetworkStore>().0.clone();
    let state = store.read(cx).state();

    let current_ssid = state["current_network"]["ssid"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    let wifi_present = state["wifi_present"].as_bool().unwrap_or(true);
    let wifi_enabled = state["wifi_enabled"].as_bool().unwrap_or(true);
    let wifi_blocked = !state["wifi_hardware_enabled"].as_bool().unwrap_or(true);
    let busy = state["busy"].as_bool().unwrap_or(false);
    let error = state["error"].as_str().unwrap_or_default().to_string();

    // Hidden networks come through with an empty SSID; strongest first
    let mut networks: Vec<(String, String, i64)> = state["networks"]
        .as_array()
        .map(|networks| {
            networks
                .iter()
                .map(|n| {
                    (
                        n["ssid"].as_str().unwrap_or_default().to_string(),
                        n["security"].as_str().unwrap_or_default().to_string(),
                        n["signal_strength"].as_i64().unwrap_or(0),
                    )
                })
                .filter(|(ssid, _, _)| !ssid.is_empty())
                .collect()
        })
        .unwrap_or_default();
    networks.sort_by_key(|(_, _, signal)| std::cmp::Reverse(*signal));

    // The network waiting for its password. Open ones connect straight away.
    let pending = window.use_keyed_state("wifi-pending", cx, |_, _| None::<String>);
    let password = text_field_state(window, cx, "wifi-password");
    let pending_ssid = pending.read(cx).clone();

    let wifi_on = wifi_enabled && !wifi_blocked;
    let wifi_card = card(cx).child(row_with(
        cx,
        "wifi-power",
        "icons/mdi/wifi.svg",
        "Wi-Fi",
        if !wifi_present {
            "No Wi-Fi adapter found"
        } else if wifi_blocked {
            "Blocked by a hardware switch"
        } else if wifi_enabled {
            "On"
        } else {
            "Off"
        },
        false,
        Some(
            switch("wifi-switch", wifi_on, wifi_present && !wifi_blocked, colors, {
                let store = store.clone();
                // The switch only follows what NetworkManager reports
                move |enabled, cx| store.update(cx, |store, cx| store.set_wifi_enabled(enabled, cx))
            })
            .into_any_element(),
        ),
        None,
    ));

    let network_rows: Vec<AnyElement> = networks
        .iter()
        .enumerate()
        .flat_map(|(index, (ssid, security, signal))| {
            let active = *ssid == current_ssid;
            let open = security == "Open";
            let (store, pending, password, ssid_owned) =
                (store.clone(), pending.clone(), password.clone(), ssid.clone());

            let mut parts = Vec::new();
            if index > 0 {
                parts.push(divider(cx).into_any_element());
            }
            parts.push(
                row_with(
                    cx,
                    format!("wifi-network-{ssid}"),
                    "icons/mdi/wifi.svg",
                    ssid,
                    &format!(
                        "{}{security} · {signal}%",
                        if active { "Connected · " } else { "" }
                    ),
                    active,
                    None,
                    Some(Box::new(move |_, cx| {
                        if active {
                            store.update(cx, |store, cx| store.disconnect(cx));
                        } else if open {
                            let ssid = ssid_owned.clone();
                            store.update(cx, |store, cx| store.connect(ssid, String::new(), cx));
                        } else {
                            password.update(cx, |field, _| field.clear());
                            let ssid = ssid_owned.clone();
                            pending.update(cx, |pending, cx| {
                                *pending = Some(ssid);
                                cx.notify();
                            });
                        }
                    })),
                )
                .into_any_element(),
            );
            parts
        })
        .collect();

    let networks_card = card(cx)
        .child(subheader(
            "Wi-Fi Networks",
            Some("icons/mdi/refresh.svg"),
            busy,
            {
                let store = store.clone();
                move |_, cx| store.update(cx, |store, cx| store.rescan_networks(cx))
            },
            window,
            cx,
        ))
        .when(network_rows.is_empty(), |card| {
            card.child(caption(colors, "No networks found"))
        })
        .children(network_rows);

    // Asks for the password of the picked network, in place of the dialog
    let password_panel = pending_ssid.clone().map(|ssid| {
        let field = text_field(
            &password,
            "wifi-password-field",
            "Password",
            None,
            false,
            true,
            window,
            cx,
            colors,
            |_, _| {},
        );
        let (cancel_pending, connect_pending) = (pending.clone(), pending.clone());
        let (store, password) = (store.clone(), password.clone());
        div()
            .w_full()
            .p(px(16.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .rounded(px(12.0))
            .bg(colors.surface_container_high)
            .child(
                div()
                    .text_size(px(16.0))
                    .text_color(colors.on_surface)
                    .child(format!("Connect to {ssid}")),
            )
            .child(div().w(px(320.0)).max_w_full().child(field))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(8.0))
                    .child(button("wifi-cancel", "Cancel", false, colors).on_click(move |_, _, cx| {
                        cancel_pending.update(cx, |pending, cx| {
                            *pending = None;
                            cx.notify();
                        });
                    }))
                    .child(button("wifi-connect", "Connect", true, colors).on_click(
                        move |_, _, cx| {
                            let text = password.read(cx).text.clone();
                            let ssid = ssid.clone();
                            store.update(cx, |store, cx| store.connect(ssid, text, cx));
                            connect_pending.update(cx, |pending, cx| {
                                *pending = None;
                                cx.notify();
                            });
                        },
                    )),
            )
    });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(page_title(colors, "Network"))
        .child(wifi_card)
        .when(wifi_present && wifi_on, |page| page.child(networks_card))
        .children(password_panel)
        .when(!error.is_empty(), |page| {
            page.child(div().w_full().text_size(px(14.0)).text_color(colors.error).child(error))
        })
}
