use gpui::{Context, FontWeight, IntoElement, ParentElement, Render, Styled, Window, div, prelude::FluentBuilder};

use crate::{components::button::button, store::status_store::AppStatusStore, theme::colors};

#[derive(Default)]
pub struct Index {
    aa_status: String,
}

impl Render for Index {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = cx.global::<AppStatusStore>().0.clone();
        let store = store.read(cx);
        let android_auto = store.aa_status() == "host-ui";

        let content= if android_auto {
            button(cx, "Resume Android Auto", true, | _windows, app | {
                let store = app.global::<AppStatusStore>().0.clone();
                let store = store.read(app);

                store.resume();
            }).into_any_element()
        } else {
            div().child("Connected phone to start Android Auto").into_any_element()
        };

        let card_child = if android_auto {
            div()
                .flex()
                .items_center()
                .justify_center()
                .child(content)
        } else {
            div()
                .flex()
                .items_center()
                .text_center()
                .text_2xl()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(colors(cx).on_surface)
                .child("Connected phone to start Android Auto")
        };

        div()
            .w_full()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .child(card_child)
    }
}