use gpui::{
    App, FontWeight, InteractiveElement, IntoElement, MouseButton, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px, svg,
};

use crate::theme::Colors;

pub mod dab_radio;
pub mod fm_radio;

pub fn circle_button(
    id: &'static str,
    icon: &'static str,
    diameter: f32,
    primary: bool,
    enabled: bool,
    colors: Colors,
    on_click: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .w(px(diameter))
        .h(px(diameter))
        .flex_none()
        .flex()
        .justify_center()
        .items_center()
        .rounded_full()
        .bg(if primary {
            colors.primary
        } else {
            colors.surface_container_highest
        })
        .when(!enabled, |button| button.opacity(0.38))
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .on_click(move |_, _, cx| on_click(cx))
        })
        .child(
            svg()
                .path(icon)
                .size(px(diameter * 0.5))
                .text_color(if primary {
                    colors.on_primary
                } else {
                    colors.on_surface
                }),
        )
}

// A numbered slot that recalls its station on a click. gpui has no long-press, so saving the
// playing station into the slot is a right click.
#[allow(clippy::too_many_arguments)]
fn preset_button(
    id: SharedString,
    size: f32,
    label: String,
    saved: bool,
    active: bool,
    enabled: bool,
    colors: Colors,
    on_recall: impl Fn(&mut App) + 'static,
    on_save: impl Fn(&mut App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .w(px(size))
        .h(px(size))
        .px(px(6.0))
        .flex()
        .justify_center()
        .items_center()
        .rounded_full()
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .truncate()
        .bg(if active {
            colors.primary_container
        } else if saved {
            colors.secondary_container
        } else {
            colors.surface_container_highest
        })
        .text_color(if active {
            colors.on_primary_container
        } else if saved {
            colors.on_secondary_container
        } else {
            colors.on_surface_variant
        })
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .on_click(move |_, _, cx| on_recall(cx))
                .on_mouse_down(MouseButton::Right, move |_, _, cx| on_save(cx))
        })
        .child(label)
}

fn preset_hint(colors: Colors) -> impl IntoElement {
    div()
        .mt(px(8.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(6.0))
        .text_size(px(12.))
        .text_color(colors.on_surface_variant)
        .child(
            svg()
                .path("icons/mdi/star.svg")
                .size(px(12.0))
                .text_color(colors.on_surface_variant),
        )
        .child("tap to play, right-click to save")
}
