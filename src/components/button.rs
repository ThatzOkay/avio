use gpui::{
    App, Div, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, SharedString, Styled, div, prelude::FluentBuilder, px,
};

use crate::theme::colors;

pub fn button(
    cx: &mut App,
    title: &str,
    enabled: bool,
    on_click: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let colors = colors(cx);
    // The element id has to own its text, a borrowed &str can't outlive this call
    let title = SharedString::from(title.to_string());
    div()
        .id(title.clone())
        .flex()
        .justify_center()
        .items_center()
        .pl(px(24.0))
        .pr(px(24.0))
        .rounded(px(24.0))
        .bg(colors.primary)
        .h(px(52.0))
        .text_color(colors.on_primary)
        .when(enabled, |this| {
            this.on_click(move |_, window, cx| on_click(window, cx))
        })
        .child(title)
}
