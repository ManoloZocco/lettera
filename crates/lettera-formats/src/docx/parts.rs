//! The parts of the package that do not depend on the walk over the document, or only on its lists and links.

use crate::export::{
    line_height_factor, margin_twips, ExportOptions, PageNumbers, A4_HEIGHT_TWIPS, A4_WIDTH_TWIPS, BULLETS,
    HEADING_SIZES_PT,
};
use crate::js::{self, math_max, math_round};

use super::body::{Link, MAX_LIST_LEVEL};
use super::xml::{decimal, esc, run_props, RunProps, LIST_STEP};
use super::Error;

pub(super) const APP: &str = include_str!("fixed/app.xml");
pub(super) const CUSTOM: &str = include_str!("fixed/custom.xml");
pub(super) const ENDNOTES: &str = include_str!("fixed/endnotes.xml");
pub(super) const EMPTY_RELATIONSHIPS: &str = include_str!("fixed/empty.rels");
pub(super) const FONT_TABLE: &str = include_str!("fixed/font-table.xml");
pub(super) const ROOT_RELATIONSHIPS: &str = include_str!("fixed/root.rels");
pub(super) const SETTINGS: &str = include_str!("fixed/settings.xml");
pub(super) const THEME: &str = include_str!("fixed/theme1.xml");

const TYPES: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

/// The relationships of a part, numbered or named by the caller.
pub(super) struct Relationships(String);

impl Relationships {
    pub(super) fn new() -> Self {
        Relationships(String::new())
    }

    fn push(&mut self, id: &str, kind: &str, target: &str, mode: &str) {
        self.0.extend(["<Relationship Id=\"rId", id, "\" Type=\"", TYPES, kind, "\" Target=\""]);
        self.0.extend([&*esc(target), "\"", mode, "/>"]);
    }

    /// Adds a relationship: `id` follows `rId`, `kind` is the last step of its type.
    pub(super) fn add(&mut self, id: usize, kind: &str, target: &str) {
        self.push(&id.to_string(), kind, target, "");
    }

    /// Adds a hyperlink, which is outside the package.
    pub(super) fn add_link(&mut self, (number, target): Link) {
        self.push(&link_id(number), "hyperlink", target, " TargetMode=\"External\"");
    }

    pub(super) fn xml(&self) -> String {
        if self.0.is_empty() {
            return EMPTY_RELATIONSHIPS.to_owned();
        }
        let start = EMPTY_RELATIONSHIPS.strip_suffix("/>").unwrap_or(EMPTY_RELATIONSHIPS);
        [start, ">", &self.0, "</Relationships>"].concat()
    }
}

/// What follows `rId` in the identifier of the `n`th hyperlink: 21 characters, as the random ones of the library.
pub(super) fn link_id(n: usize) -> String {
    format!("lettera-link-{n:08}")
}

/// The name of a list in the placeholders of the library: 0 is the bullets, `n` the `n`th ordered list.
pub(super) fn list_key(list: usize) -> String {
    match list {
        0 => "bullets-0".to_owned(),
        n => format!("ordered-{n}-0"),
    }
}

/// The number of the `index`th list that a paragraph uses; 1 is the default one of the library.
pub(super) fn list_number(index: usize) -> usize {
    index + 2
}

/// `document.xml` around the blocks of the body.
pub(super) fn document(options: &ExportOptions, body: &str, footer: Option<usize>) -> String {
    let margin = margin_twips(options.margins);
    let reference = footer.map_or_else(String::new, |id| {
        format!("<w:footerReference w:type=\"default\" r:id=\"rId{id}\"/>")
    });
    let section = format!(
        "<w:sectPr>{reference}<w:pgSz w:w=\"{A4_WIDTH_TWIPS}\" w:h=\"{A4_HEIGHT_TWIPS}\" w:orient=\"portrait\"/>\
         <w:pgMar w:top=\"{margin}\" w:right=\"{margin}\" w:bottom=\"{margin}\" w:left=\"{margin}\" \
         w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/><w:pgNumType/><w:docGrid w:linePitch=\"360\"/></w:sectPr>"
    );
    [include_str!("fixed/document-head.xml"), body, &section, "</w:body></w:document>"].concat()
}

pub(super) fn footer(position: PageNumbers) -> String {
    let align = match position {
        PageNumbers::BottomRight => "right",
        PageNumbers::BottomCenter => "center",
    };
    format!(
        "{}<w:p><w:pPr><w:jc w:val=\"{align}\"/></w:pPr><w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
         <w:r><w:instrText xml:space=\"preserve\">PAGE</w:instrText></w:r>\
         <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r><w:r><w:fldChar w:fldCharType=\"end\"/></w:r></w:p></w:ftr>",
        include_str!("fixed/footer-head.xml")
    )
}

pub(super) fn styles(options: &ExportOptions) -> Result<String, Error> {
    let preset = options.style.preset();
    let body_size = math_round(options.font_size() * 2.0);
    let mut out = String::from(include_str!("fixed/styles-head.xml"));

    out.push_str("<w:docDefaults><w:rPrDefault>");
    let run = RunProps {
        font: Some(options.body_font()),
        size: Some(body_size),
        language: options.language.map(|l| l.tag()),
        ..RunProps::default()
    };
    run_props(&mut out, &run)?;
    let line = js::number_to_string(math_round(240.0 * line_height_factor(options.line_spacing)));
    out.extend([
        "</w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after=\"120\" w:line=\"",
        &line,
        "\" w:lineRule=\"auto\"/></w:pPr></w:pPrDefault></w:docDefaults>",
    ]);
    out.push_str(include_str!("fixed/styles-normal.xml"));

    let spacing = [(360, 160), (280, 120), (220, 100), (180, 80), (160, 80), (160, 80)];
    for (level, (size, (before, after))) in (1..).zip(HEADING_SIZES_PT.iter().zip(spacing)) {
        out.push_str(&format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"Heading{level}\"><w:name w:val=\"Heading {level}\"/>\
             <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:qFormat/><w:pPr><w:keepNext/>\
             <w:spacing w:after=\"{after}\" w:before=\"{before}\"/></w:pPr>"
        ));
        let run = RunProps {
            font: Some(preset.heading_font),
            color: Some(preset.heading_color.into()),
            bold: Some(level != 6),
            italics: (level >= 5).then_some(true),
            size: Some(f64::from(size * 2)),
            ..RunProps::default()
        };
        run_props(&mut out, &run)?;
        out.push_str("</w:style>");
    }
    out.push_str(include_str!("fixed/styles-lists.xml"));
    // The styles of a table of contents indent each level by the size of the body text, as Word does.
    let step = body_size * 10.0;
    for level in 1..=9u8 {
        out.push_str(&format!(
            "<w:style w:type=\"paragraph\" w:styleId=\"TOC{level}\"><w:name w:val=\"toc {level}\"/>\
             <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:uiPriority w:val=\"39\"/><w:semiHidden/>\
             <w:unhideWhenUsed/><w:pPr><w:spacing w:after=\"100\"/>"
        ));
        if level > 1 {
            let left = decimal(f64::from(level - 1) * step, "fontSizePt")?;
            out.extend(["<w:ind w:left=\"", &left, "\"/>"]);
        }
        out.push_str("</w:pPr></w:style>");
    }
    out.push_str(include_str!("fixed/styles-notes.xml"));

    out.push_str(
        "<w:style w:type=\"paragraph\" w:styleId=\"Caption\"><w:name w:val=\"Caption\"/>\
         <w:basedOn w:val=\"Normal\"/><w:next w:val=\"Normal\"/><w:pPr><w:spacing w:after=\"200\" w:before=\"60\"/>\
         <w:jc w:val=\"center\"/></w:pPr>",
    );
    let caption = RunProps {
        italics: Some(true),
        color: Some("555555".into()),
        size: Some(math_max(16.0, body_size - 4.0)),
        ..RunProps::default()
    };
    run_props(&mut out, &caption)?;
    out.push_str("</w:style></w:styles>");
    Ok(out)
}

/// One definition of nine levels: `level` gives format and text of each.
fn abstract_numbering(
    out: &mut String,
    id: usize,
    start: &str,
    level: impl Fn(usize) -> (&'static str, String),
) {
    out.push_str(&format!(
        "<w:abstractNum w:abstractNumId=\"{id}\" w15:restartNumberingAfterBreak=\"0\">\
         <w:multiLevelType w:val=\"hybridMultilevel\"/>"
    ));
    for i in 0..=MAX_LIST_LEVEL {
        let (format, text) = level(i);
        let left = LIST_STEP as usize * (i + 1) + LIST_STEP as usize;
        out.push_str(&format!(
            "<w:lvl w:ilvl=\"{i}\" w:tentative=\"1\"><w:start w:val=\"{start}\"/><w:numFmt w:val=\"{format}\"/>\
             <w:lvlText w:val=\"{text}\"/><w:lvlJc w:val=\"left\"/><w:pPr><w:ind w:left=\"{left}\" \
             w:hanging=\"{LIST_STEP}\"/></w:pPr></w:lvl>"
        ));
    }
    out.push_str("</w:abstractNum>");
}

/// `numbering.xml`: the default definition of the library (1), the bullets (2), one definition per ordered
/// list, each restarting at its own `start`, then one instance for each definition that a paragraph uses.
pub(super) fn numbering(ordered: &[f64], numbered: &[usize]) -> Result<String, Error> {
    const FORMATS: [&str; 3] = ["decimal", "lowerLetter", "lowerRoman"];
    let starts = ordered.iter().map(|&s| decimal(s, "start")).collect::<Result<Vec<_>, _>>()?;
    let mut out = String::from(include_str!("fixed/numbering-head.xml"));
    abstract_numbering(&mut out, 2, "1", |i| ("bullet", BULLETS[i % BULLETS.len()].to_owned()));
    for (i, start) in starts.iter().enumerate() {
        abstract_numbering(&mut out, i + 3, start, |l| (FORMATS[l % FORMATS.len()], format!("%{}.", l + 1)));
    }
    out.push_str(include_str!("fixed/numbering-default-num.xml"));
    for (i, &list) in numbered.iter().enumerate() {
        let start = list.checked_sub(1).and_then(|n| starts.get(n)).map_or("1", String::as_str);
        out.push_str(&format!("<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"{}\"/>", list_number(i), list + 2));
        for level in 0..=MAX_LIST_LEVEL {
            out.push_str(&format!(
                "<w:lvlOverride w:ilvl=\"{level}\"><w:startOverride w:val=\"{start}\"/></w:lvlOverride>"
            ));
        }
        out.push_str("</w:num>");
    }
    out.push_str("</w:numbering>");
    Ok(out)
}

pub(super) fn core(options: &ExportOptions) -> String {
    let mut out = String::from(include_str!("fixed/core-head.xml"));
    let mut element = |tag: &str, text: &str| {
        if !text.is_empty() {
            out.extend(["<", tag, ">", &esc(text), "</", tag, ">"]);
        }
    };
    element("dc:title", &options.title);
    element("dc:creator", &options.author);
    element("cp:lastModifiedBy", &options.author);
    element("cp:revision", "1");
    let created = format!("{}.000Z", options.created);
    for tag in ["dcterms:created", "dcterms:modified"] {
        out.extend(["<", tag, " xsi:type=\"dcterms:W3CDTF\">", &esc(&created), "</", tag, ">"]);
    }
    out.push_str("</cp:coreProperties>");
    out
}

pub(super) fn content_types(footer: bool) -> String {
    let footer = if footer {
        "<Override ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml\" \
         PartName=\"/word/footer1.xml\"/>"
    } else {
        ""
    };
    [include_str!("fixed/content-types-head.xml"), footer, "</Types>"].concat()
}
