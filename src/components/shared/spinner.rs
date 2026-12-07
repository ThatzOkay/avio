use std::time::Duration;

use gpui::{App, IntoElement, ParentElement, Styled, TimedTransformation, Transformation, Window, div, px, svg};

use crate::theme::colors;

pub fn spinner(_window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);

    div()
        .w_full()
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .size(px(24.0))
                .path("icons/mdi/refresh.svg")
                .text_color(colors.on_surface)
                .with_timed_transformation(TimedTransformation::rotation(
                    Duration::from_millis(800),
                    Transformation::default(),
                )),
        )
}