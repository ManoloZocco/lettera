//! What the DOCX and ODT writers share: the options they accept, the page geometry, and the passes over
//! the document that do not depend on the target format (footnote numbering, colours, image sizing).
//!
//! A port of `src/lib/export-document.ts` and of the parts of `export-images.ts` that do no I/O.

mod footnotes;
mod images;
mod nodes;
mod package;

use std::collections::HashMap;

use lettera_model::{Node, Value};

use crate::js::{self, math_max, math_min, math_round};

pub use footnotes::{footnote_paragraphs, FootnotePlan, NoteReference};
pub use images::{image_sources, probe_image, ExportImage, ImageType, Probe};
pub(crate) use nodes::{
    cells_of, column_pixels, heading_level, image_of, is_header_row, link_target, list_kind, orphan_note_label,
    reference_label, shared_widths, span_of, task_checkbox, text_align, variable_key, Align, ListKind, BULLETS,
    MAX_TABLE_CELLS,
};
pub(crate) use package::{Package, PackageError};

/// The style preset of the exported file.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub enum Style {
    /// Georgia and dark headings.
    #[default]
    Classic,
    /// Calibri and blue headings.
    Modern,
}

/// The fonts and colours of a [`Style`].
#[derive(Debug, Clone, Copy)]
pub struct StylePreset {
    /// Font of the body text.
    pub body_font: &'static str,
    /// Font of the headings.
    pub heading_font: &'static str,
    /// Colour of the headings, `RRGGBB`.
    pub heading_color: &'static str,
    /// Font of code.
    pub mono_font: &'static str,
}

impl Style {
    /// The fonts and colours.
    pub fn preset(self) -> StylePreset {
        let (font, heading_color, mono_font) = match self {
            Style::Classic => ("Georgia", "1A1A1A", "Courier New"),
            Style::Modern => ("Calibri", "0075DE", "Consolas"),
        };
        StylePreset { body_font: font, heading_font: font, heading_color, mono_font }
    }
}

/// The language of the document. No language (`None` in the options) is the "disabled" of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub enum Language {
    /// Italian.
    It,
    /// English.
    En,
    /// French.
    Fr,
    /// Spanish.
    Es,
    /// German.
    De,
    /// Portuguese.
    Pt,
}

impl Language {
    /// Language and country, as in `it-IT`.
    pub fn tag(self) -> (&'static str, &'static str) {
        match self {
            Language::It => ("it", "IT"),
            Language::En => ("en", "US"),
            Language::Fr => ("fr", "FR"),
            Language::Es => ("es", "ES"),
            Language::De => ("de", "DE"),
            Language::Pt => ("pt", "PT"),
        }
    }
}

/// Line spacing of the body text. Without one the body keeps a comfortable 1.15.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub enum LineSpacing {
    /// 1.
    Single,
    /// 1.5.
    OnePointFive,
    /// 2.
    Double,
}

/// Page margins: the same values that the compiled HTML and PDF use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub enum Margins {
    /// 0.7 inches.
    Narrow,
    /// 1 inch.
    #[default]
    Normal,
    /// 1.3 inches.
    Wide,
}

/// Where page numbers go. No page numbers is `None` in the options.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub enum PageNumbers {
    /// Centred at the bottom.
    BottomCenter,
    /// On the right at the bottom.
    BottomRight,
}

/// The options of an export. The writers are pure: the date and the pictures come from the caller.
#[derive(Debug, Clone, Default)]
pub struct ExportOptions {
    /// Title written into the file properties.
    pub title: String,
    /// Style preset.
    pub style: Style,
    /// Author written into the file properties; empty when unknown.
    pub author: String,
    /// Language of the document.
    pub language: Option<Language>,
    /// Values of the `variable` nodes, by key. The app always gives a map, empty if the project has none; only
    /// without one is a key such as `constructor` an ordinary missing variable.
    pub variables: Option<HashMap<String, String>>,
    /// Overrides the body font of the style preset (compile settings).
    pub body_font: Option<String>,
    /// Body size in points; 11 when absent.
    pub font_size_pt: Option<f64>,
    /// Line spacing.
    pub line_spacing: Option<LineSpacing>,
    /// Page margins.
    pub margins: Margins,
    /// Page numbers.
    pub page_numbers: Option<PageNumbers>,
    /// The pictures already read, by the `src` of the image node. An image that is not here becomes a text
    /// placeholder. See [`image_sources`].
    pub images: HashMap<String, ExportImage>,
    /// Creation date, UTC, as `YYYY-MM-DDTHH:MM:SS`.
    pub created: String,
}

impl ExportOptions {
    pub(crate) fn body_font(&self) -> &str {
        self.body_font.as_deref().unwrap_or(self.style.preset().body_font)
    }

    pub(crate) fn font_size(&self) -> f64 {
        self.font_size_pt.unwrap_or(11.0)
    }
}

/// Colour of a callout of a given `type` attribute, as the TypeScript looks it up in a plain object: a
/// name that every object has (`constructor`, `toString`...) gives the text of that member.
pub(crate) fn callout_color(kind: Option<&Value>) -> String {
    let kind = match kind {
        Some(v) if js::is_truthy(v) => js::to_js_string(v),
        _ => "info".to_owned(),
    };
    match kind.as_str() {
        "info" => "3B82F6".to_owned(),
        "tip" => "10B981".to_owned(),
        "warning" => "F59E0B".to_owned(),
        "danger" => "EF4444".to_owned(),
        "__proto__" => "[object Object]".to_owned(),
        "constructor" => "function Object() { [native code] }".to_owned(),
        name if is_object_member(name) => format!("function {name}() {{ [native code] }}"),
        _ => "3B82F6".to_owned(),
    }
}

/// The names that a JavaScript object has even when it is empty (`Object.prototype`).
pub(crate) fn is_object_member(name: &str) -> bool {
    matches!(
        name,
        "constructor"
            | "__proto__"
            | "__defineGetter__"
            | "__defineSetter__"
            | "__lookupGetter__"
            | "__lookupSetter__"
            | "hasOwnProperty"
            | "isPrototypeOf"
            | "propertyIsEnumerable"
            | "toString"
            | "toLocaleString"
            | "valueOf"
    )
}

/// Heading sizes in points, h1 to h6.
pub const HEADING_SIZES_PT: [u32; 6] = [20, 16, 13, 12, 11, 11];

/// Width of an ISO A4 page, in twentieths of a point.
pub const A4_WIDTH_TWIPS: u32 = 11906;
/// Height of an ISO A4 page, in twentieths of a point.
pub const A4_HEIGHT_TWIPS: u32 = 16838;

/// The margin on each side, in twentieths of a point.
pub fn margin_twips(margins: Margins) -> u32 {
    match margins {
        Margins::Narrow => 1008,
        Margins::Normal => 1440,
        Margins::Wide => 1872,
    }
}

/// The width of the text column, in twentieths of a point.
pub fn content_width_twips(margins: Margins) -> u32 {
    A4_WIDTH_TWIPS - 2 * margin_twips(margins)
}

/// Line height as a factor of the size.
pub fn line_height_factor(spacing: Option<LineSpacing>) -> f64 {
    match spacing {
        Some(LineSpacing::Single) => 1.0,
        Some(LineSpacing::OnePointFive) => 1.5,
        Some(LineSpacing::Double) => 2.0,
        None => 1.15,
    }
}

/// Twentieths of a point to centimetres.
pub fn twips_to_cm(twips: f64) -> f64 {
    (twips / 1440.0) * 2.54
}

/// Twentieths of a point to CSS pixels (96 dpi).
pub fn twips_to_px(twips: f64) -> f64 {
    twips / 15.0
}

/// CSS pixels to centimetres.
pub fn px_to_cm(px: f64) -> f64 {
    (px / 96.0) * 2.54
}

/// The text of a node and of its descendants.
pub fn text_of(node: &Node) -> String {
    let mut out = String::new();
    push_text(node, &mut out);
    out
}

fn push_text(node: &Node, out: &mut String) {
    match node.text.as_deref() {
        Some(t) if !t.is_empty() => out.push_str(t),
        _ => node.content.iter().for_each(|c| push_text(c, out)),
    }
}

/// The colour as `RRGGBB`, or `None` for anything that is not a literal colour.
pub fn parse_css_color(value: Option<&Value>) -> Option<String> {
    let Some(Value::String(value)) = value else { return None };
    let v = js::trim(value);
    if let Some(hex) = v.strip_prefix('#') {
        if !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        return match hex.len() {
            3 => Some(hex.chars().flat_map(|c| [c, c]).collect::<String>().to_ascii_uppercase()),
            6 | 8 => Some(hex[..6].to_ascii_uppercase()),
            _ => None,
        };
    }
    rgb_color(v)
}

/// `^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)`, ignoring case: what follows the third number does not matter.
fn rgb_color(v: &str) -> Option<String> {
    let rest = strip_ascii_prefix(v, "rgb")?;
    let rest = strip_ascii_prefix(rest, "a").unwrap_or(rest);
    let mut rest = rest.strip_prefix('(')?.trim_start_matches(js::is_space);
    let mut out = String::new();
    for i in 0..3 {
        if i > 0 {
            let after = rest.trim_start_matches(|c| c == ',' || js::is_space(c));
            if after.len() == rest.len() {
                return None;
            }
            rest = after;
        }
        let end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let number: f64 = rest[..end].parse().ok()?;
        out.push_str(&format!("{:02X}", number.min(255.0) as u8));
        rest = &rest[end..];
    }
    Some(out)
}

fn strip_ascii_prefix<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &text[prefix.len()..])
}

/// Display size in CSS pixels, never wider than the text column: width and height.
pub fn image_display_size(node: &Node, image: &ExportImage, column_px: f64) -> (f64, f64) {
    let preset = match node.attrs.get("widthPreset") {
        Some(Value::String(p)) => p.as_str(),
        _ => "",
    };
    let percent = js::to_number(node.attrs.get("width"));
    let (natural_width, natural_height) = (f64::from(image.width), f64::from(image.height));
    let width = if preset == "wide" || preset == "full" {
        column_px
    } else if percent.is_finite() && percent > 0.0 {
        (column_px * percent) / 100.0
    } else {
        natural_width
    };
    let width = math_max(1.0, math_min(width, column_px));
    let height = if image.width > 0 { (width * natural_height) / natural_width } else { width };
    (math_round(width), math_round(height))
}

/// The text that stands for an image that cannot be embedded.
pub fn image_placeholder(node: &Node) -> String {
    let alt = ["alt", "caption"].iter().filter_map(|k| node.attrs.get(k)).find(|v| js::is_truthy(v));
    match alt {
        Some(v) => format!("[{}]", js::to_js_string(v)),
        None => "[image]".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_as_the_typescript_reads_them() {
        let color = |s: &str| parse_css_color(Some(&Value::String(s.to_owned())));
        assert_eq!(color(" #aB3 ").as_deref(), Some("AABB33"));
        assert_eq!(color("#0075de80").as_deref(), Some("0075DE"));
        assert_eq!(color("RGBA( 1,2 , 999 trailing").as_deref(), Some("0102FF"));
        assert_eq!(color("rgb(12  3 4)").as_deref(), Some("0C0304"));
        for bad in ["red", "#12", "#1234567", "rgb(1,2)", "rgb (1,2,3)", "rgb(1.5,2,3)", "rgb(-1,2,3)", "#é1"] {
            assert_eq!(color(bad), None, "{bad}");
        }
        assert_eq!(parse_css_color(Some(&Value::Number(1.0))), None);
    }
}
