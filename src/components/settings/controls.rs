//! Inputs the settings pages share: switch, chips, slider, text field and the base color picker.

use std::{cell::Cell, rc::Rc};

use gpui::{
    App, Bounds, ElementId, Entity, FocusHandle, InteractiveElement, IntoElement, MouseButton,
    ParentElement, Pixels, SharedString, StatefulInteractiveElement, Styled, TextRun, Window,
    canvas, div, font, hsla, linear_color_stop, linear_gradient, prelude::FluentBuilder, px, relative, svg,
};

use crate::theme::Colors;

pub fn page_title(colors: Colors, text: &str) -> impl IntoElement {
    div()
        .mb(px(4.0))
        .text_size(px(24.0))
        .text_color(colors.on_surface)
        .child(text.to_string())
}

// A line of body text under a card, or inside it
pub fn caption(colors: Colors, text: &str) -> impl IntoElement {
    div()
        .w_full()
        .pl(px(28.0))
        .pb(px(8.0))
        .text_size(px(14.0))
        .text_color(colors.on_surface_variant)
        .child(text.to_string())
}

// Material 3 switch: off is an outlined track with a small handle, on is a filled primary track
pub fn switch(
    id: impl Into<ElementId>,
    checked: bool,
    enabled: bool,
    colors: Colors,
    on_toggle: impl Fn(bool, &mut App) + 'static,
) -> impl IntoElement {
    let handle = if checked { 24.0 } else { 16.0 };
    div()
        .id(id)
        .w(px(52.0))
        .h(px(32.0))
        .flex_none()
        .relative()
        .rounded_full()
        .border_2()
        .border_color(if checked {
            colors.primary
        } else {
            colors.outline
        })
        .bg(if checked {
            colors.primary
        } else {
            colors.surface_container_highest
        })
        .when(!enabled, |track| track.opacity(0.38))
        .when(enabled, |track| {
            track
                .cursor_pointer()
                .on_click(move |_, _, cx| on_toggle(!checked, cx))
        })
        .child(
            div()
                .absolute()
                .w(px(handle))
                .h(px(handle))
                .left(px(if checked { 22.0 } else { 6.0 }))
                .top(px((28.0 - handle) / 2.0))
                .rounded_full()
                .bg(if checked {
                    colors.on_primary
                } else {
                    colors.outline
                }),
        )
}

// A row of outlined choices. `options` is (label, value) and `current` is the active value.
pub fn chips(
    id: &'static str,
    options: &[(&str, &str)],
    current: &str,
    colors: Colors,
    on_select: impl Fn(&str, &mut App) + 'static,
) -> impl IntoElement {
    let on_select = Rc::new(on_select);
    div()
        .flex()
        .flex_row()
        .gap(px(8.0))
        .children(options.iter().map(|(label, value)| {
            let active = *value == current;
            let on_select = on_select.clone();
            let value = value.to_string();
            div()
                .id(SharedString::from(format!("{id}-{value}")))
                .h(px(32.0))
                .px(px(16.0))
                .flex()
                .items_center()
                .rounded_full()
                .border_1()
                .border_color(if active {
                    colors.primary
                } else {
                    colors.on_surface_variant
                })
                .when(active, |chip| chip.bg(colors.primary.opacity(0.12)))
                .text_size(px(14.0))
                .text_color(if active {
                    colors.primary
                } else {
                    colors.on_surface_variant
                })
                .cursor_pointer()
                .on_click(move |_, _, cx| on_select(&value, cx))
                .child(label.to_string())
        }))
}

// The track's bounds are only known after it was laid out, so a canvas inside it reports them
fn track_bounds(bounds: &Rc<Cell<Bounds<Pixels>>>) -> impl IntoElement {
    let bounds = bounds.clone();
    canvas(move |area, _, _| bounds.set(area), |_, _, _, _| {}).absolute().size_full()
}

fn fraction_at(bounds: &Cell<Bounds<Pixels>>, x: Pixels) -> Option<f32> {
    let area = bounds.get();
    let width = area.size.width.as_f32();
    if width <= 0.0 {
        return None;
    }
    Some(((x.as_f32() - area.origin.x.as_f32()) / width).clamp(0.0, 1.0))
}

// A horizontal slider with optional icons at either end. Dragging reports every new value.
#[allow(clippy::too_many_arguments)]
pub fn slider(
    id: impl Into<ElementId>,
    value: f32,
    from: f32,
    to: f32,
    step: f32,
    start_icon: Option<&'static str>,
    end_icon: Option<&'static str>,
    colors: Colors,
    on_change: impl Fn(f32, &mut App) + 'static,
) -> impl IntoElement {
    let bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let fraction = if to > from {
        ((value - from) / (to - from)).clamp(0.0, 1.0)
    } else {
        0.0
    };

    let apply: Rc<dyn Fn(Pixels, &mut App)> = {
        let bounds = bounds.clone();
        Rc::new(move |x, cx| {
            let Some(fraction) = fraction_at(&bounds, x) else {
                return;
            };
            let mut next = from + fraction * (to - from);
            if step > 0.0 {
                next = (next / step).round() * step;
            }
            on_change(next.clamp(from, to), cx);
        })
    };

    let icon = move |path: &'static str| {
        svg()
            .path(path)
            .size(px(18.0))
            .flex_none()
            .text_color(colors.primary)
    };

    div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .gap(px(16.0))
        .children(start_icon.map(icon))
        .child(
            div()
                .id(id)
                .flex_1()
                .h(px(32.0))
                .relative()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, {
                    let apply = apply.clone();
                    move |event, _, cx| apply(event.position.x, cx)
                })
                .on_mouse_move(move |event, _, cx| {
                    if event.dragging() {
                        apply(event.position.x, cx);
                    }
                })
                .child(track_bounds(&bounds))
                .child(
                    div()
                        .absolute()
                        .left(px(0.0))
                        .right(px(0.0))
                        .top(px(14.0))
                        .h(px(4.0))
                        .rounded_full()
                        .bg(colors.surface_container_highest)
                        .child(
                            div()
                                .h_full()
                                .w(relative(fraction))
                                .rounded_full()
                                .bg(colors.primary),
                        ),
                )
                .child(
                    div()
                        .absolute()
                        .top(px(6.0))
                        .left(relative(fraction))
                        .ml(px(-10.0))
                        .w(px(20.0))
                        .h(px(20.0))
                        .rounded_full()
                        .bg(colors.primary),
                ),
        )
        .children(end_icon.map(icon))
}

// The text the caret placement measures, so it has to match what is drawn
const FIELD_FONT: &str = "Roboto";
const FIELD_TEXT_SIZE: f32 = 16.0;

pub struct TextFieldState {
    focus: FocusHandle,
    pub text: String,
    // Byte offset of the caret in `text`, always on a char boundary
    cursor: usize,
    // Where the text line was last drawn, so the keyboard can scroll the field into view
    pub line_bounds: Rc<Cell<Bounds<Pixels>>>,
}

impl TextFieldState {
    // Adds typed or pasted text at the caret, dropping what the field doesn't take. True when
    // something was added.
    pub fn insert(&mut self, text: &str, numeric: bool) -> bool {
        let accepted: String = text
            .chars()
            .filter(|c| *c != '\n' && (!numeric || c.is_ascii_digit()))
            .collect();
        self.text.insert_str(self.cursor, &accepted);
        self.cursor += accepted.len();
        !accepted.is_empty()
    }

    // Removes the char before the caret
    pub fn backspace(&mut self) -> bool {
        let Some(previous) = self.text[..self.cursor].chars().next_back() else {
            return false;
        };
        self.cursor -= previous.len_utf8();
        self.text.remove(self.cursor);
        true
    }

    // Removes the char after the caret
    pub fn delete(&mut self) -> bool {
        if self.cursor >= self.text.len() {
            return false;
        }
        self.text.remove(self.cursor);
        true
    }

    pub fn move_left(&mut self) {
        if let Some(previous) = self.text[..self.cursor].chars().next_back() {
            self.cursor -= previous.len_utf8();
        }
    }

    pub fn move_right(&mut self) {
        if let Some(next) = self.text[self.cursor..].chars().next() {
            self.cursor += next.len_utf8();
        }
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    // Replaces the text, with the caret at the end
    pub fn set_text(&mut self, text: String) {
        self.cursor = text.len();
        self.text = text;
    }

    // The caret goes before the `chars`th char
    fn set_cursor_to_char(&mut self, chars: usize) {
        self.cursor = self
            .text
            .char_indices()
            .nth(chars)
            .map_or(self.text.len(), |(at, _)| at);
    }
}

// Created before the field is drawn so event handlers (to clear it, say) can hold on to it
pub fn text_field_state(
    window: &mut Window,
    cx: &mut App,
    id: &'static str,
) -> Entity<TextFieldState> {
    window.use_keyed_state(id, cx, |_, cx| TextFieldState {
        focus: cx.focus_handle(),
        text: String::new(),
        cursor: 0,
        line_bounds: Rc::default(),
    })
}

// A single-line text box. It keeps what is typed in `state`; `sync` overwrites that with an outside
// value while the box isn't focused, so a value changed elsewhere shows up. `on_change` gets the
// whole text after every edit.
#[allow(clippy::too_many_arguments)]
pub fn text_field(
    state: &Entity<TextFieldState>,
    id: &'static str,
    label: &str,
    sync: Option<String>,
    numeric: bool,
    password: bool,
    window: &mut Window,
    cx: &mut App,
    colors: Colors,
    on_change: impl Fn(&str, &mut App) + 'static,
) -> impl IntoElement {
    let on_change: Rc<dyn Fn(&str, &mut App)> = Rc::new(on_change);
    let focus = state.read(cx).focus.clone();
    let focused = focus.is_focused(window);

    if let Some(outside) = sync
        && !focused
        && state.read(cx).text != outside
    {
        state.update(cx, |field, _| field.set_text(outside));
    }

    let (before, after) = {
        let field = state.read(cx);
        let (before, after) = field.text.split_at(field.cursor);
        let shown = |text: &str| {
            if password {
                "•".repeat(text.chars().count())
            } else {
                text.to_string()
            }
        };
        (shown(before), shown(after))
    };
    let line_bounds = state.read(cx).line_bounds.clone();

    div()
        .id(id)
        .track_focus(&focus)
        .w_full()
        .min_w_0()
        .h(px(52.0))
        .px(px(12.0))
        .flex()
        .flex_col()
        .justify_center()
        .rounded(px(4.0))
        .border_color(if focused {
            colors.primary
        } else {
            colors.outline
        })
        .when(focused, |field| field.border_2())
        .when(!focused, |field| field.border_1())
        .cursor_text()
        .on_mouse_down(MouseButton::Left, {
            let (focus, state, on_change) = (focus.clone(), state.clone(), on_change.clone());
            let line_bounds = line_bounds.clone();
            move |event, window, cx| {
                // A tap on a field is not a tap away from it
                cx.stop_propagation();
                focus.focus(window, cx);
                window.request_virtual_keyboard();
                // Put the caret between the chars nearest the tap
                let text = state.read(cx).text.clone();
                let shown = if password {
                    "•".repeat(text.chars().count())
                } else {
                    text
                };
                let run = TextRun {
                    len: shown.len(),
                    font: font(FIELD_FONT),
                    color: hsla(0.0, 0.0, 0.0, 1.0),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                };
                let line = window.text_system().shape_line(
                    shown.clone().into(),
                    px(FIELD_TEXT_SIZE),
                    &[run],
                    None,
                );
                let x = event.position.x - line_bounds.get().origin.x;
                let at = line.closest_index_for_x(x).min(shown.len());
                let chars = shown
                    .char_indices()
                    .take_while(|(index, _)| *index < at)
                    .count();
                state.update(cx, |field, cx| {
                    field.set_cursor_to_char(chars);
                    cx.notify();
                });
                crate::components::keyboard::show(cx, state.clone(), numeric, on_change.clone());
            }
        })
        .on_key_down({
            let state = state.clone();
            move |event, window, cx| {
                let key = &event.keystroke;
                let held = key.modifiers.control || key.modifiers.platform;

                let changed = state.update(cx, |field, cx| {
                    let mut edited = false;
                    match key.key.as_str() {
                        "backspace" => edited = field.backspace(),
                        "delete" => edited = field.delete(),
                        "left" => {
                            field.move_left();
                            cx.notify();
                        }
                        "right" => {
                            field.move_right();
                            cx.notify();
                        }
                        "home" => {
                            field.set_cursor_to_char(0);
                            cx.notify();
                        }
                        "end" => {
                            field.set_cursor_to_char(usize::MAX);
                            cx.notify();
                        }
                        "v" if held => {
                            if let Some(pasted) = cx.read_from_clipboard().and_then(|c| c.text()) {
                                edited = field.insert(&pasted, numeric);
                            }
                        }
                        "enter" | "escape" => return None,
                        _ if !held && !key.modifiers.alt => {
                            if let Some(typed) = &key.key_char {
                                edited = field.insert(typed, numeric);
                            }
                        }
                        _ => {}
                    }
                    if edited {
                        cx.notify();
                    }
                    Some(edited.then(|| field.text.clone()))
                });

                match changed {
                    Some(Some(text)) => on_change(&text, cx),
                    Some(None) => {}
                    // Enter and escape leave the box
                    None => {
                        window.blur(cx);
                        crate::components::keyboard::hide(cx);
                    }
                }
            }
        })
        .child(
            div()
                .text_size(px(12.0))
                .text_color(if focused {
                    colors.primary
                } else {
                    colors.on_surface_variant
                })
                .child(label.to_string()),
        )
        .child(
            div()
                .h(px(22.0))
                .flex()
                .flex_row()
                .items_center()
                .relative()
                .font_family(FIELD_FONT)
                .text_size(px(FIELD_TEXT_SIZE))
                .text_color(colors.on_surface)
                .child(track_bounds(&line_bounds))
                .child(before)
                .when(focused, |line| {
                    line.child(div().w(px(2.0)).h(px(18.0)).bg(colors.primary))
                })
                .child(after),
        )
}

#[derive(Clone, Copy, PartialEq)]
struct Hsv {
    hue: f32,
    sat: f32,
    val: f32,
}

impl Hsv {
    fn from_hex(hex: &str) -> Option<Self> {
        let digits = hex.strip_prefix('#')?;
        if digits.len() != 6 {
            return None;
        }
        let channel = |at: usize| u8::from_str_radix(&digits[at..at + 2], 16).ok();
        let (r, g, b) = (
            channel(0)? as f32 / 255.0,
            channel(2)? as f32 / 255.0,
            channel(4)? as f32 / 255.0,
        );
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let hue = if delta == 0.0 {
            0.0
        } else if max == r {
            ((g - b) / delta).rem_euclid(6.0) / 6.0
        } else if max == g {
            ((b - r) / delta + 2.0) / 6.0
        } else {
            ((r - g) / delta + 4.0) / 6.0
        };
        Some(Self {
            hue,
            sat: if max == 0.0 { 0.0 } else { delta / max },
            val: max,
        })
    }

    fn rgb(self) -> (u8, u8, u8) {
        let sector = (self.hue * 6.0).floor();
        let fraction = self.hue * 6.0 - sector;
        let p = self.val * (1.0 - self.sat);
        let q = self.val * (1.0 - fraction * self.sat);
        let t = self.val * (1.0 - (1.0 - fraction) * self.sat);
        let (r, g, b) = match sector as i32 % 6 {
            0 => (self.val, t, p),
            1 => (q, self.val, p),
            2 => (p, self.val, t),
            3 => (p, q, self.val),
            4 => (t, p, self.val),
            _ => (self.val, p, q),
        };
        let byte = |channel: f32| (channel * 255.0).round() as u8;
        (byte(r), byte(g), byte(b))
    }

    fn hex(self) -> String {
        let (r, g, b) = self.rgb();
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    fn color(self) -> gpui::Hsla {
        let (r, g, b) = self.rgb();
        crate::utils::to_hsla_u32(((r as u32) << 16) | ((g as u32) << 8) | b as u32)
    }
}

struct PickerState {
    color: Hsv,
    dragging: bool,
}

// Saturation/value square and hue bar. The seed is only reported when a drag ends, since every
// new seed rebuilds the whole palette.
pub fn color_picker(
    seed: &str,
    window: &mut Window,
    cx: &mut App,
    colors: Colors,
    on_pick: impl Fn(String, &mut App) + 'static,
) -> impl IntoElement {
    let state = window.use_keyed_state("base-color-picker", cx, |_, _| PickerState {
        color: Hsv {
            hue: 0.0,
            sat: 0.0,
            val: 1.0,
        },
        dragging: false,
    });

    // Follow the seed unless the user is dragging. A grey seed has no hue, so keep the last one.
    if !state.read(cx).dragging
        && let Some(seed) = Hsv::from_hex(seed)
    {
        state.update(cx, |picker, _| {
            let hue = if seed.sat > 0.0 && seed.val > 0.0 {
                seed.hue
            } else {
                picker.color.hue
            };
            picker.color = Hsv { hue, ..seed };
        });
    }

    let current = state.read(cx).color;
    let on_pick = Rc::new(on_pick);

    let square_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));
    let hue_bounds = Rc::new(Cell::new(Bounds::<Pixels>::default()));

    let drag_square: Rc<dyn Fn(gpui::Point<Pixels>, &mut App)> = {
        let (state, bounds) = (state.clone(), square_bounds.clone());
        Rc::new(move |position, cx| {
            let area = bounds.get();
            let height = area.size.height.as_f32();
            let Some(sat) = fraction_at(&bounds, position.x) else {
                return;
            };
            if height <= 0.0 {
                return;
            }
            let val = 1.0 - ((position.y.as_f32() - area.origin.y.as_f32()) / height).clamp(0.0, 1.0);
            state.update(cx, |picker, cx| {
                picker.dragging = true;
                picker.color.sat = sat;
                picker.color.val = val;
                cx.notify();
            });
        })
    };
    let drag_hue: Rc<dyn Fn(Pixels, &mut App)> = {
        let (state, bounds) = (state.clone(), hue_bounds.clone());
        Rc::new(move |x, cx| {
            let Some(hue) = fraction_at(&bounds, x) else {
                return;
            };
            state.update(cx, |picker, cx| {
                picker.dragging = true;
                picker.color.hue = hue.min(0.999);
                cx.notify();
            });
        })
    };
    let release: Rc<dyn Fn(&mut App)> = {
        let state = state.clone();
        Rc::new(move |cx| {
            let (was_dragging, picked) = state.update(cx, |picker, cx| {
                let was = picker.dragging;
                picker.dragging = false;
                cx.notify();
                (was, picker.color.hex())
            });
            if was_dragging {
                on_pick(picked, cx);
            }
        })
    };

    let white = hsla(0.0, 0.0, 1.0, 1.0);
    let clear_white = hsla(0.0, 0.0, 1.0, 0.0);
    let clear_black = hsla(0.0, 0.0, 0.0, 0.0);
    let black = hsla(0.0, 0.0, 0.0, 1.0);

    let square = div()
        .id("base-color-square")
        .w_full()
        .h(px(150.0))
        .relative()
        .rounded(px(8.0))
        .overflow_hidden()
        .cursor_crosshair()
        .bg(Hsv {
            hue: current.hue,
            sat: 1.0,
            val: 1.0,
        }
        .color())
        .child(track_bounds(&square_bounds))
        .child(
            div()
                .absolute()
                .size_full()
                .bg(linear_gradient(
                    90.0,
                    linear_color_stop(white, 0.0),
                    linear_color_stop(clear_white, 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .size_full()
                .bg(linear_gradient(
                    180.0,
                    linear_color_stop(clear_black, 0.0),
                    linear_color_stop(black, 1.0),
                )),
        )
        .child(
            div()
                .absolute()
                .left(relative(current.sat))
                .top(relative(1.0 - current.val))
                .ml(px(-10.0))
                .mt(px(-10.0))
                .w(px(20.0))
                .h(px(20.0))
                .rounded_full()
                .border_3()
                .border_color(white)
                .bg(current.color()),
        )
        .on_mouse_down(MouseButton::Left, {
            let drag = drag_square.clone();
            move |event, _, cx| drag(event.position, cx)
        })
        .on_mouse_move({
            let drag = drag_square.clone();
            move |event, _, cx| {
                if event.dragging() {
                    drag(event.position, cx);
                }
            }
        })
        .on_mouse_up(MouseButton::Left, {
            let release = release.clone();
            move |_, _, cx| release(cx)
        })
        .on_mouse_up_out(MouseButton::Left, {
            let release = release.clone();
            move |_, _, cx| release(cx)
        });

    // gpui gradients have two stops, so the hue bar is six of them side by side
    let hue_color = |hue: f32| {
        Hsv {
            hue: hue.min(0.999),
            sat: 1.0,
            val: 1.0,
        }
        .color()
    };
    let hue_bar = div()
        .id("base-color-hue")
        .w_full()
        .h(px(16.0))
        .relative()
        .rounded(px(8.0))
        .cursor_pointer()
        .child(track_bounds(&hue_bounds))
        .child(
            div()
                .absolute()
                .size_full()
                .flex()
                .flex_row()
                .rounded(px(8.0))
                .overflow_hidden()
                .children((0..6).map(|segment| {
                    let start = segment as f32 / 6.0;
                    div().flex_1().h_full().bg(linear_gradient(
                        90.0,
                        linear_color_stop(hue_color(start), 0.0),
                        linear_color_stop(hue_color(start + 1.0 / 6.0), 1.0),
                    ))
                })),
        )
        .child(
            div()
                .absolute()
                .top(px(-2.0))
                .left(relative(current.hue))
                .ml(px(-10.0))
                .w(px(20.0))
                .h(px(20.0))
                .rounded_full()
                .border_3()
                .border_color(white)
                .bg(hue_color(current.hue)),
        )
        .on_mouse_down(MouseButton::Left, {
            let drag = drag_hue.clone();
            move |event, _, cx| drag(event.position.x, cx)
        })
        .on_mouse_move(move |event, _, cx| {
            if event.dragging() {
                drag_hue(event.position.x, cx);
            }
        })
        .on_mouse_up(MouseButton::Left, {
            let release = release.clone();
            move |_, _, cx| release(cx)
        })
        .on_mouse_up_out(MouseButton::Left, move |_, _, cx| release(cx));

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(12.0))
        .child(square)
        .child(hue_bar)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(12.0))
                .child(
                    div()
                        .w(px(32.0))
                        .h(px(32.0))
                        .rounded_full()
                        .border_2()
                        .border_color(colors.outline_variant)
                        .bg(current.color()),
                )
                .child(
                    div()
                        .text_size(px(14.0))
                        .text_color(colors.on_surface_variant)
                        .child(current.hex().to_uppercase()),
                ),
        )
}
