use gpui::{App, IntoElement, Styled, div, px};

use crate::theme::colors;

pub fn divider(cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);

    div()
        .w_full()
        .h(px(1.0))
        .my_2()
        .bg(colors.on_surface.opacity(0.12))
}
