use std::rc::Rc;

use gpui::{
    App, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, px,
};

use crate::theme::colors;

#[derive(Clone)]
pub struct Tab {
    pub label: String,
}

pub fn tabs(
    tabs: &[Tab],
    current_tab: &str,
    on_select: Rc<dyn Fn(&str, &mut App)>,
    cx: &mut App,
) -> impl IntoElement + use<> {
    let colors = colors(cx);
    div()
        .mt(px(16.0))
        .h(px(36.0))
        .max_w(px(220.0))
        .child(div().flex().flex_grow(1.0).flex_shrink(1.0).flex_auto())
        .child(
            div()
                .flex()
                .flex_grow(0.0)
                .flex_shrink(1.0)
                .flex_auto()
                .relative()
                .children(tabs.iter().map(|tab| {
                    let label = tab.label.clone();
                    let on_select = on_select.clone();
                    div()
                        .id(SharedString::from(label.clone()))
                        .cursor_pointer()
                        .text_color(if current_tab == label {
                            colors.primary
                        } else {
                            colors.on_primary
                        })
                        .pr(px(16.0))
                        .pl(px(16.0))
                        .relative()
                        .flex()
                        .justify_center()
                        .font_weight(FontWeight::NORMAL)
                        .text_size(px(16.0))
                        .on_click({
                            let label = label.clone();
                            move |_event, _window, cx| on_select(&label, cx)
                        })
                        .child(label.clone())
                        .child(if current_tab == label {
                            div()
                                .w_full()
                                .h(px(2.0))
                                .bg(colors.primary)
                                .absolute()
                                .bottom_0()
                                .left_0()
                        } else {
                            div()
                        })
                })),
        )
}
