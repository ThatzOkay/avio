use std::{rc::Rc, time::Duration};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Context, FontWeight, IntoElement, ParentElement,
    InteractiveElement, Render, ScrollHandle, StatefulInteractiveElement, Styled, Window, div, px,
};

use crate::{
    components::settings::{
        nav_item::nav_item, pages::{
            about::about, android_auto::android_auto, bluetooth::bluetooth,
            connected_devices::connected_devices, dongle::dongle, display::display, network::network,
            radio::radio, sound::sound, updates::updates,
        },
    }, ease_out_cubic, theme::colors,
};

pub struct Settings {
    currently_selected: &'static str,
    scroll: ScrollHandle,
    // Whether this page already follows the keyboard
    follows_keyboard: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            currently_selected: "connected-devices",
            scroll: ScrollHandle::new(),
            follows_keyboard: false,
        }
    }
}

type PageFn = fn(&mut Window, &mut App) -> AnyElement;

pub struct SettingsCategory {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    /// `None` until the page is implemented.
    page: Option<PageFn>,
}

/// Wraps a page builder into a `PageFn` so each category only names its function.
macro_rules! page {
    ($f:path) => {
        Some(|window, cx| $f(window, cx).into_any_element())
    };
}

static CATEGORIES: &[SettingsCategory] = &[
    SettingsCategory {
        id: "connected-devices",
        label: "Connected Devices",
        icon: "icons/mdi/cellphone.svg",
        page: page!(connected_devices),
    },
    SettingsCategory {
        id: "dongle",
        label: "Dongle",
        icon: "icons/mdi/car-info.svg",
        page: page!(dongle),
    },
    SettingsCategory {
        id: "bluetooth",
        label: "Bluetooth",
        icon: "icons/mdi/bluetooth.svg",
        page: page!(bluetooth),
    },
    SettingsCategory {
        id: "sound",
        label: "Sound",
        icon: "icons/mdi/volume-high.svg",
        page: page!(sound),
    },
    SettingsCategory {
        id: "display",
        label: "Display",
        icon: "icons/mdi/monitor.svg",
        page: page!(display),
    },
    SettingsCategory {
        id: "android-auto",
        label: "Android Auto",
        icon: "icons/mdi/car.svg",
        page: page!(android_auto),
    },
    SettingsCategory {
        id: "radio",
        label: "Radio",
        icon: "icons/mdi/radio.svg",
        page: page!(radio),
    },
    SettingsCategory {
        id: "network",
        label: "Network",
        icon: "icons/mdi/wifi.svg",
        page: page!(network),
    },
    SettingsCategory {
        id: "updates",
        label: "Updates",
        icon: "icons/mdi/update.svg",
        page: page!(updates),
    },
    SettingsCategory {
        id: "about",
        label: "About",
        icon: "icons/mdi/information-outline.svg",
        page: page!(about),
    },
];

impl Render for Settings {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let entity = cx.entity();
        let on_click: Rc<dyn Fn(&'static str, &mut App)> = Rc::new(move |id, cx| {
            crate::components::keyboard::hide(cx);
            entity.update(cx, |this, cx| {
                this.currently_selected = id;
                cx.notify();
            });
        });

        let colors = colors(cx);
        // The keyboard scrolls the field being edited into view in here
        crate::components::keyboard::track_scroll(cx, &self.scroll);
        // The keyboard covers the bottom of the page, so room is added under the content for the
        // last field to scroll clear of it
        let keyboard = cx.global::<crate::components::keyboard::AppKeyboard>().0.clone();
        if !self.follows_keyboard {
            self.follows_keyboard = true;
            cx.subscribe(&keyboard, |_, _, _: &crate::components::keyboard::LayoutChanged, cx| {
                cx.notify()
            })
            .detach();
        }
        let keyboard_room = keyboard.read(cx).room();

        let page = CATEGORIES
            .iter()
            .find(|category| category.id == self.currently_selected)
            .and_then(|category| category.page)
            .map(|build| build(window, cx))
            .unwrap_or_else(|| div().child("Page not found").into_any_element());

        div()
            .flex()
            .w_full()
            .h_full()
            .child(
                div()
                    .h_full()
                    .w(px(280.0))
                    .flex()
                    .flex_col()
                    .flex_shrink_0()
                    .child(
                        div()
                            .pl(px(16.0))
                            .pr(px(24.0))
                            .pt(px(16.0))
                            .pb(px(16.0))
                            .text_color(colors.on_surface)
                            .bg(colors.surface_container_low)
                            .font_weight(FontWeight::MEDIUM)
                            .text_size(px(22.0))
                            .child("Settings"),
                    )
                    .child(
                        div()
                            .p(px(8.0))
                            .w_full()
                            .h_full()
                            .text_color(colors.on_surface)
                            .bg(colors.surface_container_low)
                            .scrollbar_width(px(1.0))
                            .children(CATEGORIES.iter().map(|category| {
                                nav_item(
                                    category,
                                    &(self.currently_selected == category.id),
                                    on_click.clone(),
                                    cx,
                                )
                            })),
                    ),
            )
            .child(div().h_full().w(px(1.0)).bg(colors.surface))
            .child(
                div()
                    .flex_grow_1()
                    .relative()
                    .overflow_hidden()
                    .h_full()
                    .child(
                        div()
                            .id("settings-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(
                        div()
                            .pt(px(28.0))
                            .pb(px(28.0 + keyboard_room))
                            .pl(px(32.0))
                            .pr(px(32.0))
                            .child(page)
                            .with_animation(
                                self.currently_selected,
                                Animation::new(Duration::from_millis(300))
                                    .with_easing(ease_out_cubic),
                                |element, delta| {
                                    element.opacity(delta).left(px((1.0 - delta) * 32.0))
                                },
                            ),
                            ),
                    ),
            )
    }
}