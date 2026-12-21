//! The elements that the body is made of, written as the `docx` library writes them.

use std::borrow::Cow;

use crate::js;

use super::Error;

/// Characters that the serializer of the library drops.
fn dropped(c: char) -> bool {
    matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}')
}

/// Escapes text and attribute values, which the library treats in the same way.
pub(super) fn esc(s: &str) -> Cow<'_, str> {
    if !s.chars().any(|c| dropped(c) || matches!(c, '&' | '<' | '>' | '"' | '\'')) {
        return s.into();
    }
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars().filter(|c| !dropped(*c)) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out.into()
}

/// `decimalNumber`: a finite number, rounded down.
pub(super) fn decimal(value: f64, what: &'static str) -> Result<String, Error> {
    if !value.is_finite() {
        return Err(Error::InvalidAttribute(what));
    }
    Ok(js::number_to_string(value.floor()))
}

/// `unsignedDecimalNumber`: [`decimal`], not below zero.
pub(super) fn unsigned(value: f64, what: &'static str) -> Result<String, Error> {
    if value.floor() < 0.0 {
        return Err(Error::InvalidAttribute(what));
    }
    decimal(value, what)
}

/// `hexColorValue`: `auto`, or six hexadecimal digits with an optional `#`.
pub(super) fn hex_color<'a>(value: &'a str, what: &'static str) -> Result<&'a str, Error> {
    if value == "auto" {
        return Ok(value);
    }
    let digits = value.strip_prefix('#').unwrap_or(value);
    if digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(digits)
    } else {
        Err(Error::InvalidAttribute(what))
    }
}

/// The formatting of a run.
#[derive(Debug, Default)]
pub(super) struct RunProps<'a> {
    pub(super) style: Option<&'static str>,
    pub(super) font: Option<&'a str>,
    pub(super) bold: Option<bool>,
    pub(super) italics: Option<bool>,
    pub(super) strike: bool,
    pub(super) color: Option<Cow<'a, str>>,
    pub(super) size: Option<f64>,
    pub(super) highlight: bool,
    pub(super) underline: bool,
    pub(super) shading: Option<String>,
    pub(super) subscript: bool,
    pub(super) superscript: bool,
    /// Language and country.
    pub(super) language: Option<(&'static str, &'static str)>,
}

/// An element that is absent when it has nothing inside.
fn wrapped(out: &mut String, tag: &str, inside: impl FnOnce(&mut String) -> Result<(), Error>) -> Result<(), Error> {
    let start = out.len();
    out.extend(["<", tag, ">"]);
    let empty = out.len();
    inside(out)?;
    if out.len() == empty {
        out.truncate(start);
    } else {
        out.extend(["</", tag, ">"]);
    }
    Ok(())
}

/// `<w:b/>`, or `<w:b w:val="false"/>`.
fn on_off(out: &mut String, tag: &str, value: bool) {
    out.extend(["<", tag, if value { "/>" } else { " w:val=\"false\"/>" }]);
}

pub(super) fn run_props(out: &mut String, p: &RunProps) -> Result<(), Error> {
    wrapped(out, "w:rPr", |out| {
        if let Some(style) = p.style {
            out.extend(["<w:rStyle w:val=\"", style, "\"/>"]);
        }
        if let Some(font) = p.font.filter(|f| !f.is_empty()) {
            let font = esc(font);
            out.extend(["<w:rFonts w:ascii=\"", &font, "\" w:cs=\"", &font, "\" w:eastAsia=\"", &font]);
            out.extend(["\" w:hAnsi=\"", &font, "\"/>"]);
        }
        if let Some(bold) = p.bold {
            on_off(out, "w:b", bold);
            on_off(out, "w:bCs", bold);
        }
        if let Some(italics) = p.italics {
            on_off(out, "w:i", italics);
            on_off(out, "w:iCs", italics);
        }
        if p.strike {
            out.push_str("<w:strike/>");
        }
        if let Some(color) = &p.color {
            out.extend(["<w:color w:val=\"", hex_color(color, "color")?, "\"/>"]);
        }
        if let Some(size) = p.size {
            let value = unsigned(size, "fontSizePt")?;
            out.extend(["<w:sz w:val=\"", &value, "\"/>"]);
            if size != 0.0 {
                out.extend(["<w:szCs w:val=\"", &value, "\"/>"]);
            }
        }
        if p.highlight {
            out.push_str("<w:highlight w:val=\"yellow\"/>");
        }
        if p.underline {
            out.push_str("<w:u w:val=\"single\"/>");
        }
        if let Some(fill) = &p.shading {
            shading(out, fill);
        }
        if p.subscript {
            out.push_str("<w:vertAlign w:val=\"subscript\"/>");
        }
        if p.superscript {
            out.push_str("<w:vertAlign w:val=\"superscript\"/>");
        }
        if let Some((language, country)) = p.language {
            out.extend(["<w:lang w:val=\"", language, "-", country, "\"/>"]);
        }
        Ok(())
    })
}

pub(super) fn shading(out: &mut String, fill: &str) {
    out.extend(["<w:shd w:fill=\"", fill, "\" w:color=\"auto\" w:val=\"clear\"/>"]);
}

/// The text of a run.
pub(super) enum RunText<'a> {
    Text(&'a str),
    /// What the library writes when it is given something else than a string as text.
    NotText,
}

pub(super) fn text_element(out: &mut String, text: RunText) {
    match text {
        RunText::Text(t) => out.extend(["<w:t xml:space=\"preserve\">", &esc(t), "</w:t>"]),
        RunText::NotText => out.push_str("<w:t xml:space=\"default\"/>"),
    }
}

/// A run with its text, after a line break if asked for.
pub(super) fn run(out: &mut String, props: &RunProps, line_break: bool, text: RunText) -> Result<(), Error> {
    out.push_str("<w:r>");
    run_props(out, props)?;
    if line_break {
        out.push_str("<w:br/>");
    }
    text_element(out, text);
    out.push_str("</w:r>");
    Ok(())
}

/// The vertical line at the left of a quotation or a callout.
#[derive(Debug, Clone, Copy)]
pub(super) struct LeftLine<'a> {
    pub(super) color: &'a str,
    pub(super) size: u32,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Border<'a> {
    Left(LeftLine<'a>),
    /// The line of a horizontal rule.
    Bottom,
}

/// The formatting of a paragraph, in the order in which it is written.
#[derive(Debug, Default)]
pub(super) struct ParaProps<'a> {
    pub(super) style: Option<&'static str>,
    pub(super) keep_next: Option<bool>,
    pub(super) page_break: bool,
    /// Level and placeholder of the numbering.
    pub(super) numbering: Option<(usize, &'a str)>,
    pub(super) border: Option<Border<'a>>,
    pub(super) fill: Option<&'static str>,
    /// Single line spacing with nothing after, or single line spacing only.
    pub(super) spacing: Option<Spacing>,
    pub(super) indent_left: Option<f64>,
    pub(super) indent_hanging: bool,
    pub(super) align: Option<&'static str>,
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Spacing {
    /// Code.
    Single,
    /// The paragraph between two tables.
    Thin,
}

/// The indent of the marker of a list item, and the step from a level to the next, in twips.
pub(super) const LIST_STEP: u32 = 360;

pub(super) fn para_props(out: &mut String, p: &ParaProps) -> Result<(), Error> {
    wrapped(out, "w:pPr", |out| {
        if let Some(style) = p.style {
            out.extend(["<w:pStyle w:val=\"", style, "\"/>"]);
        }
        if let Some(keep_next) = p.keep_next {
            on_off(out, "w:keepNext", keep_next);
        }
        if p.page_break {
            out.push_str("<w:pageBreakBefore/>");
        }
        if let Some((level, key)) = p.numbering {
            out.push_str(&format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{{{key}}}\"/></w:numPr>"));
        }
        match p.border {
            Some(Border::Left(line)) => {
                let color = hex_color(line.color, "type")?;
                out.push_str(&format!(
                    "<w:pBdr><w:left w:val=\"single\" w:color=\"{color}\" w:sz=\"{}\" w:space=\"8\"/></w:pBdr>",
                    line.size
                ));
            }
            Some(Border::Bottom) => out.push_str(
                "<w:pBdr><w:bottom w:val=\"single\" w:color=\"BFBFBF\" w:sz=\"6\" w:space=\"1\"/></w:pBdr>",
            ),
            None => {}
        }
        if let Some(fill) = p.fill {
            shading(out, fill);
        }
        match p.spacing {
            Some(Spacing::Single) => out.push_str("<w:spacing w:line=\"240\" w:lineRule=\"auto\"/>"),
            Some(Spacing::Thin) => out.push_str("<w:spacing w:after=\"0\" w:line=\"240\" w:lineRule=\"auto\"/>"),
            None => {}
        }
        if let Some(left) = p.indent_left {
            let left = decimal(left, "indent")?;
            out.extend(["<w:ind w:left=\"", &left, "\""]);
            if p.indent_hanging {
                out.push_str(&format!(" w:hanging=\"{LIST_STEP}\""));
            }
            out.push_str("/>");
        }
        if let Some(align) = p.align {
            out.extend(["<w:jc w:val=\"", align, "\"/>"]);
        }
        Ok(())
    })
}

/// Ends the element opened just before `empty`, a position right after its `>`: with nothing after it, it
/// closes itself.
pub(super) fn close(out: &mut String, empty: usize, tag: &str) {
    if out.len() == empty {
        out.pop();
        out.push_str("/>");
    } else {
        out.extend(["</", tag, ">"]);
    }
}
