//! How Lettera looks: the colors of the themes, the accents, the measures of the text.
//!
//! The colors come from the stylesheet and from `themes.ts` of the app of today, with
//! `bun run modello:temi`; a test compares them with those files.

mod color;
mod palettes_generated;

use lettera_config::settings::{AccentColor, EditorWidth, FontFamily, Settings, Spacing, ThemeMode};

pub use color::Color;
pub use palettes_generated::Palette;

/// A theme, once it is known if the system is dark.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Theme {
    Light,
    Dark,
    Sepia,
    Paper,
    Nord,
    Dracula,
    SolarizedDark,
    HighContrastLight,
    HighContrastDark,
}

impl Theme {
    pub const ALL: [Theme; 9] = [
        Theme::Light,
        Theme::Dark,
        Theme::Sepia,
        Theme::Paper,
        Theme::Nord,
        Theme::Dracula,
        Theme::SolarizedDark,
        Theme::HighContrastLight,
        Theme::HighContrastDark,
    ];

    /// The theme of the settings: `Auto` follows the system.
    pub fn resolve(mode: ThemeMode, system_is_dark: bool) -> Theme {
        match mode {
            ThemeMode::Auto if system_is_dark => Theme::Dark,
            ThemeMode::Auto | ThemeMode::Light => Theme::Light,
            ThemeMode::Dark => Theme::Dark,
            ThemeMode::Sepia => Theme::Sepia,
            ThemeMode::Paper => Theme::Paper,
            ThemeMode::Nord => Theme::Nord,
            ThemeMode::Dracula => Theme::Dracula,
            ThemeMode::SolarizedDark => Theme::SolarizedDark,
            ThemeMode::HighContrastLight => Theme::HighContrastLight,
            ThemeMode::HighContrastDark => Theme::HighContrastDark,
        }
    }

    /// The theme of the settings at a time of the day, in minutes from midnight. In the dark hours it is the
    /// dark one nearest to that of the user, who has it back for the rest of the day.
    pub fn at(settings: &Settings, system_is_dark: bool, minutes: u32) -> Theme {
        let own = Theme::resolve(settings.theme_mode, system_is_dark);
        let schedule = &settings.theme_schedule;
        let from = time(&schedule.dark_from).unwrap_or(20 * 60);
        let to = time(&schedule.dark_to).unwrap_or(7 * 60);
        // The hours can go past midnight.
        let dark = if from <= to { (from..to).contains(&minutes) } else { minutes >= from || minutes < to };
        match own {
            own if !schedule.enabled || !dark || own.is_dark() => own,
            Theme::HighContrastLight => Theme::HighContrastDark,
            _ => Theme::Dark,
        }
    }

    /// If the page is dark.
    pub fn is_dark(self) -> bool {
        matches!(
            self,
            Theme::Dark | Theme::Nord | Theme::Dracula | Theme::SolarizedDark | Theme::HighContrastDark
        )
    }

    /// The themes that keep their own colors: an accent would only lower their contrast.
    pub fn has_fixed_palette(self) -> bool {
        matches!(self, Theme::HighContrastLight | Theme::HighContrastDark)
    }

    /// The colors, with the accent of the settings.
    pub fn palette(self, accent: AccentColor) -> Palette {
        let mut palette = self.base_palette();
        if !self.has_fixed_palette() {
            let (primary, foreground) = accent_colors(accent, self.is_dark());
            palette.primary = primary;
            palette.primary_foreground = foreground;
            palette.ring = primary;
        }
        palette
    }
}

/// `HH:MM`, in minutes from midnight.
pub fn time(text: &str) -> Option<u32> {
    let (hours, minutes) = text.trim().split_once(':')?;
    let number = |text: &str, max: u32| {
        let digits = text.bytes().all(|b| b.is_ascii_digit());
        text.parse::<u32>().ok().filter(|n| digits && *n <= max)
    };
    (minutes.len() == 2 && hours.len() <= 2).then_some(())?;
    Some(number(hours, 23)? * 60 + number(minutes, 59)?)
}

/// An accent, and the color of what is written on it. No single shade reads well on both kinds of
/// background, so there is one for the light themes and one for the dark ones.
pub fn accent_colors(accent: AccentColor, dark: bool) -> (Color, Color) {
    palettes_generated::accent(accent, dark)
}

/// The height of a line, in sizes of the text.
pub fn line_height(value: Spacing) -> f32 {
    match value {
        Spacing::Compact => 1.3,
        Spacing::Normal => 1.65,
        Spacing::Airy => 2.0,
    }
}

/// How much the spaces between the blocks grow.
pub fn spacing(value: Spacing) -> f32 {
    match value {
        Spacing::Compact => 0.65,
        Spacing::Normal => 1.0,
        Spacing::Airy => 1.5,
    }
}

/// The width of the text, in widths of the digit zero; `None` is all the window.
pub fn text_width(value: EditorWidth) -> Option<f32> {
    match value {
        EditorWidth::Narrow => Some(55.0),
        EditorWidth::Normal => Some(65.0),
        EditorWidth::Wide => Some(80.0),
        EditorWidth::Full => None,
    }
}

/// The fonts to try in order: the last one is always there.
pub fn font_families(font: &FontFamily) -> Vec<&str> {
    match font {
        FontFamily::Literata => vec!["Literata", "Georgia", "serif"],
        FontFamily::Inter => vec!["Inter", "system-ui", "sans-serif"],
        FontFamily::JetBrainsMono => vec!["JetBrains Mono", "Consolas", "monospace"],
        FontFamily::SpecialElite => vec!["Special Elite", "Georgia", "serif"],
        FontFamily::System => vec!["system-ui", "sans-serif"],
        FontFamily::Os(name) => vec![name, "system-ui", "sans-serif"],
    }
}
