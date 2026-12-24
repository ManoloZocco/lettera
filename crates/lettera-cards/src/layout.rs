//! The measures of a card, in the pixels of a card [`WIDTH`] wide: whoever draws it multiplies them.

use crate::settings::{Corner, Direction, Fill, Margins, NumberFormat, Ratio, Settings, Spacing};
use crate::Overrides;

pub const WIDTH: f64 = 320.;
/// The strips above and below the text: their height, their letters, and how far they are from it.
pub const STRIP_HEIGHT: f64 = 16.;
pub const STRIP_FONT: f64 = 12.;
pub const STRIP_GAP: f64 = 10.;

impl Ratio {
    /// The pixels of a picture of the card.
    pub fn pixels(self) -> (u32, u32) {
        match self {
            Self::Square => (1080, 1080),
            Self::Portrait => (1080, 1440),
            Self::Post => (1080, 1350),
            Self::Story => (1080, 1920),
            Self::Wide => (1920, 1080),
        }
    }

    pub fn height(self) -> f64 {
        let (width, height) = self.pixels();
        WIDTH * f64::from(height) / f64::from(width)
    }

    /// For a story, what the buttons of Instagram do not cover.
    pub fn margins(self) -> Margins {
        let [top, bottom, left, right] = match self {
            Self::Square => [42., 42., 24., 24.],
            Self::Portrait => [56., 56., 24., 24.],
            Self::Post => [52., 52., 24., 24.],
            Self::Story => [74., 74., 24., 24.],
            Self::Wide => [28., 28., 72., 72.],
        };
        Margins { top, bottom, left, right }
    }

    pub fn margins_of(self, level: Spacing) -> Margins {
        let factor = match level {
            Spacing::Compact => 0.6,
            Spacing::Normal => 1.,
            Spacing::Wide => 1.5,
        };
        let base = self.margins();
        let scaled = |margin: f64| round(margin * factor);
        Margins { top: scaled(base.top), bottom: scaled(base.bottom), left: scaled(base.left), right: scaled(base.right) }
    }
}

/// `Math.round`.
fn round(value: f64) -> f64 {
    (value + 0.5).floor()
}

impl Spacing {
    pub fn line_height(self) -> f64 {
        match self {
            Self::Compact => 1.2,
            Self::Normal => 1.5,
            Self::Wide => 1.8,
        }
    }

    pub fn paragraph_gap(self) -> f64 {
        match self {
            Self::Compact => 8.,
            Self::Normal => 16.,
            Self::Wide => 28.,
        }
    }
}

/// What a card has above and below its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Zones {
    pub header: Option<Zone>,
    pub footer: Option<Zone>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Zone {
    pub text: Option<String>,
    /// The number of the page, and if it is on the left.
    pub number: Option<bool>,
}

impl Settings {
    pub fn zones(&self, card: &Overrides) -> Zones {
        let title = card.title.as_deref().filter(|title| !title.is_empty()).unwrap_or(&self.header.text);
        let text = |shows: bool, text: &str| (shows && !text.trim().is_empty()).then(|| text.trim().to_owned());
        let corner = self.page_number.position;
        let number = |here: bool| (self.page_number.enabled && here).then_some(matches!(corner, Corner::TopLeft | Corner::BottomLeft));
        let is_top = matches!(corner, Corner::TopLeft | Corner::TopRight);
        let zone = |text: Option<String>, number: Option<bool>| (text.is_some() || number.is_some()).then_some(Zone { text, number });
        Zones {
            header: zone(text(self.header.enabled && !card.hide_header, title), number(is_top)),
            footer: zone(text(self.footer.enabled && !card.hide_footer, &self.footer.text), number(!is_top)),
        }
    }

    /// What the number of a card says; `ix` starts from zero.
    pub fn number(&self, ix: usize, count: usize) -> String {
        match self.page_number.format {
            NumberFormat::Current => format!("{}", ix + 1),
            NumberFormat::Total => format!("{}/{count}", ix + 1),
        }
    }

    /// Width and height that the text can have.
    pub fn room(&self, card: &Overrides) -> (f64, f64) {
        let zones = self.zones(card);
        let strips = f64::from(u8::from(zones.header.is_some()) + u8::from(zones.footer.is_some()));
        let height = self.ratio.height() - self.margins.top - self.margins.bottom - strips * (STRIP_HEIGHT + STRIP_GAP);
        ((WIDTH - self.margins.left - self.margins.right).max(1.), height.max(1.))
    }

    /// Another shape. Margins that were those of a level stay of that level; the others are scaled.
    pub fn set_ratio(&mut self, to: Ratio) {
        let from = std::mem::replace(&mut self.ratio, to);
        if from == to {
            return;
        }
        self.margins = match margins_level(&self.margins, from) {
            Some(level) => to.margins_of(level),
            None => scale_margins(&self.margins, from, to),
        };
    }

    /// The level that the margins have, if it is one of the three.
    pub fn margins_level(&self) -> Option<Spacing> {
        margins_level(&self.margins, self.ratio)
    }

    /// The most that a margin can have: there is always some room for the text.
    pub fn margin_limit(&self, is_side: bool) -> f64 {
        round(0.4 * if is_side { WIDTH } else { self.ratio.height() })
    }

    /// The colour that decides if the text is dark or light.
    fn main_color(&self) -> &str {
        match &self.background.gradient {
            Some(gradient) if self.background.fill == Fill::Gradient => &gradient.from,
            _ => &self.background.color,
        }
    }

    pub fn is_dark(&self) -> bool {
        luminance(rgb(self.main_color()).unwrap_or([255; 3])) < 0.5
    }

    pub fn text_color(&self) -> [u8; 3] {
        if self.is_dark() { [255; 3] } else { [0x1a; 3] }
    }
}

fn margins_level(margins: &Margins, ratio: Ratio) -> Option<Spacing> {
    Spacing::ALL.iter().copied().find(|&level| ratio.margins_of(level) == *margins)
}

fn scale_margins(margins: &Margins, from: Ratio, to: Ratio) -> Margins {
    let (old, new) = (from.pixels(), to.pixels());
    let across = f64::from(new.0) / f64::from(old.0);
    let down = f64::from(new.1) / f64::from(old.1);
    // A card that lies down has another balance: going there, or back, its own margins count for a part.
    let (much_down, much_across) = match (from, to) {
        (_, Ratio::Wide) => (0.65, 0.65),
        (Ratio::Wide, _) => (0.45, 0.55),
        _ => (0., 0.),
    };
    let own = to.margins();
    let scaled = |margin: f64, scale: f64, own: f64, much: f64| {
        let margin = round(margin * scale).clamp(0., 500.);
        round(margin + (own - margin) * much).clamp(0., 500.)
    };
    Margins {
        top: scaled(margins.top, down, own.top, much_down),
        bottom: scaled(margins.bottom, down, own.bottom, much_down),
        left: scaled(margins.left, across, own.left, much_across),
        right: scaled(margins.right, across, own.right, much_across),
    }
}

impl Direction {
    /// The angle of the gradient in degrees, from the bottom to the top and then clockwise, as in CSS.
    pub fn angle(self) -> f32 {
        match self {
            Self::Up => 0.,
            Self::UpRight => 45.,
            Self::Right => 90.,
            Self::DownRight => 135.,
            Self::Down => 180.,
            Self::DownLeft => 225.,
            Self::Left => 270.,
            Self::UpLeft => 315.,
        }
    }
}

/// `#rrggbb`, or `#rgb`.
pub fn rgb(color: &str) -> Option<[u8; 3]> {
    let digits: Vec<u8> = color.trim().strip_prefix('#')?.chars().map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok())).collect::<Option<_>>()?;
    match digits[..] {
        [r, g, b] => Some([r * 17, g * 17, b * 17]),
        [a, b, c, d, e, f] => Some([a * 16 + b, c * 16 + d, e * 16 + f]),
        _ => None,
    }
}

fn luminance([r, g, b]: [u8; 3]) -> f64 {
    let linear = |c: u8| {
        let c = f64::from(c) / 255.;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// The size of the letters of a card.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fit {
    pub size: f64,
    /// The text does not fit, not even with the smallest letters.
    pub overflows: bool,
}

/// The largest letters, up to those of the deck, with which a text fits: `height` is how high it is with some letters.
pub fn fit(settings: &Settings, room: f64, mut height: impl FnMut(f64) -> f64) -> Fit {
    let full = settings.font_size;
    let mut fits = |size: f64| height(size) <= room;
    if fits(full) {
        return Fit { size: full, overflows: false };
    }
    let min = settings.font_size_min.min(full).max(1.);
    if !fits(min) {
        return Fit { size: min, overflows: true };
    }
    let (mut low, mut high) = (min, full);
    while high - low > 0.25 {
        let middle = (low + high) / 2.;
        if fits(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    Fit { size: low.floor().max(min), overflows: false }
}
