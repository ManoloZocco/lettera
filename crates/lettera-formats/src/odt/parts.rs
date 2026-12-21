//! Escaping, measures and the parts of the package that do not depend on the walk over the document.

use std::borrow::Cow;

use crate::export::{
    line_height_factor, margin_twips, twips_to_cm, ExportImage, ExportOptions, PageNumbers,
    HEADING_SIZES_PT,
};
use crate::js::{self, math_max, math_round};

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
xmlns:draw=\"urn:oasis:names:tc:opendocument:xmlns:drawing:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:xlink=\"http://www.w3.org/1999/xlink\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\" \
xmlns:svg=\"urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0\"";

const DECLARATION: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>";

pub(super) const MIMETYPE: &str = "application/vnd.oasis.opendocument.text";

/// Characters that XML 1.0 forbids, as far as the TypeScript removes them.
fn forbidden(c: char) -> bool {
    matches!(c, '\0'..='\u{8}' | '\u{b}' | '\u{c}' | '\u{e}'..='\u{1f}' | '\u{fffe}' | '\u{ffff}')
}

/// Escapes text for XML and drops the control characters.
pub(super) fn esc(s: &str) -> Cow<'_, str> {
    if !s.chars().any(|c| forbidden(c) || matches!(c, '&' | '<' | '>' | '"')) {
        return s.into();
    }
    let mut out = String::with_capacity(s.len() + 16);
    for c in s.chars().filter(|c| !forbidden(*c)) {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            other => out.push(other),
        }
    }
    out.into()
}

/// Writer collapses runs of white space like HTML, so spaces beyond the first, tabs and line breaks need
/// their own elements. `keep_indent` also protects spaces at the start of a line, which matters for code.
pub(super) fn odf_text(out: &mut String, s: &str, keep_indent: bool) {
    let mut line_start = true;
    let mut rest = s;
    while let Some(first) = rest.chars().next() {
        let end = match first {
            '\n' | '\t' => 1,
            ' ' => rest.find(|c| c != ' ').unwrap_or(rest.len()),
            _ => rest.find([' ', '\t', '\n']).unwrap_or(rest.len()),
        };
        let (token, after) = rest.split_at(end);
        rest = after;
        match first {
            '\n' => {
                out.push_str("<text:line-break/>");
                line_start = true;
                continue;
            }
            '\t' => out.push_str("<text:tab/>"),
            ' ' => {
                // A leading space of a line of code cannot be a literal one.
                let literal = !(keep_indent && line_start);
                if literal {
                    out.push(' ');
                }
                match token.len() - usize::from(literal) {
                    0 => {}
                    1 => out.push_str("<text:s/>"),
                    count => out.push_str(&format!("<text:s text:c=\"{count}\"/>")),
                }
            }
            _ => out.push_str(&esc(token)),
        }
        line_start = false;
    }
}

/// A length in centimetres, to the thousandth.
pub(super) fn cm(n: f64) -> String {
    format!("{}cm", js::number_to_string(math_max(0.0, math_round(n * 1000.0) / 1000.0)))
}

/// `text:start-value` of the first item of an ordered list that does not start at one.
pub(super) fn start_attribute(out: &mut String, start: Option<f64>) {
    if let Some(start) = start.filter(|s| s.is_finite() && *s > 1.0) {
        out.extend([" text:start-value=\"", &js::number_to_string(start), "\""]);
    }
}

fn font_faces(options: &ExportOptions) -> String {
    let preset = options.style.preset();
    let body = options.body_font.as_deref().unwrap_or(preset.body_font);
    let fixed = " style:font-pitch=\"fixed\"";
    [("Body", body, ""), ("Heading", preset.heading_font, ""), ("Mono", preset.mono_font, fixed)]
        .iter()
        .map(|(name, family, pitch)| {
            let family = format!("'{family}'");
            format!("<style:font-face style:name=\"{name}\" svg:font-family=\"{}\"{pitch}/>", esc(&family))
        })
        .collect()
}

pub(super) fn content_xml(options: &ExportOptions, automatic_styles: &str, body: &str) -> String {
    [
        DECLARATION,
        "<office:document-content ",
        NS,
        " office:version=\"1.2\"><office:font-face-decls>",
        &font_faces(options),
        "</office:font-face-decls><office:automatic-styles>",
        automatic_styles,
        "</office:automatic-styles><office:body><office:text>",
        body,
        "</office:text></office:body></office:document-content>",
    ]
    .concat()
}

fn heading_styles() -> String {
    const SPACE: [(&str, &str); 6] =
        [("0.64", "0.28"), ("0.49", "0.21"), ("0.39", "0.18"), ("0.32", "0.14"), ("0.28", "0.14"), ("0.28", "0.14")];
    HEADING_SIZES_PT
        .iter()
        .zip(SPACE)
        .enumerate()
        .map(|(i, (pt, (before, after)))| {
            let level = i + 1;
            let italic = if level >= 5 { " fo:font-style=\"italic\"" } else { "" };
            let weight = if level == 6 { "normal" } else { "bold" };
            format!(
                "<style:style style:name=\"Heading_20_{level}\" style:display-name=\"Heading {level}\" \
                 style:family=\"paragraph\" style:parent-style-name=\"Heading\" \
                 style:next-style-name=\"Text_20_body\" style:default-outline-level=\"{level}\" \
                 style:class=\"text\"><style:paragraph-properties fo:margin-top=\"{before}cm\" \
                 fo:margin-bottom=\"{after}cm\"/><style:text-properties fo:font-size=\"{pt}pt\" \
                 fo:font-weight=\"{weight}\" style:font-weight-asian=\"{weight}\" \
                 style:font-weight-complex=\"{weight}\"{italic}/></style:style>"
            )
        })
        .collect()
}

/// The styles that every document has: the ones `styles.xml` names.
fn common_styles(options: &ExportOptions) -> String {
    let language = options.language.map_or_else(String::new, |l| {
        let (language, country) = l.tag();
        format!(" fo:language=\"{language}\" fo:country=\"{country}\"")
    });
    let size = options.font_size_pt.unwrap_or(11.0);
    let number = js::number_to_string;
    let line_height = number(math_round(line_height_factor(options.line_spacing) * 100.0));
    let color = options.style.preset().heading_color;
    let footer_align = if options.page_numbers == Some(PageNumbers::BottomRight) { "end" } else { "center" };
    let code_size = number(math_round(size * 0.9 * 10.0) / 10.0);
    let caption_size = number(math_max(8.0, size - 2.0));
    let note_size = number(math_max(8.0, size - 1.0));
    let size = number(size);
    let headings = heading_styles();
    format!(
        "<style:default-style style:family=\"paragraph\">\
         <style:paragraph-properties style:writing-mode=\"page\"/>\
         <style:text-properties style:font-name=\"Body\" fo:font-size=\"{size}pt\"{language} fo:hyphenate=\"false\"/>\
         </style:default-style>\
         <style:default-style style:family=\"graphic\"><style:graphic-properties style:wrap=\"none\"/>\
         </style:default-style>\
         <style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\"/>\
         <style:style style:name=\"Text_20_body\" style:display-name=\"Text body\" style:family=\"paragraph\" \
         style:parent-style-name=\"Standard\" style:class=\"text\">\
         <style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0.212cm\" \
         fo:line-height=\"{line_height}%\"/></style:style>\
         <style:style style:name=\"Heading\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" \
         style:next-style-name=\"Text_20_body\" style:class=\"text\">\
         <style:paragraph-properties fo:keep-with-next=\"always\"/>\
         <style:text-properties style:font-name=\"Heading\" fo:color=\"#{color}\"/></style:style>\
         {headings}\
         <style:style style:name=\"Preformatted_20_Text\" style:display-name=\"Preformatted Text\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"html\">\
         <style:paragraph-properties fo:margin-top=\"0.1cm\" fo:margin-bottom=\"0.3cm\" fo:padding=\"0.15cm\" \
         fo:background-color=\"#F5F5F5\"/>\
         <style:text-properties style:font-name=\"Mono\" fo:font-size=\"{code_size}pt\"/></style:style>\
         <style:style style:name=\"Table_20_Contents\" style:display-name=\"Table Contents\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"extra\"/>\
         <style:style style:name=\"Caption\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" \
         style:class=\"extra\"><style:paragraph-properties fo:text-align=\"center\" fo:margin-top=\"0.1cm\" \
         fo:margin-bottom=\"0.35cm\"/><style:text-properties fo:font-size=\"{caption_size}pt\" \
         fo:font-style=\"italic\" fo:color=\"#555555\"/></style:style>\
         <style:style style:name=\"Footnote\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" \
         style:class=\"extra\"><style:paragraph-properties fo:margin-left=\"0.4cm\" fo:text-indent=\"-0.4cm\"/>\
         <style:text-properties fo:font-size=\"{note_size}pt\"/></style:style>\
         <style:style style:name=\"Horizontal_20_Line\" style:display-name=\"Horizontal Line\" \
         style:family=\"paragraph\" style:parent-style-name=\"Standard\" style:class=\"html\">\
         <style:paragraph-properties fo:margin-top=\"0.2cm\" fo:margin-bottom=\"0.4cm\" \
         fo:border-bottom=\"0.02cm solid #BFBFBF\" fo:padding=\"0cm\"/>\
         <style:text-properties fo:font-size=\"6pt\"/></style:style>\
         <style:style style:name=\"Footer\" style:family=\"paragraph\" style:parent-style-name=\"Standard\" \
         style:class=\"extra\"><style:paragraph-properties fo:text-align=\"{footer_align}\"/></style:style>\
         <style:style style:name=\"Internet_20_link\" style:display-name=\"Internet link\" style:family=\"text\">\
         <style:text-properties fo:color=\"#0563C1\" style:text-underline-style=\"solid\" \
         style:text-underline-width=\"auto\" style:text-underline-color=\"font-color\"/></style:style>\
         <style:style style:name=\"Frame\" style:family=\"graphic\"><style:graphic-properties \
         style:vertical-pos=\"top\" style:vertical-rel=\"baseline\" fo:border=\"none\"/></style:style>"
    )
}

pub(super) fn styles_xml(options: &ExportOptions) -> String {
    let outline: String = (1..=10)
        .map(|level| {
            format!(
                "<text:outline-level-style text:level=\"{level}\" style:num-format=\"\">\
                 <style:list-level-properties text:list-level-position-and-space-mode=\"label-alignment\">\
                 <style:list-level-label-alignment text:label-followed-by=\"nothing\"/>\
                 </style:list-level-properties></text:outline-level-style>"
            )
        })
        .collect();
    let margin = cm(twips_to_cm(f64::from(margin_twips(options.margins))));
    let footer = if options.page_numbers.is_some() {
        "<style:footer><text:p text:style-name=\"Footer\">\
         <text:page-number text:select-page=\"current\">1</text:page-number></text:p></style:footer>"
    } else {
        ""
    };
    [
        DECLARATION,
        "<office:document-styles ",
        NS,
        " office:version=\"1.2\"><office:font-face-decls>",
        &font_faces(options),
        "</office:font-face-decls><office:styles>",
        &common_styles(options),
        "<text:outline-style style:name=\"Outline\">",
        &outline,
        "</text:outline-style><text:notes-configuration text:note-class=\"footnote\" style:num-format=\"1\" \
         text:start-value=\"0\" text:footnotes-position=\"page\" text:start-numbering-at=\"document\"/>\
         </office:styles><office:automatic-styles><style:page-layout style:name=\"pm1\">\
         <style:page-layout-properties fo:page-width=\"21.001cm\" fo:page-height=\"29.7cm\" \
         style:print-orientation=\"portrait\"",
        &format!(
            " fo:margin-top=\"{margin}\" fo:margin-bottom=\"{margin}\" fo:margin-left=\"{margin}\" \
             fo:margin-right=\"{margin}\"/>"
        ),
        "<style:footer-style><style:header-footer-properties fo:min-height=\"0cm\" fo:margin-top=\"0.4cm\"/>\
         </style:footer-style></style:page-layout></office:automatic-styles><office:master-styles>\
         <style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\">",
        footer,
        "</style:master-page></office:master-styles></office:document-styles>",
    ]
    .concat()
}

pub(super) fn meta_xml(options: &ExportOptions) -> String {
    let mut out = [DECLARATION, "<office:document-meta ", NS, " office:version=\"1.2\"><office:meta>"].concat();
    out.extend(["<meta:generator>Lettera</meta:generator><dc:title>", &esc(&options.title), "</dc:title>"]);
    if let Some(language) = options.language {
        let (language, country) = language.tag();
        out.push_str(&format!("<dc:language>{language}-{country}</dc:language>"));
    }
    let author = esc(&options.author);
    if !author.is_empty() {
        out.extend(["<meta:initial-creator>", &author, "</meta:initial-creator><dc:creator>", &author]);
        out.push_str("</dc:creator>");
    }
    let now = esc(&options.created);
    out.extend(["<meta:creation-date>", &now, "</meta:creation-date><dc:date>", &now, "</dc:date>"]);
    out.push_str("</office:meta></office:document-meta>");
    out
}

pub(super) fn manifest_xml(pictures: &[(String, &ExportImage)]) -> String {
    let entry = |path: &str, kind: &str| {
        format!("<manifest:file-entry manifest:full-path=\"{path}\" manifest:media-type=\"{kind}\"/>")
    };
    let mut out = [
        DECLARATION,
        "<manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" \
         manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.2\" \
         manifest:media-type=\"",
        MIMETYPE,
        "\"/>",
    ]
    .concat();
    for part in ["content.xml", "styles.xml", "meta.xml"] {
        out.push_str(&entry(part, "text/xml"));
    }
    for (path, image) in pictures {
        out.push_str(&entry(path, image.kind.mime()));
    }
    out.push_str("</manifest:manifest>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str, keep_indent: bool) -> String {
        let mut out = String::new();
        odf_text(&mut out, s, keep_indent);
        out
    }

    #[test]
    fn white_space_becomes_elements() {
        assert_eq!(text("a b  c   d", false), "a b <text:s/>c <text:s text:c=\"2\"/>d");
        assert_eq!(text("\t x\n  y \n z", false), "<text:tab/> x<text:line-break/> <text:s/>y <text:line-break/> z");
        let code = "<text:s text:c=\"2\"/>x<text:line-break/><text:s/>y<text:tab/> <text:s/>z";
        assert_eq!(text("  x\n y\t  z", true), code);
        assert_eq!(text("\u{1}  a\r<&>\"\u{fffe}", true), " <text:s/>a\r&lt;&amp;&gt;&quot;");
        assert_eq!(text("", false), "");
    }

    #[test]
    fn lengths() {
        assert_eq!(cm(1.0005), "1.001cm");
        assert_eq!(cm(1.0004), "1cm");
        assert_eq!(cm(-3.0), "0cm");
        assert_eq!(cm(0.635 * 2.0), "1.27cm");
        assert_eq!(cm(f64::NAN), "NaNcm");
    }
}
