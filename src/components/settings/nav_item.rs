use std::rc::Rc;

use gpui::{App, svg};
use gpui::{
    FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::{pages::settings::SettingsCategory, theme::colors};

pub fn nav_item(
    category: &SettingsCategory,
    active: &bool,
    on_click: Rc<dyn Fn(&'static str, &mut App)>,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let colors = colors(cx);

    let active_overlay = if *active {
        div()
            .absolute()
            .w_full()
            .h(px(48.0))
            .bg(colors.primary)
            .opacity(0.5)
            .rounded(px(24.0))
    } else {
        div()
    };

    let text_color = if *active {
        colors.on_primary
    } else {
        colors.on_surface_variant
    };

    div()
        .id(SharedString::from(category.id))
        .on_click({
            let id = category.id;
            let on_click = on_click.clone();
            move |_event, _window, cx| on_click(id, cx)
        })
        .mt(px(4.0))
        .flex()
        .pl(px(8.0))
        .pr(px(8.0))
        .pt(px(4.0))
        .pb(px(4.0))
        .rounded(px(24.0))
        .relative()
        .h(px(48.0))
        .items_center()
        .text_color(text_color)
        .child(active_overlay)
        .child(
            div().h(px(24.0)).w(px(56.0)).child(
                svg()
                    .ml(px(16.0))
                    .h(px(24.0))
                    .w(px(24.0))
                    .text_color(text_color)
                    .path(category.icon),
            ),
        )
        .child(
            div()
                .min_w(px(40.0))
                .text_size(px(13.0))
                .font_weight(FontWeight::MEDIUM)
                .text_color(text_color)
                .child(category.label),
        )
}
