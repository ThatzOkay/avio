use gpui::{AnyElement, App, IntoElement, ParentElement, Styled, Window, div, px, svg};

use crate::{
    components::settings::{
        card::card,
        controls::{page_title, slider},
        divider::divider,
        row::row_with,
        subheader::subheader,
    },
    store::settings_store::{settings, with_settings},
    theme::colors,
};

pub fn sound(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let (volume, outputs, default_output, inputs, default_input) = {
        let store = settings(cx);
        (
            store.master_volume,
            store.audio_devices.clone(),
            store.default_sound_device.clone(),
            store.input_devices.clone(),
            store.default_input_device.clone(),
        )
    };

    let volume_card = card(cx)
        .child(subheader("Volume", None::<&str>, false, |_, _| {}, window, cx))
        .child(
            div()
                .w_full()
                .px(px(28.0))
                .pb(px(8.0))
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(14.0))
                        .text_color(colors.on_surface_variant)
                        .child(
                            svg()
                                .path("icons/mdi/volume-high.svg")
                                .size(px(18.0))
                                .text_color(colors.on_surface_variant),
                        )
                        .child("Master"),
                )
                .child(slider(
                    "master-volume",
                    volume as f32,
                    0.0,
                    100.0,
                    1.0,
                    None,
                    None,
                    colors,
                    |value, cx| {
                        with_settings(cx, |store, cx| store.set_master_volume(value.round() as u8, cx))
                    },
                )),
        );

    let output_rows: Vec<AnyElement> = outputs
        .iter()
        .enumerate()
        .flat_map(|(index, name)| {
            let is_default = *name == default_output;
            let chosen = name.clone();
            let mut parts = Vec::new();
            if index > 0 {
                parts.push(divider(cx).into_any_element());
            }
            parts.push(
                row_with(
                    cx,
                    format!("sound-output-{name}"),
                    "icons/mdi/speaker.svg",
                    name,
                    if is_default { "Default" } else { "" },
                    is_default,
                    None,
                    Some(Box::new(move |_, cx| {
                        let chosen = chosen.clone();
                        with_settings(cx, |store, cx| store.set_default_sound_device(chosen, cx))
                    })),
                )
                .into_any_element(),
            );
            parts
        })
        .collect();

    let input_rows: Vec<AnyElement> = inputs
        .iter()
        .enumerate()
        .flat_map(|(index, name)| {
            let is_default = *name == default_input;
            let chosen = name.clone();
            let mut parts = Vec::new();
            if index > 0 {
                parts.push(divider(cx).into_any_element());
            }
            parts.push(
                row_with(
                    cx,
                    format!("sound-input-{name}"),
                    "icons/mdi/microphone.svg",
                    name,
                    if is_default { "Default" } else { "" },
                    is_default,
                    None,
                    Some(Box::new(move |_, cx| {
                        let chosen = chosen.clone();
                        with_settings(cx, |store, cx| store.set_default_input_device(chosen, cx))
                    })),
                )
                .into_any_element(),
            );
            parts
        })
        .collect();

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(page_title(colors, "Sound"))
        .child(volume_card)
        .child(
            card(cx)
                .child(subheader(
                    "Default Sound Device",
                    None::<&str>,
                    false,
                    |_, _| {},
                    window,
                    cx,
                ))
                .children(output_rows),
        )
        .child(
            card(cx)
                .child(subheader(
                    "Default Input Device",
                    None::<&str>,
                    false,
                    |_, _| {},
                    window,
                    cx,
                ))
                .children(input_rows),
        )
}
