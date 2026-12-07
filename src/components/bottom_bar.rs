use gpui::{
    App, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div,
    px, svg,
};

use crate::{router::navigate, theme::colors};

pub struct BottomBar {}

pub fn bottom_bar(cx: &mut App) -> impl IntoElement + use<> {
    let colors = colors(cx);
    let router = cx.global::<crate::router::AppRouter>().0.clone();
    let routes = router.read_with(cx, |router, _| router.get_routes());
    let current_route = router.read_with(cx, |router, _| router.current_route.clone());
    let items = routes
        .into_iter()
        .filter(|route| (route.visible)(cx))
        .map(|route| {
            let active = route.name == current_route;
            let backdrop = if active {
                div()
                    .absolute()
                    .top(px(0.0))
                    .bottom(px(0.0))
                    .left(px(0.0))
                    .right(px(0.0))
                    .bg(colors.primary)
                    .opacity(0.12)
            } else {
                div()
            };

            div()
                .id(route.name.to_string())
                .flex()
                .items_center()
                .justify_center()
                .flex_grow_1()
                .max_w(px(168.0))
                .min_w(px(80.0))
                .h_full()
                .child(backdrop)
                .child(
                    div().w(px(64.0)).h(px(64.0)).flex_none().relative().child(
                        svg()
                            .path(route.icon.unwrap_or_default())
                            .text_color(if active {
                                colors.primary
                            } else {
                                colors.on_surface_variant
                            })
                            .size_full()
                            .absolute()
                            .top(px(0.0))
                            .left(px(0.0)),
                    ),
                )
                .on_click({
                    let name = route.name.clone();
                    move |_, _, cx| {
                        navigate(cx, &name);
                    }
                })
        });

    div()
        .h(px(70.0))
        .w_full()
        .flex()
        .justify_center()
        .children(items)
}
