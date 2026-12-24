//! How the settings and the theme become the look of the editor and of what is around it.

use gpui::{App, Hsla, Pixels, Rgba, SharedString, Window, WindowAppearance, font, px};
use lettera_config::settings::{ParagraphIndent, Settings};
use lettera_editor::{CodeColors, Colors, Style};
use lettera_theme::{Color, Palette, Theme};

use crate::Environment;

pub fn color(color: Color) -> Hsla {
    let channel = |c: u8| f32::from(c) / 255.;
    Rgba { r: channel(color.red), g: channel(color.green), b: channel(color.blue), a: color.alpha }.into()
}

pub fn palette(window: &Window, cx: &App) -> Palette {
    let dark = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let settings = &cx.global::<Environment>().settings;
    let now = jiff::Zoned::now();
    let minutes = now.hour().unsigned_abs() as u32 * 60 + now.minute().unsigned_abs() as u32;
    Theme::at(settings, dark, minutes).palette(settings.accent_color)
}

/// The first font of the list that this computer has.
fn family(settings: &Settings, cx: &App) -> SharedString {
    let names = cx.text_system().all_font_names();
    let wanted = lettera_theme::font_families(&settings.font_family);
    let found = wanted.iter().find_map(|wanted| match *wanted {
        "system-ui" | "sans-serif" => Some(".SystemUIFont".to_owned()),
        name => names.iter().find(|n| n.as_str() == name).cloned(),
    });
    found.unwrap_or_else(|| "Literata".into()).into()
}

/// The look of a document, or of a file of code.
pub fn style(plain: bool, palette: &Palette, cx: &App) -> Style {
    let style = editor_style(palette, cx);
    if !plain {
        return style;
    }
    let zoom = cx.global::<Environment>().settings.editor_zoom as f32;
    Style {
        font: style.code_font.clone(),
        size: px(13. * zoom),
        line_height: 1.55,
        measure: Pixels::MAX,
        paragraph_gap: 0.,
        first_indent: 0.,
        top: px(12.),
        side: px(12.),
        ..style
    }
}

fn editor_style(palette: &Palette, cx: &App) -> Style {
    let settings = &cx.global::<Environment>().settings;
    let text = family(settings, cx);
    let size = px((settings.font_size * settings.editor_zoom) as f32);
    let zero = cx.text_system().ch_advance(cx.text_system().resolve_font(&font(text.clone())), size);
    let measure = match lettera_theme::text_width(settings.editor_width) {
        Some(digits) => zero.unwrap_or(size * 0.55) * digits,
        None => Pixels::MAX,
    };
    let default = Style::default();
    Style {
        font: text,
        size,
        measure,
        line_height: lettera_theme::line_height(settings.line_height),
        paragraph_gap: default.paragraph_gap * lettera_theme::spacing(settings.paragraph_spacing),
        heading_gap: lettera_theme::spacing(settings.heading_spacing),
        list_gap: lettera_theme::spacing(settings.list_spacing),
        item_gap: lettera_theme::spacing(settings.list_item_spacing),
        first_indent: if settings.paragraph_indent == ParagraphIndent::None { 0. } else { default.first_indent.max(1.5) },
        colors: Colors {
            background: color(palette.background),
            text: color(palette.foreground),
            muted: color(palette.muted_foreground),
            accent: color(palette.primary),
            surface: color(palette.muted),
            border: color(palette.border),
            selection: color(palette.primary.with_alpha(0.25)),
            cursor: color(palette.primary),
            code: CodeColors {
                keyword: color(palette.syn_keyword),
                string: color(palette.syn_string),
                number: color(palette.syn_number),
                builtin: color(palette.syn_builtin),
                function: color(palette.syn_function),
                variable: color(palette.syn_variable),
                meta: color(palette.syn_meta),
                comment: color(palette.syn_comment),
            },
            ..default.colors
        },
        ..default
    }
}
