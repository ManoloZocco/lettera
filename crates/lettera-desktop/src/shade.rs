//! The shadows of the app of today.

use gpui::{BoxShadow, Styled, black, px};

/// How far from the page something is.
#[derive(Clone, Copy)]
pub(crate) enum Shade {
    Small,
    Medium,
    Large,
    Larger,
    Largest,
    /// That of the bar by the selected text.
    Deep,
}

pub(crate) trait Shaded: Styled {
    /// As `shadow-*` of Tailwind. Those of GPUI have the same numbers, but its blur goes twice as far as the one of CSS.
    fn shade(self, shade: Shade) -> Self {
        let one = |down: f32, blur: f32, spread: f32, ink: f32| {
            BoxShadow::new(px(0.), px(down), black().opacity(ink)).blur_radius(px(blur / 2.)).spread_radius(px(spread))
        };
        self.shadow(match shade {
            Shade::Small => vec![one(1., 3., 0., 0.1), one(1., 2., -1., 0.1)],
            Shade::Medium => vec![one(4., 6., -1., 0.1), one(2., 4., -2., 0.1)],
            Shade::Large => vec![one(10., 15., -3., 0.1), one(4., 6., -4., 0.1)],
            Shade::Larger => vec![one(20., 25., -5., 0.1), one(8., 10., -6., 0.1)],
            Shade::Largest => vec![one(25., 50., -12., 0.25)],
            Shade::Deep => vec![one(1., 3., 0., 0.01), one(3., 7., 0., 0.02), one(7., 15., 0., 0.02), one(14., 28., 0., 0.04), one(23., 52., 0., 0.05)],
        })
    }
}

impl<T: Styled> Shaded for T {}
