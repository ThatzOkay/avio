use gpui::{App, Entity, IntoElement, ParentElement, Styled, div};

use crate::{components::clock::Clock, theme::colors};

pub fn top_bar(clock: Entity<Clock>, cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);

    div()
        .size_full()
        .flex()
        .flex_row()
        .child(div().flex().flex_grow_1())
        .child(
            div()
                .flex()
                .flex_grow_1()
                .justify_center()
                .items_center()
                .text_color(colors.on_surface)
                .child(clock),
        )
        .child(div().flex().flex_grow_1())
}
