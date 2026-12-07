use gpui::{App, Div, IntoElement, ParentElement, Styled, Window, div, px};

use crate::theme::colors;

pub fn card(cx: &mut App) -> Div {
    let colors = colors(cx);

    div()
        .w_full()
        .h_auto()
        .rounded(px(12.0))
        .bg(colors.surface_container_high)
        .py(px(8.0))
        .flex()
        .flex_col()
        .gap_0()
}
