use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, Styled, Window, deferred,
    div, prelude::FluentBuilder, px, svg,
};

use crate::{
    components::settings::{
        card::card,
        controls::{color_picker, page_title, slider, switch},
        divider::divider,
        row::row_with,
        subheader::subheader,
    },
    store::settings_store::{settings, with_settings},
    theme::{AppTheme, colors, set_dark, set_seed},
};

pub fn display(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let (brightness, kiosk, display_mode, display_modes) = {
        let store = settings(cx);
        (
            store.brightness,
            store.kiosk,
            store.display_mode.clone(),
            store.display_modes.clone(),
        )
    };
    let (dark, seed) = {
        let theme = cx.global::<AppTheme>().0.read(cx);
        (theme.dark(), theme.seed().to_string())
    };

    // The base color picker and the display mode list open under their row, not as a popup
    let picker_open = window.use_keyed_state("base-color-open", cx, |_, _| false);
    let modes_open = window.use_keyed_state("display-mode-open", cx, |_, _| false);
    // When an outside tap last closed the picker. That tap can be the one on the row, which must not
    // open it again.
    let picker_closed_at =
        window.use_keyed_state("base-color-closed-at", cx, |_, _| None::<std::time::Instant>);
    let picker_is_open = *picker_open.read(cx);
    let modes_are_open = *modes_open.read(cx);

    let brightness_card = card(cx)
        .child(subheader("Brightness", None::<&str>, false, |_, _| {}, window, cx))
        .child(
            div().w_full().px(px(28.0)).pb(px(8.0)).child(slider(
                "brightness",
                brightness as f32,
                0.0,
                100.0,
                0.0,
                Some("icons/mdi/brightness-5.svg"),
                Some("icons/mdi/brightness-7.svg"),
                colors,
                |value, cx| with_settings(cx, |store, cx| store.set_brightness(value.round() as u32, cx)),
            )),
        );

    let seed_preview: AnyElement = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .text_size(px(14.0))
                .text_color(colors.on_surface_variant)
                .child(seed.to_uppercase()),
        )
        .child(
            div()
                .w(px(24.0))
                .h(px(24.0))
                .rounded_full()
                .border_2()
                .border_color(colors.outline_variant)
                .bg(if seed.len() == 7 { crate::utils::to_hsla(&seed) } else { colors.primary }),
        )
        .into_any_element();

    let theme_card = card(cx)
        .child(subheader("Theme", None::<&str>, false, |_, _| {}, window, cx))
        .child(row_with(
            cx,
            "theme-dark",
            "icons/mdi/weather-night.svg",
            "Dark",
            if dark { "Current" } else { "" },
            dark,
            None,
            Some(Box::new(|_, cx| set_dark(cx, true))),
        ))
        .child(divider(cx))
        .child(row_with(
            cx,
            "theme-light",
            "icons/mdi/white-balance-sunny.svg",
            "Light",
            if dark { "" } else { "Current" },
            !dark,
            None,
            Some(Box::new(|_, cx| set_dark(cx, false))),
        ))
        .child(divider(cx))
        .child(
            // The picker floats under the row, over what follows, instead of pushing it down
            div()
                .relative()
                .child(row_with(
                    cx,
                    "theme-base-color",
                    "icons/mdi/palette.svg",
                    "Base Color",
                    "Change the base color of the app",
                    false,
                    Some(seed_preview),
                    Some(Box::new({
                        let (picker_open, picker_closed_at) =
                            (picker_open.clone(), picker_closed_at.clone());
                        move |_, cx| {
                            let just_closed = picker_closed_at.read(cx).is_some_and(|at| {
                                at.elapsed() < std::time::Duration::from_millis(250)
                            });
                            picker_open.update(cx, |open, cx| {
                                *open = !*open && !just_closed;
                                cx.notify();
                            })
                        }
                    })),
                ))
                .when(picker_is_open, |anchor| {
                    anchor.child(deferred(
                        div()
                            .absolute()
                            .top_full()
                            .right(px(16.0))
                            .w(px(312.0))
                            .p(px(16.0))
                            .rounded(px(12.0))
                            .bg(colors.surface_container_highest)
                            .shadow_lg()
                            .occlude()
                            .on_mouse_down_out({
                                let (picker_open, picker_closed_at) =
                                    (picker_open.clone(), picker_closed_at.clone());
                                move |_, _, cx| {
                                    picker_closed_at.update(cx, |at, _| *at = Some(std::time::Instant::now()));
                                    picker_open.update(cx, |open, cx| {
                                        *open = false;
                                        cx.notify();
                                    })
                                }
                            })
                            .child(color_picker(&seed, window, cx, colors, |picked, cx| {
                                set_seed(cx, picked);
                            })),
                    ))
                }),
        );

    let mode_label = if display_mode.is_empty() {
        "Panel default".to_string()
    } else {
        display_mode.clone()
    };
    let mode_pill: AnyElement = div()
        .h(px(40.0))
        .px(px(16.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .rounded(px(4.0))
        .border_1()
        .border_color(colors.outline)
        .text_size(px(14.0))
        .text_color(colors.on_surface)
        .child(mode_label)
        .child(
            svg()
                .path("icons/mdi/menu-down.svg")
                .size(px(20.0))
                .text_color(colors.on_surface_variant),
        )
        .into_any_element();

    let mut mode_options = vec![("Panel default".to_string(), String::new())];
    mode_options.extend(display_modes.iter().map(|mode| (mode.clone(), mode.clone())));

    let output_card = card(cx)
        .child(subheader("Kiosk & output", None::<&str>, false, |_, _| {}, window, cx))
        .child(row_with(
            cx,
            "kiosk-mode",
            "icons/mdi/fullscreen.svg",
            "Kiosk mode",
            "Always start fullscreen and stay there. Takes effect on next launch.",
            false,
            Some(
                switch("kiosk-switch", kiosk, true, colors, |checked, cx| {
                    with_settings(cx, |store, cx| store.set_kiosk(checked, cx))
                })
                .into_any_element(),
            ),
            None,
        ))
        .child(divider(cx))
        .child(row_with(
            cx,
            "display-mode",
            "icons/mdi/monitor-screenshot.svg",
            "Display mode",
            "Physical output resolution/refresh rate, applied when kiosk mode starts. Takes effect on next launch.",
            false,
            Some(mode_pill),
            Some(Box::new({
                let modes_open = modes_open.clone();
                move |_, cx| {
                    modes_open.update(cx, |open, cx| {
                        *open = !*open;
                        cx.notify();
                    })
                }
            })),
        ))
        .when(modes_are_open, |output| {
            let options: Vec<AnyElement> = mode_options.into_iter().map(|(label, value)| {
                let chosen = value == display_mode;
                let modes_open = modes_open.clone();
                row_with(
                    cx,
                    format!("display-mode-{label}"),
                    "icons/mdi/monitor.svg",
                    &label,
                    "",
                    chosen,
                    None,
                    Some(Box::new(move |_, cx| {
                        let value = value.clone();
                        with_settings(cx, |store, cx| store.set_display_mode(value, cx));
                        modes_open.update(cx, |open, cx| {
                            *open = false;
                            cx.notify();
                        });
                    })),
                )
                .into_any_element()
            }).collect();
            output.children(options)
        });

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(page_title(colors, "Display"))
        .child(brightness_card)
        .child(theme_card)
        .child(output_card)
}
