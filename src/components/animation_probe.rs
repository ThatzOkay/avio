use gpui::{
    Animation, AnimationExt, Context, IntoElement, ParentElement, Render, Styled, Window, div, px,
    rgb,
};
use std::time::Duration;

/// A moving marker that exercises GPUI's real animation scheduler. Kept in a
/// separate entity so animation does not rebuild the entire application view.
pub struct AnimationProbe;

impl Render for AnimationProbe {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::debug_log!("active={}, refresh={:?}", window.is_window_active(), window.refresh_interval(cx));
        div()
            .absolute()
            .left(px(24.0))
            .bottom(px(90.0))
            .w(px(320.0))
            .h(px(12.0))
            .bg(rgb(0x353535))
            .child(
                div()
                    .absolute()
                    .w(px(24.0))
                    .h(px(12.0))
                    .bg(rgb(0x65d9ef))
                    .with_animation(
                        "perf-animation-probe",
                        Animation::new(Duration::from_secs(2)).repeat(),
                        |element, progress| {
                            let phase = if progress < 0.5 {
                                progress * 2.0
                            } else {
                                (1.0 - progress) * 2.0
                            };
                            element.left(px(phase * 296.0))
                        },
                    ),
            )
    }
}
