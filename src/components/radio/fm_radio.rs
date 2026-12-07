use gpui::{App, FontWeight, IntoElement, ParentElement, SharedString, Styled, div, px};

use crate::{
    components::radio::{circle_button, preset_button, preset_hint},
    store::radio_store::AppRadioStore,
    theme::colors,
};

const PRESETS: usize = 5;

fn mhz(khz: u32) -> String {
    format!("{:.2}", khz as f32 / 1000.0)
}

pub fn fm_radio(cx: &mut App) -> impl IntoElement + use<> {
    let store = cx.global::<AppRadioStore>().0.clone();
    let radio_store = store.read(cx);
    let state = radio_store.state();
    let fm = state.fm.clone();
    let busy = state.busy;
    let error = state.error.clone();

    let colors = colors(cx);

    let station = fm
        .station_name
        .clone()
        .or(fm.station_text.clone())
        .unwrap_or_else(|| "No station".to_string());
    let status = error
        .clone()
        .unwrap_or_else(|| if fm.running { "Playing" } else { "Stopped" }.to_string());

    let step = |id: &'static str, icon: &'static str, direction: i32, fast: bool| {
        let store = store.clone();
        circle_button(
            id,
            icon,
            56.0,
            false,
            !busy && fm.running,
            colors,
            move |cx| store.read(cx).fm_step(direction, fast),
        )
    };
    let toggle = {
        let store = store.clone();
        circle_button(
            "fm-toggle",
            if fm.running {
                "icons/mdi/stop.svg"
            } else {
                "icons/mdi/play.svg"
            },
            76.0,
            true,
            !busy,
            colors,
            move |cx| store.read(cx).fm_toggle(),
        )
    };

    let presets = (0..PRESETS).map(|index| {
        let khz = fm.favorites.get(index).copied().unwrap_or(0);
        let (recall, set) = (store.clone(), store.clone());
        preset_button(
            SharedString::from(format!("fm-preset-{index}")),
            64.0,
            if khz > 0 {
                mhz(khz)
            } else {
                (index + 1).to_string()
            },
            khz > 0,
            khz > 0 && khz == fm.frequency,
            !busy,
            colors,
            move |cx| recall.read(cx).fm_recall_favorite(index as u32),
            move |cx| set.read(cx).fm_set_favorite(index as u32),
        )
    });

    div()
        .w_full()
        .h_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .child(
            div()
                .text_color(colors.on_surface_variant)
                .text_size(px(13.))
                .font_weight(FontWeight::SEMIBOLD)
                .child("FM RADIO"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .items_end()
                .gap(px(8.0))
                .child(
                    div()
                        .text_color(colors.on_surface)
                        .text_size(px(88.))
                        .font_weight(FontWeight::BOLD)
                        .child(mhz(fm.frequency)),
                )
                .child(
                    div()
                        .pb(px(10.0))
                        .text_color(colors.on_surface_variant)
                        .text_size(px(28.))
                        .font_weight(FontWeight::MEDIUM)
                        .child("MHz"),
                ),
        )
        .child(
            div()
                .text_color(colors.on_surface_variant)
                .text_size(px(16.))
                .child(station),
        )
        .child(
            div()
                .text_size(px(14.))
                .text_color(if error.is_some() {
                    colors.error
                } else {
                    colors.on_surface_variant
                })
                .child(status),
        )
        .child(
            div()
                .mt(px(24.0))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(16.0))
                .child(step("fm-rewind", "icons/mdi/rewind.svg", -1, true))
                .child(step("fm-back", "icons/mdi/chevron-left.svg", -1, false))
                .child(toggle)
                .child(step("fm-forward", "icons/mdi/chevron-right.svg", 1, false))
                .child(step(
                    "fm-fast-forward",
                    "icons/mdi/fast-forward.svg",
                    1,
                    true,
                )),
        )
        .child(
            div()
                .mt(px(8.0))
                .flex()
                .flex_row()
                .flex_wrap()
                .justify_center()
                .gap(px(12.0))
                .children(presets),
        )
        .child(preset_hint(colors))
}
