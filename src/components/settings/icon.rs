use gpui::{Hsla, IntoElement, ParentElement, Styled, div, px, svg};

pub fn icon(url: &str, size: f32, backdrop: Hsla, color: Hsla) -> impl IntoElement + use<> {
    let backdrop = div()
        .absolute()
        .top(px(0.0))
        .bottom(px(0.0))
        .left(px(0.0))
        .right(px(0.0))
        .bg(backdrop)
        .opacity(0.12);

    div()
        .w(px(size))
        .h(px(size))
        .flex_none()
        .relative()
        .child(backdrop)
        .child(
            svg()
                .size_full()
                .absolute()
                .top(px(0.0))
                .left(px(0.0))
                .text_color(color)
                .path(url),
        )
}
