//! The name of the app on the start screen, whose letters take other looks for a while.

use std::time::Duration;

use gpui::{Animation, AnimationExt as _, Context, Div, FontWeight, Hsla, IntoElement, Render, Role, Rgba, Task, Window, div, ease_in_out, prelude::*, px, rgb};

use crate::look;

const NAME: &str = "Lettera";
const SIZE: f32 = 48.;
/// The letters go from a look to the next one in this time.
const CHANGE: Duration = Duration::from_millis(500);
/// How long a look stays. What moves by itself has to stop: after two of them there is the plain name (WCAG 2.2.2).
const STAY: Duration = Duration::from_millis(2500);

/// The colors of the text, and of what is behind it, on a light page and on a dark one.
const INKS: [[u32; 15]; 2] = [
    [
        0xE84855, 0xF18F01, 0xC73E9B, 0x6C5CE7, 0x00B4D8, 0x2EC4B6, 0xFF6B6B, 0x845EC2, 0x4D8076, 0xD4574E, 0x3D5A80, 0xB83B5E, 0x118AB2, 0x7B2D8E,
        0xE07A5F,
    ],
    [
        0xFF8FA3, 0xFFB3D9, 0xC4A0FF, 0x7EC8E3, 0x7EE8B8, 0xFFD580, 0xFFA07A, 0xB89AFF, 0x87CEAB, 0xFFB199, 0xA899E6, 0xFF9E7A, 0x64B5F6, 0xCE93D8,
        0xFFCC80,
    ],
];
const LIGHTS: [[u32; 10]; 2] = [
    [0xFFE0E5, 0xFFE8D0, 0xFFFFF0, 0xD4FFE0, 0xD0EEFF, 0xF0D8F5, 0xFFE8D8, 0xDDE0F5, 0xCCF0E2, 0xFFF0D0],
    [0x5C2030, 0x5C3A1E, 0x3A3A10, 0x1E4D30, 0x1E3A50, 0x3D2850, 0x4D2820, 0x2A2D50, 0x244D3A, 0x504020],
];

#[derive(Debug, Clone, Copy, PartialEq)]
struct Letter {
    /// The one of the text around, if there is none.
    ink: Option<u32>,
    light: Option<u32>,
    size: f32,
    /// How far below its line.
    down: f32,
    opacity: f32,
    /// What is after it.
    space: f32,
    bold: bool,
    italic: bool,
    /// A line under it, or through it.
    line: Option<(Line, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Line {
    Under,
    Through,
}

const PLAIN: Letter = Letter { ink: None, light: None, size: 1., down: 0., opacity: 1., space: 0., bold: false, italic: false, line: None };

type Look = [Letter; NAME.len()];

fn one_of<T: Copy>(all: &[T]) -> T {
    all[fastrand::usize(..all.len())]
}

/// Another look: of the whole name, or of some of its letters.
fn any_look(dark: bool) -> Look {
    let ink = || Some(one_of(&INKS[usize::from(dark)]));
    let light = || Some(one_of(&LIGHTS[usize::from(dark)]));
    let mut look = [PLAIN; NAME.len()];
    if fastrand::f32() < 0.35 {
        let what = fastrand::usize(..8);
        let (size, light) = (fastrand::u32(3..=8), light());
        for letter in &mut look {
            match what {
                0 => letter.light = light,
                1 => letter.line = ink().map(|ink| (Line::Under, ink)),
                2 => letter.line = ink().map(|ink| (Line::Through, ink)),
                3 => letter.bold = true,
                4 => letter.italic = true,
                5 => letter.ink = ink(),
                6 => letter.space = size as f32,
                _ => {}
            }
        }
        return look;
    }
    for letter in fastrand::choose_multiple(&mut look, fastrand::usize(1..=NAME.len())) {
        let maybe = || if fastrand::bool() { ink() } else { None };
        match fastrand::usize(..10) {
            0 => letter.ink = ink(),
            1 => letter.bold = true,
            2 => letter.italic = true,
            3 => (letter.down, letter.size, letter.ink) = (-12., 0.75, maybe()),
            4 => (letter.down, letter.size, letter.ink) = (12., 0.75, maybe()),
            5 => letter.light = light(),
            6 => letter.size = fastrand::u32(110..=140) as f32 / 100.,
            7 => letter.size = fastrand::u32(60..=85) as f32 / 100.,
            8 => letter.opacity = 0.3 + fastrand::f32() * 0.4,
            _ => letter.line = ink().map(|ink| (Line::Under, ink)),
        }
    }
    look
}

fn between(from: f32, to: f32, share: f32) -> f32 {
    from + (to - from) * share
}

/// A color on its way to another one.
fn mixed(from: Hsla, to: Hsla, share: f32) -> Hsla {
    let (from, to) = (Rgba::from(from), Rgba::from(to));
    // What cannot be seen has no color of its own.
    let (from, to) = match (from.a, to.a) {
        (0., _) => (Rgba { a: 0., ..to }, to),
        (_, 0.) => (from, Rgba { a: 0., ..from }),
        _ => (from, to),
    };
    let mix = |from: f32, to: f32| between(from, to, share);
    Rgba { r: mix(from.r, to.r), g: mix(from.g, to.g), b: mix(from.b, to.b), a: mix(from.a, to.a) }.into()
}

fn drawn(shown: Div, from: Letter, to: Letter, text: Hsla, share: f32) -> Div {
    let ink = |letter: Letter| letter.ink.map_or(text, |ink| rgb(ink).into());
    let light = |letter: Letter| letter.light.map_or(gpui::transparent_black(), |light| rgb(light).into());
    let pad = |letter: Letter| if letter.light.is_some() { 2. } else { 0. };
    let now = |of: fn(Letter) -> f32| between(of(from), of(to), share);
    let size = SIZE * now(|letter| letter.size);
    let shown = shown
        .relative()
        .top(px(now(|letter| letter.down)))
        .text_size(px(size))
        .line_height(px(size * 1.2))
        .opacity(now(|letter| letter.opacity))
        .px(px(between(pad(from), pad(to), share)))
        .mr(px(now(|letter| letter.space)))
        .rounded_sm()
        .bg(mixed(light(from), light(to), share))
        .text_color(mixed(ink(from), ink(to), share))
        .font_weight(if to.bold { FontWeight::BOLD } else { FontWeight::NORMAL });
    let shown = if to.italic { shown.italic() } else { shown };
    match to.line {
        Some((line, ink)) => match line {
            Line::Under => shown.underline(),
            Line::Through => shown.line_through(),
        }
        .text_decoration_2()
        .text_decoration_color(rgb(ink)),
        None => shown,
    }
}

pub struct Title {
    before: Look,
    now: Look,
    /// How many looks there were.
    turn: usize,
    _changes: Task<()>,
}

impl Title {
    pub fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        if cx.reduce_motion() {
            return Self { before: [PLAIN; NAME.len()], now: [PLAIN; NAME.len()], turn: 0, _changes: Task::ready(()) };
        }
        let look = any_look(look::is_dark(window, cx));
        let changes = cx.spawn_in(window, async move |this, cx| {
            for is_last in [false, true] {
                cx.background_executor().timer(STAY).await;
                let changed = this.update_in(cx, |this, window, cx| {
                    let next = if is_last { [PLAIN; NAME.len()] } else { any_look(look::is_dark(window, cx)) };
                    this.before = std::mem::replace(&mut this.now, next);
                    this.turn += 1;
                    cx.notify();
                });
                if changed.is_err() {
                    return;
                }
            }
        });
        Self { before: look, now: look, turn: 0, _changes: changes }
    }

    /// If it is the plain name, that does not change any more.
    #[cfg(test)]
    pub fn is_still(&self) -> bool {
        self.now == [PLAIN; NAME.len()] && self._changes.is_ready()
    }
}

impl Render for Title {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let text = look::color(look::palette(window, cx).foreground);
        let letters = NAME.chars().enumerate().map(|(ix, letter)| {
            let (from, to) = (self.before[ix], self.now[ix]);
            let shown = div().flex_none().child(letter.to_string());
            if from == to {
                return drawn(shown, from, to, text, 1.).into_any_element();
            }
            let id = gpui::ElementId::NamedInteger("letter".into(), (self.turn * NAME.len() + ix) as u64);
            shown
                .with_animation(id, Animation::new(CHANGE).with_easing(ease_in_out), move |shown, share| drawn(shown, from, to, text, share))
                .into_any_element()
        });
        div()
            .id("name")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(NAME)
            .h(px(58.))
            .mb_1()
            .flex()
            .justify_center()
            .items_baseline()
            .font_family("Literata")
            .children(letters)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_letters_change_and_all_of_them_can_be_read() {
        for _ in 0..500 {
            let look = any_look(fastrand::bool());
            for letter in look {
                assert!((0.6..=1.4).contains(&letter.size) && letter.opacity >= 0.3 && letter.down.abs() <= 12. && letter.space <= 8., "{letter:?}");
            }
        }
    }

    #[test]
    fn a_color_comes_and_goes_without_a_shade_of_black() {
        let (none, red): (Hsla, Hsla) = (gpui::transparent_black(), rgb(0xff0000).into());
        for (from, to) in [(none, red), (red, none)] {
            let half = Rgba::from(mixed(from, to, 0.5));
            assert!((half.r - 1.).abs() < 0.01 && (half.a - 0.5).abs() < 0.01, "{half:?}");
        }
    }
}
