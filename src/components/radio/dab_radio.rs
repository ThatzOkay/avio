use std::path::PathBuf;

use gpui::{
    App, FontWeight, Hsla, InteractiveElement, IntoElement, MouseButton, ObjectFit, ParentElement,
    Pixels, Point, ScrollHandle, SharedString, StatefulInteractiveElement, Styled, StyledImage,
    Window, div, img, point, prelude::FluentBuilder, px, relative,
};

use crate::{
    components::{
        radio::{circle_button, preset_button, preset_hint},
        settings,
    },
    radio::dab::DabStation,
    store::radio_store::AppRadioStore,
    theme::{Colors, colors},
};

const PRESETS: usize = 5;
// How far a press has to move before it is a scroll and no longer a tap on a station
const DRAG_START: f32 = 8.0;

// The station list's scroll position, and a drag in progress: gpui scrolls with the wheel by
// itself, but a finger dragging the list arrives as a pressed mouse move.
struct StationScroll {
    handle: ScrollHandle,
    origin: Option<Point<Pixels>>,
    last: Point<Pixels>,
    dragged: bool,
}

pub fn dab_radio(window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let scroll = window.use_keyed_state("dab-stations-scroll", cx, |_, _| StationScroll {
        handle: ScrollHandle::new(),
        origin: None,
        last: point(px(0.0), px(0.0)),
        dragged: false,
    });
    let scroll_handle = scroll.read(cx).handle.clone();
    // The controls column has a fixed amount of content, so on a short window everything in it
    // shrinks together instead of running off the bottom
    let scale = (f32::from(window.viewport_size().height) / 760.0).clamp(0.6, 1.0);
    let store = cx.global::<AppRadioStore>().0.clone();
    let radio_store = store.read(cx);
    let dab = radio_store.state().dab.clone();

    let busy = radio_store.state().busy;
    let running = dab.running;
    let playing = dab.playing;
    let scanning = dab.scanning;

    let tuning = dab.tuning.clone();

    let buffering = playing && !dab.audio_ready && dab.audio_error.is_none();

    let audio_error = dab.audio_error.clone();
    let signal_bars = dab.signal_bars;

    let slides = dab.slides.clone();
    let stations = dab.stations.clone();

    let current = dab.current.clone();
    let favorites = dab.favorites.clone();
    let error = radio_store.state().error.clone().or(audio_error);

    let scan_text = radio_store.scan_text();

    let status_text = if let Some(error) = &error {
        error.clone()
    } else if scanning {
        if scan_text.is_empty() {
            "Scanning…".to_string()
        } else {
            scan_text
        }
    } else if let Some(tuning) = &tuning {
        dab.tuning_status
            .clone()
            .unwrap_or_else(|| format!("Tuning {}…", tuning.label))
    } else if buffering {
        "Tuning…".to_string()
    } else if playing {
        "Playing".to_string()
    } else if running {
        "Ready".to_string()
    } else {
        "Stopped".to_string()
    };

    let colors = colors(cx);

    let same = |a: &DabStation, b: &DabStation| a.id == b.id && a.frequency == b.frequency;
    let is_active = |station: &DabStation| {
        (playing && current.as_ref().is_some_and(|c| same(c, station)))
            || tuning.as_ref().is_some_and(|t| same(t, station))
    };

    let cells = stations.iter().map(|station| {
        let active = is_active(station);
        let (id, frequency) = (station.id, station.frequency);
        let slide = slides
            .get(&id)
            .map(|url| PathBuf::from(url.strip_prefix("file://").unwrap_or(url)));
        let store = store.clone();
        let scroll = scroll.clone();

        div()
            .w(relative(1.0 / 3.0))
            .aspect_ratio(1.0)
            .p(px(6.0))
            .flex_none()
            .child(
                div()
                    .id(SharedString::from(format!("dab-station-{id}-{frequency}")))
                    .size_full()
                    .p(px(10.0))
                    .gap(px(8.0))
                    .flex()
                    .flex_col()
                    .rounded(px(16.0))
                    .bg(colors.surface_container_high)
                    .border_2()
                    .border_color(if active {
                        colors.primary
                    } else {
                        Hsla::transparent_black()
                    })
                    .when(!busy, |cell| {
                        cell.cursor_pointer().on_click(move |_, _, cx| {
                            if !scroll.read(cx).dragged {
                                store.read(cx).dab_tune(id, frequency);
                            }
                        })
                    })
                    .child(
                        div()
                            .w_full()
                            .flex_1()
                            .min_h_0()
                            .rounded(px(12.0))
                            .bg(colors.surface_container_highest)
                            .flex()
                            .justify_center()
                            .items_center()
                            .overflow_hidden()
                            .child(match slide {
                                Some(path) => img(path)
                                    .size_full()
                                    .object_fit(ObjectFit::Contain)
                                    .into_any_element(),
                                None => settings::icon::icon(
                                    "icons/mdi/radio.svg",
                                    32.0,
                                    colors.surface_container_highest,
                                    colors.on_surface,
                                )
                                .into_any_element(),
                            }),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .justify_center()
                            .text_color(colors.on_surface)
                            .font_weight(FontWeight::SEMIBOLD)
                            .truncate()
                            .child(station.label.clone()),
                    ),
            )
    });

    let station_list = if stations.is_empty() {
        div()
            .size_full()
            .flex()
            .justify_center()
            .items_center()
            .when(running, |d| {
                d.text_size(px(16.0))
                    .text_color(colors.on_surface_variant)
                    .child("No stations yet - run a scan")
            })
            .into_any_element()
    } else {
        div()
            .id("dab-stations")
            .w_full()
            .h_full()
            .flex()
            .flex_row()
            .flex_wrap()
            .content_start()
            .overflow_y_scroll()
            .track_scroll(&scroll_handle)
            .on_mouse_down(MouseButton::Left, {
                let scroll = scroll.clone();
                move |event, _, cx| {
                    scroll.update(cx, |scroll, _| {
                        scroll.origin = Some(event.position);
                        scroll.last = event.position;
                        scroll.dragged = false;
                    });
                }
            })
            .on_mouse_move({
                let scroll = scroll.clone();
                move |event, window, cx| {
                    if event.pressed_button != Some(MouseButton::Left) {
                        return;
                    }
                    scroll.update(cx, |scroll, _| {
                        let Some(origin) = scroll.origin else { return };
                        if !scroll.dragged {
                            if (event.position.y - origin.y).abs() < px(DRAG_START) {
                                return;
                            }
                            scroll.dragged = true;
                        }
                        let offset = scroll.handle.offset();
                        let farthest = -scroll.handle.max_offset().y.abs();
                        let y = (offset.y + event.position.y - scroll.last.y)
                            .min(px(0.0))
                            .max(farthest);
                        scroll.handle.set_offset(point(offset.x, y));
                        scroll.last = event.position;
                    });
                    window.refresh();
                }
            })
            .on_mouse_up(MouseButton::Left, {
                let scroll = scroll.clone();
                move |_, _, cx| scroll.update(cx, |scroll, _| scroll.origin = None)
            })
            .on_mouse_up_out(MouseButton::Left, {
                let scroll = scroll.clone();
                move |_, _, cx| scroll.update(cx, |scroll, _| scroll.origin = None)
            })
            .children(cells)
            .into_any_element()
    };

    let can_toggle =
        !busy && running && !scanning && (playing || tuning.is_some() || current.is_some());

    let presets = (0..PRESETS).map(|index| {
        let favorite = favorites.get(index).cloned().flatten();
        let saved = favorite.is_some();
        let active = playing
            && favorite
                .as_ref()
                .zip(current.as_ref())
                .is_some_and(|(f, c)| f.id == c.id);
        let label = favorite
            .as_ref()
            .map(|f| f.label.clone())
            .unwrap_or_else(|| (index + 1).to_string());
        let (recall, set) = (store.clone(), store.clone());

        preset_button(
            SharedString::from(format!("dab-preset-{index}")),
            64.0 * scale,
            label,
            saved,
            active,
            !busy,
            colors,
            move |cx| recall.read(cx).dab_recall_favorite(index as u32),
            move |cx| set.read(cx).dab_set_favorite(index as u32),
        )
    });

    let scan = {
        let store = store.clone();
        circle_button(
            "dab-scan",
            "icons/mdi/magnify-scan.svg",
            56.0 * scale,
            false,
            !busy && running && !scanning,
            colors,
            move |cx| store.read(cx).dab_scan(),
        )
    };
    let toggle = {
        let store = store.clone();
        circle_button(
            "dab-toggle",
            if playing || tuning.is_some() {
                "icons/mdi/stop.svg"
            } else {
                "icons/mdi/play.svg"
            },
            76.0 * scale,
            true,
            can_toggle,
            colors,
            move |cx| store.read(cx).dab_toggle_play(),
        )
    };

    div()
        .w_full()
        .h_full()
        .flex()
        .flex_row()
        .child(
            div()
                .w(relative(0.6))
                .h_full()
                .pt(px(16.0))
                .pb(px(16.0))
                .min_h_0()
                .child(station_list),
        )
        .child(
            div()
                .w(relative(0.4))
                .h_full()
                .min_h_0()
                .overflow_hidden()
                .px(px(16.0))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .justify_center()
                .items_center()
                .child(
                    div()
                        .w(px(128.0 * scale))
                        .h(px(96.0 * scale))
                        .bg(colors.surface_container_highest)
                        .rounded(px(12.0))
                        .flex()
                        .justify_center()
                        .items_center()
                        .overflow_hidden()
                        .child(match dab.slide.as_deref() {
                            Some(url) => {
                                img(PathBuf::from(url.strip_prefix("file://").unwrap_or(url)))
                                    .size_full()
                                    .object_fit(ObjectFit::Contain)
                                    .into_any_element()
                            }
                            None => settings::icon::icon(
                                "icons/mdi/radio.svg",
                                40.0,
                                colors.surface_container_highest,
                                colors.on_surface,
                            )
                            .into_any_element(),
                        }),
                )
                .child(
                    div()
                        .text_color(colors.on_surface_variant)
                        .text_size(px(13.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("DAB RADIO"),
                )
                .child(
                    div()
                        .max_w_full()
                        .truncate()
                        .text_color(colors.on_surface)
                        .text_size(px(44.0 * scale))
                        .font_weight(FontWeight::BOLD)
                        .child(
                            current
                                .as_ref()
                                .map(|c| c.label.clone())
                                .unwrap_or_else(|| "No station".to_string()),
                        ),
                )
                .child(
                    div()
                        .min_h(px(24.0))
                        .text_color(colors.on_surface_variant)
                        .text_size(px(16.))
                        .child(dab.dynamic_label.clone().unwrap_or_default()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_size(px(14.))
                                .text_color(if error.is_some() {
                                    colors.error
                                } else {
                                    colors.on_surface_variant
                                })
                                .child(status_text),
                        )
                        .when_some(signal_bars, |row, bars| {
                            row.child(signal_bars_view(bars, colors))
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(16.0))
                        .child(scan)
                        .child(toggle)
                        // Same width as the scan button, so the play button sits in the column's centre
                        .child(div().w(px(56.0 * scale)).flex_none()),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .justify_center()
                        .gap(px(12.0))
                        .children(presets),
                )
                .child(preset_hint(colors)),
        )
}

fn signal_bars_view(bars: u8, colors: Colors) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_end()
        .gap(px(2.0))
        .children((1..=5u8).map(|level| {
            div()
                .w(px(4.0))
                .h(px(4.0 + level as f32 * 3.0))
                .rounded(px(1.0))
                .bg(if level <= bars {
                    colors.primary
                } else {
                    colors.outline_variant
                })
        }))
}
