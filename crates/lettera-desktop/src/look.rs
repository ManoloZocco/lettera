//! How the settings and the theme become the look of the editor and of what is around it.

use gpui::{rgba, App, Entity, Hsla, Pixels, Rgba, SharedString, Window, WindowAppearance, font, linear_color_stop, linear_gradient, px};
use lettera_config::settings::{Background, FontFamily, ParagraphIndent};
use lettera_editor::{CodeColors, Colors, EditorView, Style};
use lettera_theme::{Color, Palette, Theme};

use crate::Environment;
use crate::modes::page_colors;

pub fn color(color: Color) -> Hsla {
    let channel = |c: u8| f32::from(c) / 255.;
    Rgba { r: channel(color.red), g: channel(color.green), b: channel(color.blue), a: color.alpha }.into()
}

pub fn palette(window: &Window, cx: &App) -> Palette {
    theme(window, cx).palette(cx.global::<Environment>().settings.accent_color)
}

/// If the page is dark, whatever the theme is.
pub fn is_dark(window: &Window, cx: &App) -> bool {
    color(palette(window, cx).background).l < 0.5
}

/// If the lines are to be whole, and not to go away at their ends.
pub fn has_high_contrast(window: &Window, cx: &App) -> bool {
    theme(window, cx).has_fixed_palette()
}

fn theme(window: &Window, cx: &App) -> Theme {
    let dark = matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark);
    let settings = &cx.global::<Environment>().settings;
    let now = jiff::Zoned::now();
    let minutes = now.hour().unsigned_abs() as u32 * 60 + now.minute().unsigned_abs() as u32;
    Theme::at(settings, dark, minutes)
}

/// The first font of the list that this computer has.
pub(crate) fn family(font: &FontFamily, cx: &App) -> SharedString {
    let wanted = lettera_theme::font_families(font);
    let found = wanted.iter().find_map(|wanted| match *wanted {
        "system-ui" | "sans-serif" => Some(".SystemUIFont".to_owned()),
        name => crate::fonts::is_here(name, cx).then(|| name.to_owned()),
    });
    found.unwrap_or_else(|| "Literata".into()).into()
}

/// The colors of a page without distractions: those of the background that the user chose for it.
pub fn page_palette(window: &Window, cx: &App) -> Palette {
    let settings = &cx.global::<Environment>().settings;
    let Some((from, _, text)) = page_colors(settings.distraction_free_background) else {
        return palette(window, cx);
    };
    let hex = |hex: u32| Color::new((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 1.);
    // What is not of the page, such as a table, has to go with it whatever the theme is.
    let theme = if settings.distraction_free_background == Background::WarmPaper { Theme::Light } else { Theme::Dark };
    Palette { background: hex(from), foreground: hex(text), ..theme.palette(settings.accent_color) }
}

/// The document without distractions, on a background that is behind it.
pub fn page_style(palette: &Palette, cx: &App) -> Style {
    let settings = &cx.global::<Environment>().settings;
    let style = editor_style(palette, cx);
    Style {
        size: px((settings.distraction_free_font_size * settings.editor_zoom) as f32),
        measure: px(settings.distraction_free_width as f32),
        colors: Colors { background: gpui::transparent_black(), ..style.colors },
        ..style
    }
}

/// The background of a page without distractions.
pub fn page_background(palette: &Palette, cx: &App) -> gpui::Background {
    match page_colors(cx.global::<Environment>().settings.distraction_free_background) {
        Some((from, to, _)) => {
            linear_gradient(145., linear_color_stop(gpui::rgb(from), 0.), linear_color_stop(gpui::rgb(to), 1.))
        }
        None => color(palette.background).into(),
    }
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
        bottom: px(12.),
        bottom_share: 0.,
        side: px(12.),
        side_share: 1.,
        colors: Colors { cursor: style.colors.text, ..style.colors },
        ..style
    }
}

fn editor_style(palette: &Palette, cx: &App) -> Style {
    let settings = &cx.global::<Environment>().settings;
    let text = family(&settings.font_family, cx);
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
        missing: cx.global::<Environment>().texts.get("image.loadFailed"),
        line_height: lettera_theme::line_height(settings.line_height),
        paragraph_gap: default.paragraph_gap * lettera_theme::spacing(settings.paragraph_spacing),
        heading_gap: lettera_theme::spacing(settings.heading_spacing),
        side: px(92.),
        airy: true,
        bottom: px(0.),
        bottom_share: 0.5,
        side_share: 0.12,
        list_gap: lettera_theme::spacing(settings.list_spacing),
        item_gap: lettera_theme::spacing(settings.list_item_spacing),
        first_indent: if settings.paragraph_indent == ParagraphIndent::None { 0. } else { default.first_indent.max(1.5) },
        colors: Colors {
            background: color(palette.background),
            text: color(palette.foreground),
            muted: color(palette.muted_foreground),
            accent: color(palette.primary),
            surface: color(palette.secondary),
            highlight: rgba(if color(palette.background).l < 0.5 { 0xffd54f29 } else { 0xffd54f66 }).into(),
            border: color(palette.border),
            selection: color(palette.primary.with_alpha(0.25)),
            cursor: color(palette.primary),
            wrong: color(palette.destructive),
            filled: color(palette.warning),
            empty: color(palette.destructive),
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

/// Gives a field the colours of now, and its name and its hint in the language of now.
pub fn renew(field: &Entity<EditorView>, style: Style, [label, placeholder]: [&str; 2], cx: &mut App) {
    let texts = &cx.global::<Environment>().texts;
    let (label, placeholder) = (texts.get(label), texts.get(placeholder));
    field.update(cx, |field, cx| {
        field.set_style(style, cx);
        field.set_words(label, placeholder, cx);
    });
}
