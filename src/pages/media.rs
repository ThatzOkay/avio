use std::time::Duration;

use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, ObjectFit, ParentElement, Render,
    SharedString, StatefulInteractiveElement, Styled, StyledImage, Window, div, img, prelude::FluentBuilder, px,
    relative, svg,
};

use crate::components::radio::circle_button;
use crate::store::status_store::AppStatusStore;
use crate::theme::{Colors, colors};
use crate::usb_media::player::{PlayerCommand, UsbMediaPlayer};

pub struct Source {
    value: String,
    label: String,
}

pub struct Media {
    // What was picked in the pill, for as long as that source is still there. Otherwise the first one
    picked: String,
    menu_open: bool,
    // The phone only reports the position when something changes, so it's counted up locally in
    // between and snapped back to whatever the phone last said
    position: u32,
    reported: i64,
    // Kept current by render so the once-a-second tick knows whether to count
    counting: bool,
    duration: u32,
    ticker_started: bool,
}

impl Default for Media {
    fn default() -> Self {
        Self {
            picked: String::new(),
            menu_open: false,
            position: 0,
            reported: -1,
            counting: false,
            duration: 0,
            ticker_started: false,
        }
    }
}

fn clock(seconds: u32) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

// Shuffle and repeat only mirror the phone, the protocol can't change them
fn indicator(icon: &'static str, active: bool, colors: Colors) -> impl IntoElement {
    div()
        .w(px(52.0))
        .h(px(52.0))
        .flex_none()
        .flex()
        .justify_center()
        .items_center()
        .rounded_full()
        .bg(if active {
            colors.primary
        } else {
            colors.surface_container_highest
        })
        .child(svg().path(icon).size(px(26.0)).text_color(if active {
            colors.on_primary
        } else {
            colors.on_surface
        }))
}

impl Render for Media {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status_store = cx.global::<AppStatusStore>().0.clone();
        let colors = colors(cx);
        let status_store = status_store.read(cx);

        let usb_connected = status_store.usb_storage_status() == "connected";
        let android_connected =
            status_store.aa_status() == "connected" || status_store.aa_status() == "host-ui";

        let sources = {
            let mut sources = Vec::new();

            if android_connected {
                sources.push(Source {
                    value: "android-auto".to_string(),
                    label: "Android Auto".to_string(),
                });
            }

            if usb_connected {
                sources.push(Source {
                    value: "usb".to_string(),
                    label: "USB".to_string(),
                });
            }

            sources
        };

        let source = if sources.iter().any(|source| source.value == self.picked) {
            self.picked.clone()
        } else {
            sources
                .first()
                .map_or(String::new(), |source| source.value.clone())
        };
        let source_label = sources
            .iter()
            .find(|candidate| candidate.value == source)
            .map_or("No source", |candidate| candidate.label.as_str())
            .to_string();
        let from_phone = source == "android-auto";

        // Whether the chosen source is providing media. The page is always there: without one it
        // shows "Not playing" and the transport buttons are disabled
        let available = from_phone && status_store.media_available();
        let playing = from_phone && status_store.media_state() == "playing";
        let duration = if from_phone {
            status_store.media_duration_seconds()
        } else {
            0
        };

        let now = if from_phone {
            status_store.media_position_seconds()
        } else {
            0
        };
        if i64::from(now) != self.reported {
            self.reported = i64::from(now);
            self.position = now;
        }
        self.position = self.position.min(duration.max(now));
        self.duration = duration;
        self.counting = playing && duration > 0;

        let song = status_store.media_song();
        let artist = if from_phone {
            status_store.media_artist()
        } else {
            String::new()
        };
        let album = if from_phone {
            status_store.media_album()
        } else {
            String::new()
        };
        let origin = if from_phone {
            status_store.media_source().to_uppercase()
        } else {
            String::new()
        };
        let art = from_phone
            .then(|| status_store.media_album_art_image())
            .flatten();
        let shuffle = from_phone && status_store.media_shuffle();
        let repeat_one = status_store.media_repeat_one();
        let repeat = from_phone && (status_store.media_repeat() || repeat_one);

        if !self.ticker_started {
            self.ticker_started = true;
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    let alive = this.update(cx, |media, cx| {
                        if media.counting && media.position < media.duration {
                            media.position += 1;
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }

        let viewport = window.viewport_size();
        let width = viewport.width.as_f32();
        let height = viewport.height.as_f32();
        let side = (height - 64.0).min(width * 0.4).max(0.0);
        let progress = if duration > 0 {
            (self.position as f32 / duration as f32).min(1.0)
        } else {
            0.0
        };

        let entity = cx.entity();
        let toggle_menu = {
            let entity = entity.clone();
            move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut gpui::App| {
                entity.update(cx, |media, cx| {
                    media.menu_open = !media.menu_open;
                    cx.notify();
                });
            }
        };

        let pill = div()
            .id("media-source")
            .h(px(36.0))
            .px(px(16.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .rounded_full()
            .bg(colors.secondary_container)
            .text_color(colors.on_secondary_container)
            .text_size(px(14.0))
            .font_weight(FontWeight::MEDIUM)
            .when(!sources.is_empty(), |pill| {
                pill.cursor_pointer().on_click(toggle_menu)
            })
            .child(source_label)
            .child(
                svg()
                    .path("icons/mdi/menu-down.svg")
                    .size(px(18.0))
                    .text_color(colors.on_secondary_container),
            );

        let menu = (self.menu_open && !sources.is_empty()).then(|| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .p(px(4.0))
                .rounded(px(16.0))
                .bg(colors.surface_container_high)
                .children(sources.iter().map(|option| {
                    let entity = entity.clone();
                    let value = option.value.clone();
                    let selected = option.value == source;
                    div()
                        .id(SharedString::from(format!("media-source-{}", option.value)))
                        .h(px(40.0))
                        .px(px(16.0))
                        .flex()
                        .items_center()
                        .rounded(px(12.0))
                        .cursor_pointer()
                        .text_size(px(14.0))
                        .text_color(colors.on_surface)
                        .when(selected, |row| row.bg(colors.secondary_container))
                        .on_click(move |_, _, cx| {
                            let value = value.clone();
                            entity.update(cx, |media, cx| {
                                media.picked = value;
                                media.menu_open = false;
                                cx.notify();
                            });
                        })
                        .child(option.label.clone())
                }))
        });

        let store = cx.global::<AppStatusStore>().0.clone();
        let (previous, play_pause, next) = (store.clone(), store.clone(), store);

        // Album art, rounded
        let art_frame = div()
            .w(px(side))
            .h(px(side))
            .flex_none()
            .flex()
            .justify_center()
            .items_center()
            .rounded(px(24.0))
            .overflow_hidden()
            .bg(colors.surface_container_high)
            .child(match art {
                Some(art) => img(art)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .into_any_element(),
                None => svg()
                    .path("icons/mdi/music-note.svg")
                    .size(px(96.0))
                    .text_color(colors.on_surface_variant)
                    .into_any_element(),
            });

        let details = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(pill)
            .children(menu)
            .when(!origin.is_empty(), |column| {
                column.child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(13.0))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(colors.on_surface_variant)
                        .child(origin),
                )
            })
            .child(
                div()
                    .w_full()
                    .truncate()
                    .text_size(px(36.0))
                    .font_weight(FontWeight::BOLD)
                    .text_color(colors.on_surface)
                    .child(if !available {
                        "Not playing".to_string()
                    } else if song.is_empty() {
                        "Unknown title".to_string()
                    } else {
                        song
                    }),
            )
            .when(!artist.is_empty(), |column| {
                column.child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(20.0))
                        .text_color(colors.on_surface_variant)
                        .child(artist),
                )
            })
            .when(!album.is_empty(), |column| {
                column.child(
                    div()
                        .w_full()
                        .truncate()
                        .text_size(px(16.0))
                        .text_color(colors.on_surface_variant)
                        .child(album),
                )
            })
            // Timeline. Android Auto has no seek command, so this only shows where the song is
            .child(
                div()
                    .w_full()
                    .mt(px(24.0))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .w_full()
                            .h(px(6.0))
                            .rounded(px(3.0))
                            .bg(colors.surface_container_highest)
                            .child(
                                div()
                                    .h_full()
                                    .w(relative(progress))
                                    .rounded(px(3.0))
                                    .bg(colors.primary),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .text_size(px(13.0))
                            .text_color(colors.on_surface_variant)
                            .child(clock(self.position))
                            .child(if duration > 0 {
                                clock(duration)
                            } else {
                                String::new()
                            }),
                    ),
            )
            .child(
                div()
                    .mt(px(8.0))
                    .flex()
                    .flex_row()
                    .justify_center()
                    .items_center()
                    .gap(px(16.0))
                    .child(indicator("icons/mdi/shuffle.svg", shuffle, colors))
                    .child(circle_button(
                        "media-previous",
                        "icons/mdi/skip-previous.svg",
                        56.0,
                        false,
                        available,
                        colors,
                        move |cx| previous.read(cx).media_previous(),
                    ))
                    .child(circle_button(
                        "media-play-pause",
                        if playing {
                            "icons/mdi/pause.svg"
                        } else {
                            "icons/mdi/play.svg"
                        },
                        76.0,
                        true,
                        available,
                        colors,
                        move |cx| play_pause.read(cx).media_play_pause(),
                    ))
                    .child(circle_button(
                        "media-next",
                        "icons/mdi/skip-next.svg",
                        56.0,
                        false,
                        available,
                        colors,
                        move |cx| next.read(cx).media_next(),
                    ))
                    .child(indicator(
                        if repeat_one {
                            "icons/mdi/repeat-once.svg"
                        } else {
                            "icons/mdi/repeat.svg"
                        },
                        repeat,
                        colors,
                    )),
            )
            .when(usb_connected, |column| {
                column.child(
                    div().mt(px(8.0)).flex().flex_row().justify_center().child(
                        div()
                            .id("media-shuffle-all")
                            .h(px(52.0))
                            .px(px(24.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .rounded_full()
                            .cursor_pointer()
                            .bg(colors.secondary_container)
                            .text_color(colors.on_secondary_container)
                            .on_click(|_, _, _| {
                                // The player handles commands in order, so it plays the queue
                                // the scan produces
                                UsbMediaPlayer::send(PlayerCommand::ShuffleAll);
                                UsbMediaPlayer::send(PlayerCommand::Play);
                            })
                            .child(
                                svg()
                                    .path("icons/mdi/shuffle.svg")
                                    .size(px(24.0))
                                    .text_color(colors.on_secondary_container),
                            )
                            .child("Shuffle all"),
                    ),
                )
            });

        div()
            .w_full()
            .h_full()
            .flex()
            .justify_center()
            .items_center()
            .child(
                div()
                    .w_full()
                    .max_w(px(1000.0))
                    .mx(px(32.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(48.0))
                    .child(art_frame)
                    .child(details),
            )
    }
}
