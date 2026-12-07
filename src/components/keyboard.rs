//! On-screen keyboard in the Material 3 style, for the head unit's touch screen. A text field asks
//! for it with `show` when it is tapped; the keys type into that field.

use std::{
    cell::Cell,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui::{
    Animation, AnimationExt, AnyElement, App, Bounds, Context, Entity, EventEmitter,
    Global, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Pixels, Render,
    ScrollHandle, SharedString, StatefulInteractiveElement, Styled, Window, div, point, px, svg,
};

use crate::components::settings::controls::TextFieldState;
use crate::ease_out_cubic;
use crate::theme::{Colors, colors};

#[derive(Clone)]
struct Target {
    field: Entity<TextFieldState>,
    numeric: bool,
    on_change: Rc<dyn Fn(&str, &mut App)>,
}

// A tap on shift capitalises the next letter, a second tap right after locks capitals on
#[derive(Clone, Copy, Default, PartialEq)]
enum Shift {
    #[default]
    Off,
    Once,
    Locked,
}

const DOUBLE_TAP: Duration = Duration::from_millis(350);
const LONG_PRESS: Duration = Duration::from_millis(450);
const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_EVERY: Duration = Duration::from_millis(50);
// How long the keyboard takes to slide in or out
const SLIDE: Duration = Duration::from_millis(220);
// The strip with the hide button above the keys
const HIDE_STRIP: f32 = 32.0;
// The keyboard covers the bottom bar, so the page only has to make room for what sticks out
const BOTTOM_BAR: f32 = 70.0;

#[derive(Default)]
pub struct KeyboardState {
    target: Option<Target>,
    shift: Shift,
    last_shift_tap: Option<Instant>,
    symbols: bool,
    // The accented variants of a letter that is being held down
    popup: Option<Vec<String>>,
    // Bumped on every press and release, so a delayed action can tell it is out of date
    press: u64,
    long_pressed: bool,
    held: u64,
    // False while sliding away: the target stays until that is done
    open: bool,
    // Bumped when the keyboard starts opening or closing, which restarts the slide
    generation: u64,
    // The page the fields are in, scrolled so the field being edited stays in view
    scroll: Option<ScrollHandle>,
    // Where the top of the keyboard is in the window once it is open
    top: Cell<f32>,
}

// Sent when the keyboard starts to open or close, so the shell can make room for it
pub struct LayoutChanged;

impl EventEmitter<LayoutChanged> for KeyboardState {}

impl KeyboardState {
    fn height(numeric: bool) -> f32 {
        let rows = if numeric { 4.0 } else { 5.0 };
        12.0 + HIDE_STRIP + 6.0 + rows * 52.0 + (rows - 1.0) * 6.0 + 12.0
    }

    // How much room a scrolling page needs below its content for the last field to scroll clear of
    // the keyboard. It lasts until the keyboard has slid away.
    pub fn room(&self) -> f32 {
        self.target
            .as_ref()
            .map_or(0.0, |target| (Self::height(target.numeric) - BOTTOM_BAR).max(0.0))
    }
}

// What a long press on a letter offers
fn accents(letter: char) -> &'static str {
    match letter {
        'a' => "àáâäãåæ",
        'c' => "ç",
        'e' => "èéêë",
        'i' => "ìíîï",
        'n' => "ñ",
        'o' => "òóôöõø",
        'u' => "ùúûü",
        'y' => "ýÿ",
        _ => "",
    }
}

// Global handle to the keyboard entity, like `AppRouter`
pub struct AppKeyboard(pub Entity<KeyboardState>);

impl Global for AppKeyboard {}

pub fn show(
    cx: &mut App,
    field: Entity<TextFieldState>,
    numeric: bool,
    on_change: Rc<dyn Fn(&str, &mut App)>,
) {
    let keyboard = cx.global::<AppKeyboard>().0.clone();
    let bounds = field.read(cx).line_bounds.clone();
    keyboard.update(cx, |keyboard, cx| {
        let opening = !keyboard.open || keyboard.target.is_none();
        keyboard.target = Some(Target {
            field,
            numeric,
            on_change,
        });
        if opening {
            keyboard.open = true;
            keyboard.generation += 1;
            keyboard.shift = Shift::Off;
            keyboard.symbols = false;
        }
        keyboard.popup = None;
        cx.emit(LayoutChanged);
        cx.notify();
    });
    // Bring the field into the part of the page the keyboard leaves free
    reveal(cx, keyboard, bounds);
}

// Slides the keyboard away, then lets go of the field
pub fn hide(cx: &mut App) {
    let keyboard = cx.global::<AppKeyboard>().0.clone();
    keyboard.update(cx, |keyboard, cx| {
        if keyboard.target.is_none() || !keyboard.open {
            return;
        }
        keyboard.open = false;
        keyboard.generation += 1;
        keyboard.popup = None;
        let generation = keyboard.generation;
        cx.emit(LayoutChanged);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLIDE).await;
            this.update(cx, |keyboard, cx| {
                // Opened again in the meantime: leave it be
                if keyboard.generation == generation {
                    keyboard.target = None;
                    cx.emit(LayoutChanged);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    });
}

// The settings page tells the keyboard what to scroll
pub fn track_scroll(cx: &mut App, scroll: &ScrollHandle) {
    let keyboard = cx.global::<AppKeyboard>().0.clone();
    keyboard.update(cx, |keyboard, _| keyboard.scroll = Some(scroll.clone()));
}

// Scrolls the page, smoothly, until the field is clear of the keyboard and the top edge
fn reveal(
    cx: &mut App,
    keyboard: Entity<KeyboardState>,
    field: Rc<Cell<Bounds<Pixels>>>,
) {
    cx.spawn(async move |cx| {
        // A frame or two for the page to make room and the keyboard to know where it is
        cx.background_executor().timer(Duration::from_millis(40)).await;
        let Some((handle, start, end)) = cx.update(|cx| {
            let handle = keyboard.read(cx).scroll.clone()?;
            let viewport = handle.bounds();
            let line = field.get();
            // The label sits above the line, and the line wants some air below
            let field_top = line.origin.y.as_f32() - 24.0;
            let field_bottom = line.origin.y.as_f32() + line.size.height.as_f32() + 16.0;
            let top = viewport.origin.y.as_f32() + 8.0;
            let mut bottom = viewport.origin.y.as_f32() + viewport.size.height.as_f32() - 8.0;
            let keyboard_top = keyboard.read(cx).top.get();
            if keyboard_top > 0.0 {
                bottom = bottom.min(keyboard_top - 8.0);
            }
            let shift = if field_top < top {
                top - field_top
            } else if field_bottom > bottom {
                // Never push the top of the field out of view to show its bottom
                (bottom - field_bottom).max(top - field_top)
            } else {
                return None;
            };
            let start = handle.offset();
            let end = (start.y.as_f32() + shift).clamp(-handle.max_offset().y.as_f32(), 0.0);
            ((end - start.y.as_f32()).abs() > 0.5).then_some((handle, start, end))
        }) else {
            return;
        };
        const STEPS: u32 = 14;
        for step in 1..=STEPS {
            let eased = ease_out_cubic(step as f32 / STEPS as f32);
            let y = start.y.as_f32() + (end - start.y.as_f32()) * eased;
            cx.update(|cx| {
                handle.set_offset(point(start.x, px(y)));
                cx.refresh_windows();
            });
            cx.background_executor().timer(Duration::from_millis(12)).await;
        }
    })
    .detach();
}

#[derive(Clone, Copy)]
enum Tone {
    Letter,
    Function,
    Active,
    Accent,
}

fn tone_colors(tone: Tone, colors: Colors) -> (Hsla, Hsla) {
    match tone {
        Tone::Letter => (colors.surface_container_highest, colors.on_surface),
        Tone::Function => (colors.secondary_container, colors.on_secondary_container),
        Tone::Active => (colors.primary_container, colors.on_primary_container),
        Tone::Accent => (colors.primary, colors.on_primary),
    }
}

fn key(
    id: impl Into<SharedString>,
    body: AnyElement,
    grow: f32,
    tone: Tone,
    colors: Colors,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let (background, foreground) = tone_colors(tone, colors);
    div()
        .id(id.into())
        .flex_1()
        .flex_grow(grow)
        .min_w_0()
        .h(px(52.0))
        .flex()
        .justify_center()
        .items_center()
        .rounded(px(14.0))
        .bg(background)
        .text_color(foreground)
        .text_size(px(20.0))
        .cursor_pointer()
        .active(|style| style.opacity(0.7))
        .on_click(move |_, window, cx| on_press(window, cx))
        .child(body)
        .into_any_element()
}

fn glyph(path: &'static str, color: Hsla) -> AnyElement {
    svg()
        .path(path)
        .size(px(24.0))
        .text_color(color)
        .into_any_element()
}

fn keys_row(keys: Vec<AnyElement>) -> AnyElement {
    div()
        .w_full()
        .flex()
        .flex_row()
        .gap(px(6.0))
        .children(keys)
        .into_any_element()
}

// Half a key of space either side of the middle row of letters
fn spacer() -> AnyElement {
    div().flex_1().flex_grow(0.5).into_any_element()
}

impl Render for KeyboardState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(target) = self.target.clone() else {
            return div().into_any_element();
        };
        self.top
            .set(window.viewport_size().height.as_f32() - Self::height(target.numeric));
        let colors = colors(cx);
        let keyboard = cx.entity();

        // Types text into the field and reports the result like a physical key would
        let type_text: Rc<dyn Fn(&str, &mut App)> = {
            let (target, keyboard) = (target.clone(), keyboard.clone());
            Rc::new(move |text, cx| {
                let changed = target.field.update(cx, |field, cx| {
                    let changed = field.insert(text, target.numeric);
                    if changed {
                        cx.notify();
                    }
                    changed
                });
                if changed {
                    let text = target.field.read(cx).text.clone();
                    (target.on_change)(&text, cx);
                    // One capital at a time, like the phone
                    keyboard.update(cx, |keyboard, cx| {
                        if keyboard.shift == Shift::Once {
                            keyboard.shift = Shift::Off;
                        }
                        keyboard.popup = None;
                        cx.notify();
                    });
                }
            })
        };

        let character = |label: String, grow: f32| {
            let type_text = type_text.clone();
            let typed = label.clone();
            key(
                format!("key-{label}"),
                div().child(label).into_any_element(),
                grow,
                Tone::Letter,
                colors,
                move |_, cx| type_text(&typed, cx),
            )
        };
        // Holding it deletes on, after a short wait
        let backspace_key = |grow: f32| {
            let (background, foreground) = tone_colors(Tone::Function, colors);
            let (target, keyboard) = (target.clone(), keyboard.clone());
            let release = keyboard.clone();
            div()
                .id("key-backspace")
                .flex_1()
                .flex_grow(grow)
                .min_w_0()
                .h(px(52.0))
                .flex()
                .justify_center()
                .items_center()
                .rounded(px(14.0))
                .bg(background)
                .text_color(foreground)
                .cursor_pointer()
                .active(|style| style.opacity(0.7))
                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    backspace_once(&target, cx);
                    let held = keyboard.update(cx, |keyboard, _| {
                        keyboard.held += 1;
                        keyboard.popup = None;
                        keyboard.held
                    });
                    let (target, keyboard) = (target.clone(), keyboard.clone());
                    cx.spawn(async move |cx| {
                        cx.background_executor().timer(REPEAT_DELAY).await;
                        loop {
                            let again = cx.update(|cx| {
                                keyboard.read(cx).held == held && backspace_once(&target, cx)
                            });
                            if !again {
                                break;
                            }
                            cx.background_executor().timer(REPEAT_EVERY).await;
                        }
                    })
                    .detach();
                })
                .on_mouse_up(MouseButton::Left, {
                    let release = release.clone();
                    move |_, _, cx| release.update(cx, |keyboard, _| keyboard.held += 1)
                })
                .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                    release.update(cx, |keyboard, _| keyboard.held += 1)
                })
                .child(glyph(
                    "icons/mdi/keyboard-backspace.svg",
                    colors.on_secondary_container,
                ))
                .into_any_element()
        };
        let done_key = |grow: f32| {
            key(
                "key-done",
                glyph("icons/mdi/keyboard-done.svg", colors.on_primary),
                grow,
                Tone::Accent,
                colors,
                |window, cx| {
                    window.blur(cx);
                    hide(cx);
                },
            )
        };

        let rows: Vec<AnyElement> = if target.numeric {
            let digit = |digit: &str| character(digit.to_string(), 1.0);
            vec![
                keys_row(["1", "2", "3"].map(digit).into()),
                keys_row(["4", "5", "6"].map(digit).into()),
                keys_row(["7", "8", "9"].map(digit).into()),
                keys_row(vec![done_key(1.0), digit("0"), backspace_key(1.0)]),
            ]
        } else if self.symbols {
            let to_letters = {
                let keyboard = keyboard.clone();
                key(
                    "key-letters",
                    div().text_size(px(16.0)).child("ABC").into_any_element(),
                    1.5,
                    Tone::Function,
                    colors,
                    move |_, cx| {
                        keyboard.update(cx, |keyboard, cx| {
                            keyboard.symbols = false;
                            cx.notify();
                        })
                    },
                )
            };
            let row = |symbols: &str| -> Vec<AnyElement> {
                symbols.chars().map(|c| character(c.to_string(), 1.0)).collect()
            };
            let mut third = row("*\"':;!?");
            third.push(backspace_key(1.5));
            vec![
                keys_row(row("1234567890")),
                keys_row(row("@#$%&-_()/")),
                keys_row(third),
                keys_row(vec![
                    to_letters,
                    character(",".to_string(), 1.0),
                    space_key(&type_text, colors),
                    character(".".to_string(), 1.0),
                    done_key(1.5),
                ]),
            ]
        } else {
            let shift = self.shift;
            let capitals = shift != Shift::Off;
            let letters = |letters: &str| -> Vec<AnyElement> {
                letters
                    .chars()
                    .map(|c| letter_key(c, capitals, &type_text, &keyboard, colors))
                    .collect()
            };
            let shift_key = {
                let keyboard = keyboard.clone();
                key(
                    "key-shift",
                    glyph(
                        "icons/mdi/keyboard-shift.svg",
                        match shift {
                            Shift::Off => colors.on_secondary_container,
                            Shift::Once => colors.on_primary_container,
                            Shift::Locked => colors.on_primary,
                        },
                    ),
                    1.5,
                    match shift {
                        Shift::Off => Tone::Function,
                        Shift::Once => Tone::Active,
                        Shift::Locked => Tone::Accent,
                    },
                    colors,
                    move |_, cx| {
                        keyboard.update(cx, |keyboard, cx| {
                            let double = keyboard
                                .last_shift_tap
                                .is_some_and(|tap| tap.elapsed() < DOUBLE_TAP);
                            keyboard.shift = match keyboard.shift {
                                Shift::Locked => Shift::Off,
                                _ if double => Shift::Locked,
                                Shift::Once => Shift::Off,
                                Shift::Off => Shift::Once,
                            };
                            keyboard.last_shift_tap = Some(Instant::now());
                            keyboard.popup = None;
                            cx.notify();
                        })
                    },
                )
            };
            let to_symbols = {
                let keyboard = keyboard.clone();
                key(
                    "key-symbols",
                    div().text_size(px(16.0)).child("?123").into_any_element(),
                    1.5,
                    Tone::Function,
                    colors,
                    move |_, cx| {
                        keyboard.update(cx, |keyboard, cx| {
                            keyboard.symbols = true;
                            keyboard.popup = None;
                            cx.notify();
                        })
                    },
                )
            };

            let mut middle = vec![spacer()];
            middle.extend(letters("asdfghjkl"));
            middle.push(spacer());
            let mut bottom_letters = vec![shift_key];
            bottom_letters.extend(letters("zxcvbnm"));
            bottom_letters.push(backspace_key(1.5));

            let numbers: Vec<AnyElement> = "1234567890"
                .chars()
                .map(|c| character(c.to_string(), 1.0))
                .collect();

            vec![
                keys_row(numbers),
                keys_row(letters("qwertyuiop")),
                keys_row(middle),
                keys_row(bottom_letters),
                keys_row(vec![
                    to_symbols,
                    character(",".to_string(), 1.0),
                    space_key(&type_text, colors),
                    character(".".to_string(), 1.0),
                    done_key(1.5),
                ]),
            ]
        };

        // The variants of the held letter, above the keys
        let popup = self.popup.clone().map(|variants| {
            let keys = variants
                .into_iter()
                .map(|variant| {
                    let type_text = type_text.clone();
                    let typed = variant.clone();
                    div()
                        .w(px(52.0))
                        .flex()
                        .child(key(
                            format!("key-variant-{variant}"),
                            div().child(variant).into_any_element(),
                            1.0,
                            Tone::Active,
                            colors,
                            move |_, cx| type_text(&typed, cx),
                        ))
                        .into_any_element()
                })
                .collect::<Vec<_>>();
            div()
                .w_full()
                .flex()
                .flex_row()
                .justify_center()
                .gap(px(6.0))
                .children(keys)
                .into_any_element()
        });

        // Tapping it slides the keyboard away
        let hide_strip = div()
            .id("key-hide")
            .w_full()
            .h(px(HIDE_STRIP))
            .flex()
            .justify_center()
            .items_center()
            .rounded(px(14.0))
            .cursor_pointer()
            .active(|style| style.opacity(0.7))
            .on_click(|_, window, cx| {
                window.blur(cx);
                hide(cx);
            })
            .child(glyph("icons/mdi/keyboard-hide.svg", colors.on_surface_variant));

        let (open, height) = (self.open, Self::height(target.numeric));
        div()
            // Over the bottom bar, sliding up from below the window
            .absolute()
            .left(px(0.0))
            .w_full()
            .flex()
            .justify_center()
            .px(px(12.0))
            .pt(px(12.0))
            .pb(px(12.0))
            .rounded_tl(px(28.0))
            .rounded_tr(px(28.0))
            .bg(colors.surface_container_high)
            // Taps on the keyboard never reach what is under it
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(
                div()
                    .w_full()
                    .max_w(px(if target.numeric { 360.0 } else { 760.0 }))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(hide_strip)
                    .children(popup)
                    .children(rows),
            )
            .with_animation(
                ("keyboard-slide", self.generation),
                Animation::new(SLIDE).with_easing(ease_out_cubic),
                move |element, delta| {
                    let shown = if open { delta } else { 1.0 - delta };
                    element.bottom(px(-(1.0 - shown) * height))
                },
            )
            .into_any_element()
    }
}

fn space_key(type_text: &Rc<dyn Fn(&str, &mut App)>, colors: Colors) -> AnyElement {
    let type_text = type_text.clone();
    key(
        "key-space",
        div().into_any_element(),
        5.0,
        Tone::Letter,
        colors,
        move |_, cx| type_text(" ", cx),
    )
}

// Deletes the char before the caret and reports it. False when there was nothing left to delete.
fn backspace_once(target: &Target, cx: &mut App) -> bool {
    let changed = target.field.update(cx, |field, cx| {
        let changed = field.backspace();
        if changed {
            cx.notify();
        }
        changed
    });
    if changed {
        let text = target.field.read(cx).text.clone();
        (target.on_change)(&text, cx);
    }
    changed
}

// A letter. Those with accents wait to see whether they are held: a long press offers the variants,
// a short one types the letter when the finger lifts.
fn letter_key(
    letter: char,
    capital: bool,
    type_text: &Rc<dyn Fn(&str, &mut App)>,
    keyboard: &Entity<KeyboardState>,
    colors: Colors,
) -> AnyElement {
    let shown = if capital {
        letter.to_ascii_uppercase()
    } else {
        letter
    };
    let variants = accents(letter);
    let (background, foreground) = tone_colors(Tone::Letter, colors);

    let key = div()
        .id(SharedString::from(format!("key-{shown}")))
        .flex_1()
        .min_w_0()
        .h(px(52.0))
        .flex()
        .justify_center()
        .items_center()
        .rounded(px(14.0))
        .bg(background)
        .text_color(foreground)
        .text_size(px(20.0))
        .cursor_pointer()
        .active(|style| style.opacity(0.7))
        .child(shown.to_string());

    if variants.is_empty() {
        let type_text = type_text.clone();
        return key
            .on_click(move |_, _, cx| type_text(&shown.to_string(), cx))
            .into_any_element();
    }

    let options: Vec<String> = variants
        .chars()
        .map(|c| {
            if capital {
                c.to_uppercase().collect()
            } else {
                c.to_string()
            }
        })
        .collect();
    let (type_text, down, up) = (type_text.clone(), keyboard.clone(), keyboard.clone());
    let cancel = keyboard.clone();

    key.on_mouse_down(MouseButton::Left, move |_, _, cx| {
        let press = down.update(cx, |keyboard, _| {
            keyboard.press += 1;
            keyboard.long_pressed = false;
            keyboard.popup = None;
            keyboard.press
        });
        let (keyboard, options) = (down.clone(), options.clone());
        cx.spawn(async move |cx| {
            cx.background_executor().timer(LONG_PRESS).await;
            cx.update(|cx| {
                keyboard.update(cx, |keyboard, cx| {
                    if keyboard.press == press {
                        keyboard.long_pressed = true;
                        keyboard.popup = Some(options);
                        cx.notify();
                    }
                })
            });
        })
        .detach();
    })
    .on_mouse_up(MouseButton::Left, move |_, _, cx| {
        let long = up.update(cx, |keyboard, _| {
            keyboard.press += 1;
            keyboard.long_pressed
        });
        if !long {
            type_text(&shown.to_string(), cx);
        }
    })
    .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
        cancel.update(cx, |keyboard, _| keyboard.press += 1)
    })
    .into_any_element()
}
