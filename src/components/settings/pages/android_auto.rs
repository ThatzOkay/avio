use gpui::{
    AnyElement, App, IntoElement, ParentElement, Styled, Window, div, prelude::FluentBuilder, px,
};

use crate::{
    components::settings::{
        card::card,
        controls::{chips, page_title, slider, switch, text_field, text_field_state},
        divider::divider,
        row::row_with,
        subheader::subheader,
    },
    store::{
        settings_store::{SettingsStore, settings, with_settings},
        status_store::AppStatusStore,
    },
    theme::{Colors, colors},
};

type Setter = fn(&mut SettingsStore, u32, &mut gpui::Context<SettingsStore>);

// One of the four insets of a screen area: (id, label, current value, setter)
struct Inset {
    id: &'static str,
    label: &'static str,
    value: u32,
    set: Setter,
}

fn insets(
    window: &mut Window,
    cx: &mut App,
    colors: Colors,
    fields: [Inset; 4],
) -> impl IntoElement + use<> {
    let boxes: Vec<AnyElement> = fields
        .into_iter()
        .map(|inset| {
            let state = text_field_state(window, cx, inset.id);
            let set = inset.set;
            div()
                .flex_1()
                .min_w_0()
                .child(text_field(
                    &state,
                    inset.id,
                    inset.label,
                    Some(inset.value.to_string()),
                    true,
                    false,
                    window,
                    cx,
                    colors,
                    move |text, cx| {
                        let value = text.parse::<u32>().unwrap_or(0);
                        with_settings(cx, |store, cx| set(store, value, cx));
                    },
                ))
                .into_any_element()
        })
        .collect();

    div()
        .w_full()
        .px(px(28.0))
        .pb(px(8.0))
        .flex()
        .flex_row()
        .gap(px(8.0))
        .children(boxes)
}

pub fn android_auto(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);

    let (connected, device) = {
        let status = cx.global::<AppStatusStore>().0.read(cx);
        (
            status.aa_status() == "connected" || status.aa_status() == "host-ui",
            status.aa_device_name(),
        )
    };
    let s = settings(cx);
    let (resolution, framerate, dpi, dpi_auto) = (
        s.ao_resolution.clone(),
        s.ao_framerate.clone(),
        s.ao_dpi,
        s.ao_dpi_auto,
    );
    let view = [
        s.ao_view_area_top,
        s.ao_view_area_bottom,
        s.ao_view_area_left,
        s.ao_view_area_right,
    ];
    let safe = [
        s.ao_safe_area_top,
        s.ao_safe_area_bottom,
        s.ao_safe_area_left,
        s.ao_safe_area_right,
    ];

    let status_chip: AnyElement = div()
        .h(px(32.0))
        .px(px(16.0))
        .flex()
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(colors.outline)
        .text_size(px(14.0))
        .text_color(colors.primary)
        .child(if connected { "Connected" } else { "Disconnected" })
        .into_any_element();

    let status_card = card(cx)
        .child(row_with(
            cx,
            "aa-status",
            "icons/mdi/connection.svg",
            "Status",
            if connected {
                "Connected to Android Auto"
            } else {
                "Not connected to Android Auto"
            },
            false,
            Some(status_chip),
            None,
        ))
        .child(divider(cx))
        .child(row_with(
            cx,
            "aa-device",
            "icons/mdi/cellphone.svg",
            "Device",
            if device.is_empty() { "Not connected" } else { &device },
            false,
            None,
            None,
        ));

    let dpi_trailing: AnyElement = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(16.0))
        .when(!dpi_auto, |this| {
            this.child(
                div()
                    .text_size(px(14.0))
                    .text_color(colors.primary)
                    .child(format!("{}", dpi.round() as i64)),
            )
        })
        .child(
            div()
                .text_size(px(14.0))
                .text_color(colors.on_surface_variant)
                .child("Auto"),
        )
        .child(switch("aa-dpi-auto", dpi_auto, true, colors, |checked, cx| {
            with_settings(cx, |store, cx| store.set_ao_dpi_auto(checked, cx))
        }))
        .into_any_element();

    let video_card = card(cx)
        .child(subheader("Video quality", None::<&str>, false, |_, _| {}, window, cx))
        .child(row_with(
            cx,
            "aa-resolution",
            "icons/mdi/television.svg",
            "Resolution",
            "",
            false,
            Some(
                chips(
                    "aa-resolution-chip",
                    &[
                        ("Auto", "auto"),
                        ("480p", "480p"),
                        ("720p", "720p"),
                        ("1080p", "1080p"),
                    ],
                    &resolution,
                    colors,
                    |value, cx| {
                        let value = value.to_string();
                        with_settings(cx, |store, cx| store.set_ao_resolution(value, cx))
                    },
                )
                .into_any_element(),
            ),
            None,
        ))
        .child(divider(cx))
        .child(row_with(
            cx,
            "aa-framerate",
            "icons/mdi/artboard.svg",
            "Frame rate",
            "",
            false,
            Some(
                chips(
                    "aa-framerate-chip",
                    &[("30 fps", "30"), ("60 fps", "60")],
                    &framerate,
                    colors,
                    |value, cx| {
                        let value = value.to_string();
                        with_settings(cx, |store, cx| store.set_ao_framerate(value, cx))
                    },
                )
                .into_any_element(),
            ),
            None,
        ))
        .child(divider(cx))
        .child(row_with(
            cx,
            "aa-dpi",
            "icons/mdi/image-size-select-large.svg",
            "Dpi",
            if dpi_auto {
                "Picked from the video resolution and the screen size when a phone connects"
            } else {
                ""
            },
            false,
            Some(dpi_trailing),
            None,
        ))
        .when(!dpi_auto, |video| {
            video.child(
                div().w_full().px(px(28.0)).pb(px(8.0)).child(slider(
                    "aa-dpi-slider",
                    dpi as f32,
                    96.0,
                    213.0,
                    1.0,
                    Some("icons/mdi/format-font-size-increase.svg"),
                    Some("icons/mdi/format-font-size-decrease.svg"),
                    colors,
                    |value, cx| with_settings(cx, |store, cx| store.set_ao_dpi(value as f64, cx)),
                )),
            )
        });

    let view_fields = insets(
        window,
        cx,
        colors,
        [
            Inset { id: "aa-view-top", label: "Top", value: view[0], set: SettingsStore::set_ao_view_area_top },
            Inset { id: "aa-view-bottom", label: "Bottom", value: view[1], set: SettingsStore::set_ao_view_area_bottom },
            Inset { id: "aa-view-left", label: "Left", value: view[2], set: SettingsStore::set_ao_view_area_left },
            Inset { id: "aa-view-right", label: "Right", value: view[3], set: SettingsStore::set_ao_view_area_right },
        ],
    );
    let safe_fields = insets(
        window,
        cx,
        colors,
        [
            Inset { id: "aa-safe-top", label: "Top", value: safe[0], set: SettingsStore::set_ao_safe_area_top },
            Inset { id: "aa-safe-bottom", label: "Bottom", value: safe[1], set: SettingsStore::set_ao_safe_area_bottom },
            Inset { id: "aa-safe-left", label: "Left", value: safe[2], set: SettingsStore::set_ao_safe_area_left },
            Inset { id: "aa-safe-right", label: "Right", value: safe[3], set: SettingsStore::set_ao_safe_area_right },
        ],
    );

    let geometry_card = card(cx)
        .child(subheader("Screen geometry", None::<&str>, false, |_, _| {}, window, cx))
        .child(row_with(
            cx,
            "aa-view-area",
            "icons/mdi/arrow-expand-all.svg",
            "View area insets",
            "Extra space reserved around the projected video, on top of the automatic aspect-ratio letterboxing",
            false,
            None,
            None,
        ))
        .child(view_fields)
        .child(divider(cx))
        .child(row_with(
            cx,
            "aa-safe-area",
            "icons/mdi/crop-free.svg",
            "Safe area insets",
            "Content insets the phone keeps clear of overlays (e.g. a dashboard cutout), without affecting the letterbox crop",
            false,
            None,
            None,
        ))
        .child(safe_fields);

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(page_title(colors, "Android Auto"))
        .child(status_card)
        .child(video_card)
        .child(geometry_card)
}
