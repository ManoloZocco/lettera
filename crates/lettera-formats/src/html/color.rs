//! The colors of CSS, read from the text of a value and written as WebKit writes a specified color.
//!
//! The colors that need more than reading (`color-mix()`, `light-dark()`, `contrast-color()`, a color
//! made `from` another, `calc()` inside a color) are kept as they are written, in lowercase. WebKit
//! writes some of them in another form (a `#fff` inside as `rgb(255, 255, 255)`, both percentages of
//! a mix, `hsl()` with `none` as it is and not as `rgb()`), but the color is the same.

use super::css::{degrees, is_css_space, is_global_keyword, number_prefix};
use super::generated::COLORS;

/// The color of a value in lowercase, without the white space around it.
pub(super) fn parse_color(v: &str) -> Option<String> {
    if let Some(digits) = v.strip_prefix('#') {
        return hex(digits);
    }
    let Some((function, arguments)) = v.split_once('(') else {
        let known = matches!(v, "transparent" | "currentcolor")
            || is_global_keyword(v)
            || COLORS.binary_search(&v).is_ok();
        return known.then(|| v.to_owned());
    };
    let arguments = arguments.strip_suffix(')')?.trim_matches(is_css_space);
    let as_written = || Some(v.split(is_css_space).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(" "));
    match function {
        "color-mix" | "light-dark" if arguments.contains(',') => return as_written(),
        "contrast-color" if !arguments.is_empty() => return as_written(),
        "rgb" | "rgba" | "hsl" | "hsla" | "hwb" | "lab" | "lch" | "oklab" | "oklch" | "color" => {}
        _ => return None,
    }
    if arguments.starts_with("from ") || arguments.contains('(') {
        return as_written();
    }
    if function == "color" {
        let (space, channels) = arguments.split_once(is_css_space)?;
        return color_space(space, channels);
    }
    let old_syntax = arguments.contains(',');
    let (channels, alpha) = if old_syntax {
        if !matches!(function, "rgb" | "rgba" | "hsl" | "hsla") {
            return None;
        }
        let parts: Vec<Channel> = arguments.split(',').map(channel).collect::<Option<_>>()?;
        match parts[..] {
            [a, b, c] => ([a, b, c], Channel::Number(1.0)),
            [a, b, c, alpha] => ([a, b, c], alpha),
            _ => return None,
        }
    } else {
        channels_and_alpha(arguments)?
    };
    let [a, b, c] = channels;
    match function {
        "rgb" | "rgba" => {
            // The old syntax takes three numbers or three percentages.
            let percentages = channels.iter().filter(|c| matches!(c, Channel::Percentage(_))).count();
            if old_syntax && percentages % 3 != 0 {
                return None;
            }
            Some(write_rgb([a.of(255.0)?, b.of(255.0)?, c.of(255.0)?], alpha.of(1.0)?))
        }
        "hsl" | "hsla" => {
            if old_syntax && !matches!((b, c), (Channel::Percentage(_), Channel::Percentage(_))) {
                return None;
            }
            let (saturation, lightness) = (b.of(100.0)?.clamp(0.0, 100.0), c.of(100.0)?.clamp(0.0, 100.0));
            Some(write_rgb(hsl_to_rgb(a.hue()?, saturation / 100.0, lightness / 100.0).map(|x| x * 255.0), alpha.of(1.0)?))
        }
        "hwb" => {
            let (white, black) = (b.of(100.0)?.clamp(0.0, 100.0) / 100.0, c.of(100.0)?.clamp(0.0, 100.0) / 100.0);
            let rgb = if white + black >= 1.0 {
                [white / (white + black); 3]
            } else {
                hsl_to_rgb(a.hue()?, 1.0, 0.5).map(|x| x * (1.0 - white - black) + white)
            };
            Some(write_rgb(rgb.map(|x| x * 255.0), alpha.of(1.0)?))
        }
        // What 100% stands for in each channel; the third of `lch` and `oklch` is a hue.
        "lab" => write_channels("lab", [a.at_most(100.0)?, b.text(125.0)?, c.text(125.0)?], alpha),
        "oklab" => write_channels("oklab", [a.at_most(1.0)?, b.text(0.4)?, c.text(0.4)?], alpha),
        "lch" => write_channels("lch", [a.at_most(100.0)?, b.at_least_zero(150.0)?, c.hue_text()?], alpha),
        _ => write_channels("oklch", [a.at_most(1.0)?, b.at_least_zero(0.4)?, c.hue_text()?], alpha),
    }
}

/// One argument of a color function.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Channel {
    None,
    Number(f64),
    Percentage(f64),
    Degrees(f64),
}

impl Channel {
    /// The value, with `whole` for 100% and zero for `none`.
    fn of(self, whole: f64) -> Option<f64> {
        match self {
            Channel::None => Some(0.0),
            Channel::Number(n) => Some(n),
            Channel::Percentage(p) => Some(p * whole / 100.0),
            Channel::Degrees(_) => None,
        }
    }

    /// The hue in degrees, from 0 to 360.
    fn hue(self) -> Option<f64> {
        match self {
            Channel::None => Some(0.0),
            Channel::Number(n) | Channel::Degrees(n) => Some(n.rem_euclid(360.0)),
            Channel::Percentage(_) => None,
        }
    }

    fn text(self, whole: f64) -> Option<String> {
        if self == Channel::None { Some("none".to_owned()) } else { self.of(whole).map(number) }
    }

    fn clamped(self, whole: f64, most: f64) -> Option<String> {
        if self == Channel::None { self.text(whole) } else { self.of(whole).map(|x| number(x.clamp(0.0, most))) }
    }

    fn at_most(self, whole: f64) -> Option<String> {
        self.clamped(whole, whole)
    }

    fn at_least_zero(self, whole: f64) -> Option<String> {
        self.clamped(whole, f64::INFINITY)
    }

    fn hue_text(self) -> Option<String> {
        if self == Channel::None { self.text(0.0) } else { self.hue().map(number) }
    }
}

fn channel(text: &str) -> Option<Channel> {
    let text = text.trim_matches(is_css_space);
    if text == "none" {
        return Some(Channel::None);
    }
    match number_prefix(text)? {
        (n, "") => Some(Channel::Number(n)),
        (n, "%") => Some(Channel::Percentage(n)),
        _ => degrees(text).map(Channel::Degrees),
    }
}

/// Three channels separated by white space and, after a slash, the alpha.
fn channels_and_alpha(text: &str) -> Option<([Channel; 3], Channel)> {
    let (channels, alpha) = match text.split_once('/') {
        Some((channels, alpha)) => (channels, channel(alpha)?),
        None => (text, Channel::Number(1.0)),
    };
    let parts: Vec<Channel> = channels.split(is_css_space).filter(|p| !p.is_empty()).map(channel).collect::<Option<_>>()?;
    Some((parts.try_into().ok()?, alpha))
}

/// `color(space c1 c2 c3 / alpha)`.
fn color_space(space: &str, arguments: &str) -> Option<String> {
    let space = match space {
        "xyz" => "xyz-d65",
        "srgb" | "srgb-linear" | "display-p3" | "display-p3-linear" | "a98-rgb" | "prophoto-rgb" | "rec2020" | "xyz-d50"
        | "xyz-d65" => space,
        _ => return None,
    };
    let ([a, b, c], alpha) = channels_and_alpha(arguments)?;
    write_channels("color", [format!("{space} {}", a.text(1.0)?), b.text(1.0)?, c.text(1.0)?], alpha)
}

fn write_channels(function: &str, channels: [String; 3], alpha: Channel) -> Option<String> {
    let channels = channels.join(" ");
    Some(match alpha.at_most(1.0)?.as_str() {
        "1" => format!("{function}({channels})"),
        alpha => format!("{function}({channels} / {alpha})"),
    })
}

/// A number as WebKit writes it here: in single precision, with at most six decimals.
fn number(x: f64) -> String {
    let text = format!("{:.6}", f64::from(x as f32));
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

/// Red, green and blue from 0 to 255 and the alpha from 0 to 1, each rounded to a byte.
fn write_rgb(rgb: [f64; 3], alpha: f64) -> String {
    let byte = |x: f64| (x + 0.5).floor().clamp(0.0, 255.0) as u8;
    let [r, g, b] = rgb.map(byte);
    let alpha = byte(alpha * 255.0);
    if alpha == 255 {
        return format!("rgb({r}, {g}, {b})");
    }
    // The alpha with two decimals if they give the same byte, else with three.
    let exact = f64::from(alpha) / 255.0;
    let hundredths = (exact * 100.0).round() / 100.0;
    let alpha = if byte(hundredths * 255.0) == alpha { hundredths } else { (exact * 1000.0).round() / 1000.0 };
    format!("rgba({r}, {g}, {b}, {alpha})")
}

fn hex(digits: &str) -> Option<String> {
    let nibbles: Vec<f64> = digits.chars().map(|c| c.to_digit(16).map(f64::from)).collect::<Option<_>>()?;
    let bytes: Vec<f64> = match nibbles.len() {
        3 | 4 => nibbles.iter().map(|n| n * 17.0).collect(),
        6 | 8 => nibbles.chunks(2).map(|c| c[0] * 16.0 + c[1]).collect(),
        _ => return None,
    };
    Some(write_rgb([bytes[0], bytes[1], bytes[2]], bytes.get(3).map_or(1.0, |a| a / 255.0)))
}

/// The red, green and blue (0 to 1) of a hue in degrees, and a saturation and lightness (0 to 1).
fn hsl_to_rgb(hue: f64, saturation: f64, lightness: f64) -> [f64; 3] {
    let a = saturation * lightness.min(1.0 - lightness);
    [0.0, 8.0, 4.0].map(|n| {
        let k = (n + hue / 30.0) % 12.0;
        lightness - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0)
    })
}

#[cfg(test)]
mod tests {
    use super::parse_color;

    #[test]
    fn colors_are_written_as_webkit_does() {
        for (text, written) in [
            ("#f00", "rgb(255, 0, 0)"),
            ("#f0f8", "rgba(255, 0, 255, 0.533)"),
            ("#ff00ff80", "rgba(255, 0, 255, 0.5)"),
            ("rgb(1.4 2.5 3.6)", "rgb(1, 3, 4)"),
            ("rgb(10%, 20%, 30%)", "rgb(26, 51, 77)"),
            ("rgba(1,2,3,0.12345)", "rgba(1, 2, 3, 0.12)"),
            ("hsl(120, 50%, 50%)", "rgb(64, 191, 64)"),
            ("hsl(1rad 50% 50%)", "rgb(191, 186, 64)"),
            ("hwb(120 10% 20% / .3)", "rgba(26, 204, 26, 0.3)"),
            ("lab(50 40% -59%)", "lab(50 50 -73.75)"),
            ("lab(150 40 59 / 50%)", "lab(100 40 59 / 0.5)"),
            ("lch(50 40 -30)", "lch(50 40 330)"),
            ("oklch(63.7% 0.237 25.331)", "oklch(0.637 0.237 25.330999)"),
            ("oklch(60% 0.1 none)", "oklch(0.6 0.1 none)"),
            ("color(xyz 0.1 0.2 none / 1)", "color(xyz-d65 0.1 0.2 none)"),
            ("color-mix(in srgb,  red, blue)", "color-mix(in srgb, red, blue)"),
            ("rgb(from red r g b)", "rgb(from red r g b)"),
            ("rebeccapurple", "rebeccapurple"),
        ] {
            assert_eq!(parse_color(text).as_deref(), Some(written), "{text}");
        }
        for text in ["", "bogus", "#12", "#ggg", "rgb(1,2)", "rgb(10%,20,30)", "rgb(1 2 3 4)", "lab(50, 40, 59)", "foo(1 2 3)", "red blue"] {
            assert_eq!(parse_color(text), None, "{text}");
        }
    }
}
