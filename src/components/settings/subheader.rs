use gpui::{App, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, prelude::FluentBuilder, px};

use crate::{components::{settings::icon::icon, shared::spinner::spinner}, theme::colors};

pub fn subheader<T, I, F>(
    text: T,
    action_icon: Option<I>,
    busy: bool,
    on_action: F,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement + use<T, I, F>
where
    T: Into<SharedString>,
    I: Into<SharedString>,
    F: Fn(&mut Window, &mut App) + 'static,
{
    let colors = colors(cx);
    let text = text.into();

    div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(8.0))
        .child(
            div()
                .flex_1()
                .text_size(px(14.0))
                .text_color(colors.on_surface_variant)
                .pl(px(28.0))
                .py(px(8.0))
                .child(text.clone()),
        )
        .when(busy, |this| {
            this.child(
                div()
                    .mr(px(8.0))
                    .size(px(48.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(spinner(window, cx)),
            )
        })
        .when(!busy, |this| {
            if let Some(action_icon) = action_icon {
                // M3 standard icon button: a 48dp touch target around a 40dp round container, which
                // takes the state layer (on-surface-variant at 8% hovered, 10% pressed)
                let layer = colors.on_surface_variant;
                this.child(
                    div()
                        .id(text)
                        .mr(px(8.0))
                        .size(px(48.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .on_click(move |_, window, cx| on_action(window, cx))
                        .child(
                            div()
                                .id("subheader-action-layer")
                                .size(px(40.0))
                                .flex()
                                .items_center()
                                .justify_center()
                                .rounded_full()
                                .hover(|style| style.bg(layer.opacity(0.08)))
                                .active(|style| style.bg(layer.opacity(0.10)))
                                .child(icon(&action_icon.into(), 24.0, colors.on_surface_variant, colors.on_surface_variant)),
                        ),
                )
            } else {
                this
            }
        })
}
