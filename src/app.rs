use crate::store::{perf_store::capture, status_store::StatusStore};
use gpui::{
    AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Div, MouseButton, Pixels, Point, StatefulInteractiveElement, Stateful, Styled, TouchPhase, Window, div, prelude::FluentBuilder, px, rgba,
};

use crate::{
    components::{bottom_bar, clock::Clock, perf_overlay::PerfOverlay, top_bar::top_bar},
    theme::colors,
};

// Pointer id for the mouse; far from the small ids gpui gives touches
const MOUSE_POINTER_ID: i32 = i32::MAX;

#[derive(Clone, Copy)]
enum AaPointer {
    Down,
    Move,
    Up,
}

// Normalises a window position to 0..1 and forwards it to the Android Auto touch layer
fn send_aa_pointer(
    store: &Entity<StatusStore>,
    id: i32,
    phase: AaPointer,
    position: Point<Pixels>,
    window: &Window,
    cx: &mut gpui::App,
) {
    let size = window.viewport_size();
    let x = (f32::from(position.x) / f32::from(size.width)).clamp(0.0, 1.0) as f64;
    let y = (f32::from(position.y) / f32::from(size.height)).clamp(0.0, 1.0) as f64;
    store.update(cx, |store, _| match phase {
        AaPointer::Down => store.touch_down(id, x, y),
        AaPointer::Move => store.touch_move(id, x, y),
        AaPointer::Up => store.touch_up(id, x, y),
    });
}

// The transparent layer shown while projecting: touches and the mouse become Android Auto fingers
fn aa_touch_layer(store: Entity<StatusStore>) -> Stateful<Div> {
    // A mouse handler for one phase; each needs its own handle on the store
    let pointer = |phase: AaPointer| {
        let store = store.clone();
        move |position: Point<Pixels>, window: &Window, cx: &mut gpui::App| {
            send_aa_pointer(&store, MOUSE_POINTER_ID, phase, position, window, cx)
        }
    };
    let mouse_down = pointer(AaPointer::Down);
    let mouse_move = pointer(AaPointer::Move);
    let mouse_up = pointer(AaPointer::Up);
    let mouse_up_out = pointer(AaPointer::Up);

    div()
        .id("touch-area")
        .relative()
        .size_full()
        .bg(rgba(0x00000000))
        // Raw per-finger touches go straight to the phone as Android Auto multi-touch
        .on_touch(move |event, window, cx| {
            let phase = match event.phase {
                TouchPhase::Started => AaPointer::Down,
                TouchPhase::Moved => AaPointer::Move,
                TouchPhase::Ended | TouchPhase::Cancelled => AaPointer::Up,
            };
            send_aa_pointer(&store, event.id.0 as i32, phase, event.position, window, cx);
        })
        // A mouse acts as one more finger (touches never become mouse events here)
        .on_mouse_down(MouseButton::Left, move |e, window, cx| mouse_down(e.position, window, cx))
        .on_mouse_move(move |e, window, cx| {
            if e.pressed_button == Some(MouseButton::Left) {
                mouse_move(e.position, window, cx);
            }
        })
        .on_mouse_up(MouseButton::Left, move |e, window, cx| mouse_up(e.position, window, cx))
        .on_mouse_up_out(MouseButton::Left, move |e, window, cx| mouse_up_out(e.position, window, cx))
}

pub struct App {
    clock: Entity<Clock>,
    animation_probe: Option<Entity<crate::components::animation_probe::AnimationProbe>>,
    perf_overlay: Option<Entity<PerfOverlay>>,
}

impl App {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let perf = cx
            .global::<crate::store::perf_store::AppPerfStore>()
            .0
            .clone();
        let window_id = window.window_handle().window_id();
        let perf_overlay = perf
            .read(cx)
            .enabled()
            .then(|| cx.new(|cx| PerfOverlay::new(window_id, cx)));
        // The overlay comes and goes with the switch in the settings
        cx.subscribe(&perf, move |this, perf, _: &crate::store::perf_store::PerfToggled, cx| {
            this.perf_overlay = perf
                .read(cx)
                .enabled()
                .then(|| cx.new(|cx| PerfOverlay::new(window_id, cx)));
            cx.notify();
        })
        .detach();
        Self {
            clock: cx.new(Clock::new),
            animation_probe: (std::env::var("AVIO_PERF_ANIMATION").as_deref() == Ok("1"))
                .then(|| cx.new(|_| crate::components::animation_probe::AnimationProbe)),
            perf_overlay,
        }
    }
}

impl gpui::Render for App {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status_entity = cx
            .global::<crate::store::status_store::AppStatusStore>()
            .0
            .clone();
        let status_store = status_entity.read(cx);

        let _span = capture::Span::new("app_render");
        let router = cx.global::<crate::router::AppRouter>().0.clone();
        let colors = colors(cx);

        // While projecting, the shell is replaced entirely by a transparent layer so the video
        // plane underneath shows through. "host-ui" keeps the shell (resume screen).
        if status_store.aa_status().eq("connected") {
            return aa_touch_layer(status_entity)
                .children(self.animation_probe.clone())
                .children(self.perf_overlay.clone());
        }

        // App
        div()
            .id("app")
            .font_family("Roboto")
            .relative()
            .text_color(colors.on_surface)
            .flex()
            .flex_col()
            .size_full()
            .bg(colors.surface)
            // A tap anywhere but a text field or the keyboard puts the keyboard away
            .on_mouse_down(MouseButton::Left, |_, window, cx| {
                window.blur(cx);
                crate::components::keyboard::hide(cx);
            })
            // Top bar
            .child(
                div()
                    .w_full()
                    .h(px(70.0))
                    .mt(px(8.0))
                    .child(top_bar(self.clock.clone(), cx)),
            )
            // Main content
            .child(
                // min_h_0: a flex item won't shrink below its content otherwise, so a page taller
                // than the window would push the bottom bar out instead of being cut off
                div().p(px(16.0)).flex_1().min_h_0().child(
                    div()
                        .size_full()
                        .rounded(px(28.0))
                        .overflow_hidden()
                        .bg(colors.surface_container)
                        .child(router),
                ),
            )
            // Bottom bar
            .child(bottom_bar::bottom_bar(cx))
            // On-screen keyboard, only there while a text field is being edited. After the bottom
            // bar, so it is drawn over it.
            .child(cx.global::<crate::components::keyboard::AppKeyboard>().0.clone())
            .children(self.animation_probe.clone())
            .children(self.perf_overlay.clone())
    }
}
