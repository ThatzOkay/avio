use gpui::{
    AnyElement, App, ElementId, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px, svg,
};

use crate::{components::settings::icon::icon, theme::colors};

pub fn row(
    cx: &mut gpui::App,
    row_icon: &str,
    title: &str,
    sub_title: &str,
    enabled: bool,
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let on_click: Option<Box<dyn Fn(&mut Window, &mut App)>> =
        enabled.then(|| Box::new(on_click) as Box<dyn Fn(&mut Window, &mut App)>);
    row_with(cx, title.to_string(), row_icon, title, sub_title, false, None, on_click)
}

// A row with an optional control on the right and a check when it is the chosen one. It is only
// clickable when it has an `on_click`.
#[allow(clippy::too_many_arguments)]
pub fn row_with(
    cx: &mut App,
    id: impl Into<ElementId>,
    row_icon: &str,
    title: &str,
    sub_title: &str,
    selected: bool,
    trailing: Option<AnyElement>,
    on_click: Option<Box<dyn Fn(&mut Window, &mut App)>>,
) -> impl IntoElement {
    let colors = colors(cx);
    let enabled = on_click.is_some();

    div()
        .id(id)
        // No fixed width: 100% plus the side margins would stick out of the card
        .min_h(px(72.0))
        .mx(px(8.0))
        .px(px(16.0))
        .py(px(12.0))
        .flex()
        .flex_row()
        .items_center()
        .gap(px(16.0))
        .rounded(px(8.0))
        .when(enabled, |this| {
            this.cursor_pointer()
                .hover(|style| style.bg(colors.on_surface.opacity(0.08)))
        })
        .child(
            div()
                .size(px(40.0))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(row_icon, 24.0, colors.surface_container_high, colors.on_surface_variant)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .child(
                    div()
                        .text_size(px(16.0))
                        .text_color(colors.on_surface)
                        .truncate()
                        .child(title.to_string()),
                )
                .when(!sub_title.is_empty(), |this| {
                    this.child(
                        div()
                            .text_size(px(14.0))
                            .text_color(colors.on_surface_variant)
                            .child(sub_title.to_string()),
                    )
                }),
        )
        .children(trailing)
        .when(selected, |this| {
            this.child(
                svg()
                    .path("icons/mdi/check-circle-outline.svg")
                    .size(px(20.0))
                    .flex_none()
                    .text_color(colors.on_surface_variant),
            )
        })
        .when_some(on_click, |this, on_click| {
            this.on_click(move |_, window, cx| on_click(window, cx))
        })
}