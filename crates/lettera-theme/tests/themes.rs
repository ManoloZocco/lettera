//! The themes against the stylesheet of the app, and the contrast that they must keep.
#![allow(clippy::unwrap_used)]

use std::collections::HashMap;

use lettera_config::settings::{AccentColor, Settings, ThemeMode};
use lettera_theme::{Color, Palette, Theme, accent_colors};

const ACCENTS: [AccentColor; 6] = [
    AccentColor::Blue,
    AccentColor::Purple,
    AccentColor::Green,
    AccentColor::Teal,
    AccentColor::Orange,
    AccentColor::Rose,
];

/// Every palette that a user can choose.
fn all() -> impl Iterator<Item = (String, Theme, Palette)> {
    Theme::ALL
        .into_iter()
        .flat_map(|theme| ACCENTS.map(|accent| (format!("{accent:?} on {theme:?}"), theme, theme.palette(accent))))
}

/// The fills on which there can be some text, all over the page.
fn surfaces(p: &Palette) -> [(&'static str, [Color; 2]); 6] {
    [
        ("page", p.background),
        ("secondary", p.secondary),
        ("muted", p.muted),
        ("card", p.card),
        ("popover", p.popover),
        ("sidebar", p.sidebar),
    ]
    .map(|(name, color)| (name, [p.background, color]))
}

#[track_caller]
fn at_least(least: f64, color: Color, layers: &[Color], what: &str) {
    let contrast = color.contrast_on(layers);
    assert!(contrast >= least, "{what}: {contrast:.2}, less than {least}");
}

#[test]
fn an_accent_reads_as_text_and_as_a_button() {
    for (name, theme, p) in all().filter(|(_, theme, _)| !theme.has_fixed_palette()) {
        assert_eq!(p.primary, p.ring, "{theme:?}");
        for surface in [p.background, p.sidebar] {
            at_least(4.5, p.primary, &[p.background, surface], &name);
            // The active row has a tint of the accent behind.
            at_least(4.5, p.primary, &[p.background, surface, p.primary.with_alpha(0.1)], &name);
        }
        at_least(4.5, p.primary_foreground, &[p.primary], &name);
    }
}

#[test]
fn the_focus_ring_is_seen() {
    for (name, _, p) in all() {
        at_least(3.0, p.ring, &[p.background], &name);
        at_least(3.0, p.ring, &[p.background, p.sidebar], &name);
    }
}

#[test]
fn text_reads_on_every_surface() {
    for (name, _, p) in all() {
        for (surface, layers) in surfaces(&p) {
            let what = format!("{name}, {surface}");
            at_least(4.5, p.muted_foreground, &layers, &what);
            // Under the mouse, a row has a tint of the text.
            let hovered = p.foreground.with_alpha(0.05 * p.foreground.alpha);
            at_least(4.5, p.muted_foreground, &[layers[0], layers[1], hovered], &what);
            at_least(4.5, p.destructive, &layers, &what);
            for status in [p.success, p.warning] {
                at_least(4.5, status, &layers, &what);
                at_least(4.5, status, &[layers[0], layers[1], status.with_alpha(0.12)], &what);
            }
            at_least(3.0, p.control_border, &layers, &what);
        }
        at_least(4.5, p.destructive_foreground, &[p.destructive], &name);
        at_least(4.5, p.success_foreground, &[p.success], &name);
        at_least(4.5, p.warning_foreground, &[p.warning], &name);
    }
}

#[test]
fn code_and_found_text_read_on_the_page() {
    for (name, _, p) in all() {
        let syntax = [
            p.syn_keyword,
            p.syn_string,
            p.syn_number,
            p.syn_builtin,
            p.syn_function,
            p.syn_variable,
            p.syn_meta,
            p.syn_comment,
        ];
        for color in syntax {
            at_least(4.5, color, &[p.background], &name);
            at_least(4.5, color, &[p.background, p.secondary], &name);
        }
        for found in [p.highlight_bg, p.highlight_current_bg] {
            at_least(4.5, p.foreground, &[p.background, found], &name);
        }
    }
}

#[test]
fn the_shade_of_the_accent_follows_the_theme() {
    let blue = AccentColor::Blue;
    assert_eq!(Theme::Light.palette(blue).primary, accent_colors(blue, false).0);
    assert_eq!(Theme::Nord.palette(blue).primary, accent_colors(blue, true).0);
    assert_eq!(Theme::Nord.palette(blue).primary_foreground, accent_colors(blue, true).1);
    assert_eq!(
        Theme::HighContrastDark.palette(blue),
        Theme::HighContrastDark.palette(AccentColor::Rose)
    );
}

#[test]
fn the_automatic_theme_follows_the_system() {
    assert_eq!(Theme::resolve(ThemeMode::Auto, true), Theme::Dark);
    assert_eq!(Theme::resolve(ThemeMode::Auto, false), Theme::Light);
    assert_eq!(Theme::resolve(ThemeMode::Sepia, true), Theme::Sepia);
}

/// The colors of a theme as the stylesheet has them, by name.
fn in_stylesheet(css: &str, theme: &str) -> HashMap<String, String> {
    let start = format!("[data-theme=\"{theme}\"] {{\n");
    let mut found = HashMap::new();
    // Only the blocks with this theme alone, or with `:root` before.
    for (at, _) in css.match_indices(&start) {
        let before = &css[..at];
        if before.ends_with(",\n") && !before.ends_with(":root,\n") {
            continue;
        }
        let block = css[at + start.len()..].split('}').next().unwrap();
        for line in block.lines() {
            if let Some((name, value)) = line.trim().strip_prefix("--").and_then(|l| l.split_once(": ")) {
                found.insert(name.replace('-', "_"), value.trim_end_matches(';').to_owned());
            }
        }
    }
    found
}

/// A color as the stylesheet writes it, in lowercase.
fn written(color: &str) -> Option<String> {
    let numbers: Vec<f32> = color.split(", ").map(|n| n.rsplit(' ').next()?.parse().ok()).collect::<Option<_>>()?;
    let [r, g, b, a] = numbers[..] else { return None };
    Some(if a == 0.0 {
        "transparent".into()
    } else if a == 1.0 {
        format!("#{:02x}{:02x}{:02x}", r as u8, g as u8, b as u8)
    } else {
        format!("rgba({r}, {g}, {b}, {a})")
    })
}

#[test]
fn the_colors_are_those_of_the_stylesheet() {
    let css = include_str!("../../../src/styles/globals.css").replace("\r\n", "\n");
    let names = ["light", "dark", "sepia", "paper", "nord", "dracula", "solarized-dark", "high-contrast-light", "high-contrast-dark"];
    for (theme, name) in Theme::ALL.into_iter().zip(names) {
        let expected = in_stylesheet(&css, name);
        let palette = format!("{:?}", theme.palette(AccentColor::Blue));
        let mut compared = 0;
        for field in palette.trim_start_matches("Palette { ").split(" }") {
            let Some((field, color)) = field.split_once(": Color { ") else { continue };
            let field = field.trim_start_matches(", ");
            let Some(value) = expected.get(field) else {
                assert!(theme.has_fixed_palette() && field.starts_with("syn_"), "{name}: {field}");
                continue;
            };
            // The accent takes the place of these.
            if !theme.has_fixed_palette() && ["primary", "primary_foreground", "ring"].contains(&field) {
                continue;
            }
            let mut value = value.to_lowercase();
            if value.contains('.') && value.ends_with("0)") {
                value.replace_range(value.len() - 2.., ")");
            }
            assert_eq!(written(color).unwrap(), value, "{name}: {field}");
            compared += 1;
        }
        assert!(compared > 30, "{name}: {compared}");
    }
}

#[test]
fn in_the_dark_hours_the_theme_is_dark() {
    let mut settings = Settings { theme_mode: ThemeMode::Sepia, ..Settings::default() };
    let at = |settings: &Settings, time: &str| Theme::at(settings, false, lettera_theme::time(time).unwrap());
    let own = Theme::resolve(ThemeMode::Sepia, false);
    settings.theme_schedule.dark_from = "20:00".into();
    settings.theme_schedule.dark_to = "07:00".into();
    assert_eq!(at(&settings, "23:00"), own, "it is off");
    settings.theme_schedule.enabled = true;
    // Past midnight, with the first minute in and the last out.
    for (time, theme) in
        [("12:00", own), ("19:59", own), ("20:00", Theme::Dark), ("00:00", Theme::Dark), ("06:59", Theme::Dark), ("07:00", own)]
    {
        assert_eq!(at(&settings, time), theme, "{time}");
    }
    // A dark theme stays, and high contrast has its own.
    for (mode, theme) in [
        (ThemeMode::Nord, Theme::resolve(ThemeMode::Nord, false)),
        (ThemeMode::HighContrastLight, Theme::HighContrastDark),
        (ThemeMode::Light, Theme::Dark),
    ] {
        settings.theme_mode = mode;
        assert_eq!(at(&settings, "22:00"), theme, "{mode:?}");
    }
    // The accent is that of the theme of now.
    let accent = at(&settings, "22:00").palette(AccentColor::Rose).primary;
    assert_eq!(accent, Theme::Dark.palette(AccentColor::Rose).primary);
    // Within one day, and never when the two are the same.
    settings.theme_schedule.dark_from = "01:00".into();
    assert!(at(&settings, "03:00").is_dark() && !at(&settings, "23:00").is_dark());
    settings.theme_schedule.dark_to = "01:00".into();
    assert!(!at(&settings, "01:00").is_dark());
    // A time that is not one is the usual one.
    settings.theme_schedule.dark_from = "sera".into();
    assert!(at(&settings, "20:00").is_dark() && !at(&settings, "19:00").is_dark());
}

#[test]
fn a_time_of_the_day() {
    use lettera_theme::time;
    assert_eq!((time("07:05"), time("23:59"), time("7:00")), (Some(425), Some(1439), Some(420)));
    for wrong in ["", "24:00", "12:60", "12:5", "+1:00", "12", "a:00"] {
        assert_eq!(time(wrong), None, "{wrong}");
    }
}
