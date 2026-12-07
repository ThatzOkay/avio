use chrono::Local;
use gpui::*;
use std::time::Duration;

pub struct Clock {
    _task: Task<()>,
}

impl Clock {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let task = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;

                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        });

        Self { _task: task }
    }
}

impl Render for Clock {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .text_3xl()
            .font_weight(FontWeight::BOLD)
            .child(Local::now().format("%H:%M").to_string())
    }
}
