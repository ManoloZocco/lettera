//! The walk over the document: the body of `document.xml` and the notes, with what they ask of the other parts.
//!
//! Everything is written in one pass, in the order in which the library formats it, which is what numbers the
//! lists, the hyperlinks, the pictures and the drawings.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};

use lettera_model::{MarkType, Node, NodeType, Value};

use crate::export::{
    callout_color, content_width_twips, footnote_paragraphs, heading_level, image_display_size, image_of,
    image_placeholder, is_object_member, link_target, list_kind, orphan_note_label, parse_css_color, reference_label,
    task_checkbox, text_align, text_of, twips_to_px, variable_key, Align, ExportImage, ExportOptions, FootnotePlan, ListKind,
    StylePreset,
};
use crate::js::{self, math_max, math_round};

use super::parts::{link_id, list_key};
use super::xml::{
    close, esc, para_props, run, run_props, Border, LeftLine, ParaProps, RunProps, RunText, Spacing, LIST_STEP,
};
use super::Error;

/// Word supports nine list levels (0-8).
pub(super) const MAX_LIST_LEVEL: usize = 8;
const QUOTE_INDENT: f64 = 567.0;
const LINK_COLOR: &str = "0563C1";
/// The longest fragment of an address that becomes an anchor of the hyperlink.
const MAX_ANCHOR_LENGTH: usize = 255;
/// The largest size of a drawing that Word opens, in EMUs.
const MAX_EXTENT: f64 = 2_147_483_647.0;
const EMUS_PER_PIXEL: f64 = 9525.0;
const HEADINGS: [&str; 6] = ["Heading1", "Heading2", "Heading3", "Heading4", "Heading5", "Heading6"];

/// What the surrounding blocks decide for a block.
#[derive(Debug, Clone, Copy)]
pub(super) struct Env<'e> {
    /// Left indent inherited from quotes, callouts and list items, in twips.
    pub(super) indent: f64,
    /// The level of the list around the block, if it is in one.
    pub(super) list_level: Option<usize>,
    pub(super) border: Option<LeftLine<'e>>,
    pub(super) fill: Option<&'static str>,
    pub(super) bold: bool,
    /// Width available to tables and pictures, in twips.
    pub(super) width: f64,
}

/// The last block written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Last {
    Table,
    /// A paragraph, with its alignment.
    Paragraph(Option<&'static str>),
}

/// An external hyperlink: the number that names it and its target.
pub(super) type Link<'a> = (usize, &'a str);

/// A footnote and the hyperlinks in it.
#[derive(Debug)]
pub(super) struct Note<'a> {
    pub(super) xml: String,
    pub(super) links: Vec<Link<'a>>,
}

/// What the walk gives to the package.
pub(super) struct Written<'a> {
    /// The blocks of the body.
    pub(super) body: String,
    pub(super) links: Vec<Link<'a>>,
    /// In the order of their numbers; the one without a number, if any, is last.
    pub(super) notes: Vec<Note<'a>>,
    /// `start` of each ordered list, in the order in which they are met.
    pub(super) ordered: Vec<f64>,
    /// The lists that have a numbered paragraph, in the order of the first: 0 for the bullets, `n` for the
    /// `n`th ordered list.
    pub(super) numbered: Vec<usize>,
    /// The pictures, once each, in the order of first use.
    pub(super) pictures: Vec<&'a ExportImage>,
}

pub(super) struct Writer<'a> {
    pub(super) options: &'a ExportOptions,
    preset: StylePreset,
    footnotes: FootnotePlan<'a>,
    notes: BTreeMap<usize, Note<'a>>,
    unnumbered: Option<Note<'a>>,
    pub(super) out: String,
    links: Vec<Link<'a>>,
    link_count: usize,
    ordered: Vec<f64>,
    numbered: Vec<usize>,
    numbered_set: HashSet<usize>,
    pictures: Vec<&'a ExportImage>,
    /// The number of a picture by its bytes and type, and by where it is, which spares reading the bytes again.
    picture_ids: HashMap<(&'a [u8], &'static str), usize>,
    picture_places: HashMap<*const ExportImage, usize>,
    drawing_count: usize,
    pub(super) pending_break: bool,
    /// Whether the first block written since this was last cleared is a table.
    pub(super) first_is_table: Option<bool>,
    pub(super) last: Option<Last>,
    mono_size: f64,
}

pub(super) fn write<'a>(doc: &'a Node, options: &'a ExportOptions) -> Result<Written<'a>, Error> {
    let mut w = Writer {
        options,
        preset: options.style.preset(),
        footnotes: FootnotePlan::new(doc),
        notes: BTreeMap::new(),
        unnumbered: None,
        out: String::new(),
        links: Vec::new(),
        link_count: 0,
        ordered: Vec::new(),
        numbered: Vec::new(),
        numbered_set: HashSet::new(),
        pictures: Vec::new(),
        picture_ids: HashMap::new(),
        picture_places: HashMap::new(),
        drawing_count: 0,
        pending_break: false,
        first_is_table: None,
        last: None,
        mono_size: math_round(options.font_size() * 2.0 * 0.9),
    };
    let width = f64::from(content_width_twips(options.margins));
    let env = Env { indent: 0.0, list_level: None, border: None, fill: None, bold: false, width };
    w.blocks(&doc.content, &env)?;
    if w.out.is_empty() {
        w.out.push_str("<w:p/>");
    }
    let mut notes: Vec<Note> = w.notes.into_values().collect();
    notes.extend(w.unnumbered);
    Ok(Written {
        body: w.out,
        links: w.links,
        notes,
        ordered: w.ordered,
        numbered: w.numbered,
        pictures: w.pictures,
    })
}

fn align(value: Option<&Value>) -> Option<&'static str> {
    text_align(value).map(|a| match a {
        Align::Center => "center",
        Align::Right => "right",
        Align::Justify => "both",
    })
}

/// What every block of the body inherits from those around it.
fn block_props<'e>(env: &Env<'e>) -> ParaProps<'e> {
    ParaProps {
        indent_left: (env.indent != 0.0).then_some(env.indent),
        border: env.border.map(Border::Left),
        fill: env.fill,
        ..ParaProps::default()
    }
}

/// The text of an attribute that is not empty, or of any other value that the TypeScript takes as true.
fn truthy<'n>(node: &'n Node, name: &str) -> Option<&'n Value> {
    node.attrs.get(name).filter(|v| js::is_truthy(v))
}

impl<'a> Writer<'a> {
    // ── Paragraphs ────────────────────────────────────────

    /// Opens a paragraph of the body, which takes a pending page break. Returns what `close_para` needs.
    pub(super) fn open_para(&mut self, mut props: ParaProps) -> Result<usize, Error> {
        if self.pending_break {
            props.page_break = true;
            self.pending_break = false;
        }
        self.first_is_table.get_or_insert(false);
        self.last = Some(Last::Paragraph(props.align));
        self.out.push_str("<w:p>");
        let empty = self.out.len();
        para_props(&mut self.out, &props)?;
        Ok(empty)
    }

    pub(super) fn close_para(&mut self, empty: usize) {
        close(&mut self.out, empty, "w:p");
    }

    // ── Blocks ────────────────────────────────────────────

    pub(super) fn blocks(&mut self, nodes: &'a [Node], env: &Env) -> Result<(), Error> {
        let mut after_table = false;
        for node in nodes {
            let outer = self.first_is_table.take();
            let start = self.out.len();
            self.block(node, env)?;
            if let Some(table) = self.first_is_table {
                // Two tables in a row would fuse into one in Word: keep a thin paragraph between.
                if after_table && table {
                    self.separate(start)?;
                }
                after_table = self.last == Some(Last::Table);
            }
            self.first_is_table = outer.or(self.first_is_table);
        }
        Ok(())
    }

    fn separate(&mut self, at: usize) -> Result<(), Error> {
        let mut thin = String::from("<w:p>");
        para_props(&mut thin, &ParaProps { spacing: Some(Spacing::Thin), ..ParaProps::default() })?;
        thin.push_str("</w:p>");
        self.out.insert_str(at, &thin);
        Ok(())
    }

    /// Only chooses who writes the block. Nested blocks come back here at every level, and the variables of
    /// all the arms would take stack at each of them: what needs any is in a function of its own.
    fn block(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        match &node.kind {
            NodeType::Paragraph => self.paragraph(&node.content, align(node.attrs.get("textAlign")), env),
            NodeType::Heading => self.heading(node, env),
            NodeType::BulletList | NodeType::OrderedList | NodeType::TaskList => self.list(node, env),
            NodeType::Blockquote => self.quote(node, env),
            NodeType::Callout => self.callout(node, env),
            NodeType::CodeBlock | NodeType::MermaidDiagram | NodeType::MathBlock => self.code(node, env),
            NodeType::Table => self.table(node, env),
            NodeType::Image => self.image(node, env),
            NodeType::HorizontalRule => self.rule(env),
            NodeType::FootnoteContent => self.loose_note(node, env),
            NodeType::LayoutRow | NodeType::LayoutColumn => self.blocks(&node.content, env),
            NodeType::Other(name) if name == "pageBreak" => {
                self.pending_break = true;
                Ok(())
            }
            _ => {
                if node.content.iter().any(|c| matches!(c.kind, NodeType::Text | NodeType::HardBreak)) {
                    self.paragraph(&node.content, None, env)
                } else {
                    self.blocks(&node.content, env)
                }
            }
        }
    }

    #[inline(never)]
    fn paragraph(&mut self, nodes: &'a [Node], align: Option<&'static str>, env: &Env) -> Result<(), Error> {
        let empty = self.open_para(ParaProps { align, ..block_props(env) })?;
        self.inline(nodes, env, false)?;
        self.close_para(empty);
        Ok(())
    }

    #[inline(never)]
    fn heading(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let level = heading_level(node);
        // A fractional level names no style.
        let style = HEADINGS.iter().zip(1..).find(|(_, n)| f64::from(*n) == level).map(|(style, _)| *style);
        let align = align(node.attrs.get("textAlign"));
        let empty = self.open_para(ParaProps { style, align, ..block_props(env) })?;
        self.inline(&node.content, env, false)?;
        self.close_para(empty);
        Ok(())
    }

    #[inline(never)]
    fn quote(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        self.framed(node, env, LeftLine { color: "999999", size: 6 }, env.fill)
    }

    #[inline(never)]
    fn callout(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let color = callout_color(node.attrs.get("type"));
        self.framed(node, env, LeftLine { color: &color, size: 18 }, Some("F8F8F8"))
    }

    /// The blocks of a quotation or a callout, with a line at their left.
    fn framed(&mut self, node: &'a Node, env: &Env, line: LeftLine, fill: Option<&'static str>) -> Result<(), Error> {
        let (indent, width) = (env.indent + QUOTE_INDENT, env.width - QUOTE_INDENT);
        self.blocks(&node.content, &Env { indent, width, border: Some(line), fill, ..*env })
    }

    /// The formatting of code.
    fn mono(&self) -> RunProps<'a> {
        RunProps { font: Some(self.preset.mono_font), size: Some(self.mono_size), ..RunProps::default() }
    }

    #[inline(never)]
    fn code(&mut self, node: &Node, env: &Env) -> Result<(), Error> {
        let props = ParaProps { fill: Some("F5F5F5"), spacing: Some(Spacing::Single), ..block_props(env) };
        let empty = self.open_para(props)?;
        let text = text_of(node);
        let mono = self.mono();
        for (i, line) in text.strip_suffix('\n').unwrap_or(&text).split('\n').enumerate() {
            run(&mut self.out, &mono, i > 0, RunText::Text(&line.replace('\t', "    ")))?;
        }
        self.close_para(empty);
        Ok(())
    }

    #[inline(never)]
    fn rule(&mut self, env: &Env) -> Result<(), Error> {
        let empty = self.open_para(ParaProps { border: Some(Border::Bottom), ..block_props(env) })?;
        self.close_para(empty);
        Ok(())
    }

    /// A note that nothing references stays in the body, with its number in front.
    #[inline(never)]
    fn loose_note(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        // Referenced notes already live at their reference.
        if self.footnotes.is_referenced(node) {
            return Ok(());
        }
        for (i, inline) in footnote_paragraphs(node).into_iter().enumerate() {
            let empty = self.open_para(ParaProps::default())?;
            if i == 0 {
                let superscript = RunProps { superscript: true, ..RunProps::default() };
                run(&mut self.out, &superscript, false, RunText::Text(&orphan_note_label(node)))?;
            }
            self.inline(inline, env, false)?;
            self.close_para(empty);
        }
        Ok(())
    }

    #[inline(never)]
    fn list(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let level = env.list_level.map_or(0, |l| l + 1).min(MAX_LIST_LEVEL);
        let mut list = 0;
        if node.kind == NodeType::OrderedList {
            let start = js::to_number(node.attrs.get("start"));
            let start = if start == 0.0 || start.is_nan() { 1.0 } else { start };
            self.ordered.push(math_max(1.0, start));
            list = self.ordered.len();
        }
        for item in &node.content {
            let mut first = true;
            for child in &item.content {
                if child.kind == NodeType::Paragraph && first {
                    let task = (list_kind(node) == Some(ListKind::Task))
                        .then(|| task_checkbox(item));
                    self.item_paragraph(child, env, level, list, task)?;
                } else if list_kind(child).is_some() {
                    self.list(child, &Env { list_level: Some(level), ..*env })?;
                } else {
                    self.item_block(child, env, level)?;
                }
                first = false;
            }
        }
        Ok(())
    }

    /// Where the text of an item starts, so that continuation paragraphs line up.
    fn text_indent(env: &Env, level: usize) -> f64 {
        env.indent + f64::from(LIST_STEP) * (level + 1) as f64 + f64::from(LIST_STEP)
    }

    #[inline(never)]
    fn item_block(&mut self, node: &'a Node, env: &Env, level: usize) -> Result<(), Error> {
        let indent = Self::text_indent(env, level);
        let inner = Env { indent, list_level: Some(level), width: env.width - indent, ..*env };
        self.block(node, &inner)
    }

    /// The first paragraph of an item: it has the marker of the list, or the checkbox of a task.
    #[inline(never)]
    fn item_paragraph(
        &mut self,
        node: &'a Node,
        env: &Env,
        level: usize,
        list: usize,
        task: Option<&str>,
    ) -> Result<(), Error> {
        let key = list_key(list);
        let mut props = block_props(env);
        props.align = align(node.attrs.get("textAlign"));
        // Explicit, so that lists inside quotes keep the indent of the quote too.
        props.indent_left = Some(Self::text_indent(env, level));
        props.indent_hanging = true;
        if task.is_none() {
            props.style = Some("ListParagraph");
            props.numbering = Some((level, &key));
            if self.numbered_set.insert(list) {
                self.numbered.push(list);
            }
        }
        let empty = self.open_para(props)?;
        if let Some(checkbox) = task {
            run(&mut self.out, &RunProps::default(), false, RunText::Text(checkbox))?;
        }
        self.inline(&node.content, env, false)?;
        self.close_para(empty);
        Ok(())
    }

    // ── Pictures ──────────────────────────────────────────

    #[inline(never)]
    fn image(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let centred = ParaProps { align: Some("center"), ..block_props(env) };
        let Some((_, image)) = image_of(node, self.options) else {
            let empty = self.open_para(centred)?;
            let props = RunProps { italics: Some(true), color: Some("888888".into()), ..RunProps::default() };
            run(&mut self.out, &props, false, RunText::Text(&image_placeholder(node)))?;
            self.close_para(empty);
            return Ok(());
        };
        let caption = truthy(node, "caption");
        let (width, height) = image_display_size(node, image, twips_to_px(env.width));
        let empty = self.open_para(ParaProps { keep_next: Some(caption.is_some()), ..centred })?;
        let picture = self.picture(image);
        self.drawing(picture, truthy(node, "alt").or(caption), width, height)?;
        self.close_para(empty);
        if let Some(caption) = caption {
            let empty = self.open_para(ParaProps { style: Some("Caption"), ..ParaProps::default() })?;
            let text = match caption {
                Value::String(s) => RunText::Text(s),
                _ => RunText::NotText,
            };
            run(&mut self.out, &RunProps::default(), false, text)?;
            self.close_para(empty);
        }
        Ok(())
    }

    /// The number of a picture in the package, where pictures with the same bytes are one file.
    fn picture(&mut self, image: &'a ExportImage) -> usize {
        if let Some(&picture) = self.picture_places.get(&std::ptr::from_ref(image)) {
            return picture;
        }
        let next = self.pictures.len();
        let picture = *self.picture_ids.entry((&image.data, image.kind.extension())).or_insert(next);
        if picture == next {
            self.pictures.push(image);
        }
        self.picture_places.insert(image, picture);
        picture
    }

    /// A run with the picture, of `width` by `height` CSS pixels.
    fn drawing(&mut self, picture: usize, alt: Option<&Value>, width: f64, height: f64) -> Result<(), Error> {
        let (cx, cy) = (math_round(width * EMUS_PER_PIXEL), math_round(height * EMUS_PER_PIXEL));
        if cx > MAX_EXTENT || cy > MAX_EXTENT {
            return Err(Error::ImageTooLarge);
        }
        let (cx, cy) = (js::number_to_string(cx), js::number_to_string(cy));
        self.drawing_count += 1;
        // Whether there is a text is decided before escaping, which can leave nothing of it. A value that is not a
        // string is written without escaping, as the library does.
        let alt: Option<Cow<str>> = alt.map(|v| match v {
            Value::String(s) => esc(s),
            v => js::to_js_string(v).into(),
        });
        let out = &mut self.out;
        out.push_str("<w:r><w:drawing><wp:inline distT=\"0\" distB=\"0\" distL=\"0\" distR=\"0\">");
        out.extend(["<wp:extent cx=\"", &cx, "\" cy=\"", &cy, "\"/>"]);
        out.push_str("<wp:effectExtent t=\"0\" r=\"0\" b=\"0\" l=\"0\"/>");
        out.push_str(&format!("<wp:docPr id=\"{}\" name=\"", self.drawing_count));
        match &alt {
            Some(alt) => out.extend([alt, "\" descr=\"", alt, "\" title=\"", alt]),
            None => out.push_str("image"),
        }
        out.push_str(
            "\"/><wp:cNvGraphicFramePr><a:graphicFrameLocks \
             xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" noChangeAspect=\"1\"/>\
             </wp:cNvGraphicFramePr><a:graphic xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\">\
             <a:graphicData uri=\"http://schemas.openxmlformats.org/drawingml/2006/picture\">\
             <pic:pic xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><pic:nvPicPr>\
             <pic:cNvPr id=\"0\" name=\"\" descr=\"\"/><pic:cNvPicPr><a:picLocks noChangeAspect=\"1\" \
             noChangeArrowheads=\"1\"/></pic:cNvPicPr></pic:nvPicPr><pic:blipFill>",
        );
        // The relationship is known only at the end: a placeholder that no text can contain.
        out.push_str(&format!("<a:blip r:embed=\"rId{{\0{picture}}}\" cstate=\"none\"/>"));
        out.push_str(
            "<a:srcRect/><a:stretch><a:fillRect/></a:stretch></pic:blipFill><pic:spPr bwMode=\"auto\"><a:xfrm>\
             <a:off x=\"0\" y=\"0\"/>",
        );
        out.extend(["<a:ext cx=\"", &cx, "\" cy=\"", &cy, "\"/>"]);
        out.push_str(
            "</a:xfrm><a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></pic:spPr></pic:pic></a:graphicData>\
             </a:graphic></wp:inline></w:drawing></w:r>",
        );
        Ok(())
    }

    // ── Inline ────────────────────────────────────────────

    /// Inline content; neighbours with the same link go in one hyperlink.
    fn inline(&mut self, nodes: &'a [Node], env: &Env, in_note: bool) -> Result<(), Error> {
        let mut link: Option<(&str, usize)> = None;
        for node in nodes {
            let target = link_target(node);
            if let Some((open, empty)) = link {
                if target != Some(open) {
                    close(&mut self.out, empty, "w:hyperlink");
                    link = None;
                }
            }
            if let (Some(target), None) = (target, link) {
                link = Some((target, self.open_link(target)));
            }
            self.inline_node(node, env, in_note)?;
        }
        if let Some((_, empty)) = link {
            close(&mut self.out, empty, "w:hyperlink");
        }
        Ok(())
    }

    /// Opens a hyperlink. A fragment of the address is written apart, as an anchor.
    fn open_link(&mut self, target: &'a str) -> usize {
        let (target, anchor) = match target.split_once('#') {
            Some((base, fragment))
                if !base.is_empty() && !fragment.is_empty() && js::length(fragment) <= MAX_ANCHOR_LENGTH =>
            {
                (base, Some(fragment))
            }
            _ => (target, None),
        };
        self.link_count += 1;
        self.links.push((self.link_count, target));
        self.out.push_str("<w:hyperlink w:history=\"1\"");
        if let Some(anchor) = anchor {
            self.out.extend([" w:anchor=\"", &esc(anchor), "\""]);
        }
        self.out.extend([" r:id=\"rId", &link_id(self.link_count), "\">"]);
        self.out.len()
    }

    fn inline_node(&mut self, node: &'a Node, env: &Env, in_note: bool) -> Result<(), Error> {
        match node.kind {
            NodeType::Text => {
                if let Some(text) = node.text.as_deref().filter(|t| !t.is_empty()) {
                    let props = self.text_props(node, env);
                    run(&mut self.out, &props, false, RunText::Text(text))?;
                }
            }
            NodeType::HardBreak => self.out.push_str("<w:r><w:br/></w:r>"),
            NodeType::Variable => self.variable(node, env)?,
            NodeType::MathInline => {
                let mono = self.mono();
                run(&mut self.out, &mono, false, RunText::Text(&text_of(node)))?;
            }
            NodeType::FootnoteRef => self.footnote_ref(node, env, in_note)?,
            _ => self.inline(&node.content, env, in_note)?,
        }
        Ok(())
    }

    #[inline(never)]
    fn variable(&mut self, node: &Node, env: &Env) -> Result<(), Error> {
        let key = variable_key(node);
        let props = self.text_props(node, env);
        let variables = self.options.variables.as_ref();
        let missing;
        let text = match variables.and_then(|v| v.get(&key)) {
            Some(value) => RunText::Text(value),
            // The TypeScript finds a member of the empty object here, which is not a text.
            None if variables.is_some() && is_object_member(&key) => RunText::NotText,
            None => {
                missing = format!("{{{{{key}}}}}");
                RunText::Text(&missing)
            }
        };
        run(&mut self.out, &props, false, text)
    }

    #[inline(never)]
    fn footnote_ref(&mut self, node: &'a Node, env: &Env, in_note: bool) -> Result<(), Error> {
        let superscript = RunProps { superscript: true, ..RunProps::default() };
        let note = if in_note { None } else { self.footnotes.take(node) };
        let Some(note) = note else {
            return run(&mut self.out, &superscript, false, RunText::Text(&reference_label(node)));
        };
        let number = note.number.map(|n| n.to_string());
        if !note.first {
            return run(&mut self.out, &superscript, false, RunText::Text(number.as_deref().unwrap_or("undefined")));
        }
        let written = self.note(note.content, number.as_deref().unwrap_or("NaN"), env)?;
        match note.number {
            Some(n) => {
                self.notes.insert(n, written);
            }
            // All the notes without a number share one place: the last one stays.
            None => self.unnumbered = Some(written),
        }
        self.out.push_str("<w:r>");
        run_props(&mut self.out, &RunProps { style: Some("FootnoteReference"), ..RunProps::default() })?;
        if let Some(number) = number {
            self.out.extend(["<w:footnoteReference w:id=\"", &number, "\"/>"]);
        }
        self.out.push_str("</w:r>");
        Ok(())
    }

    /// The `w:footnote` of a note, written apart from the body.
    fn note(&mut self, content: &'a Node, id: &str, env: &Env) -> Result<Note<'a>, Error> {
        let body = std::mem::take(&mut self.out);
        let body_links = std::mem::take(&mut self.links);
        let written = self.note_paragraphs(content, id, env);
        let xml = std::mem::replace(&mut self.out, body);
        let links = std::mem::replace(&mut self.links, body_links);
        written.map(|()| Note { xml, links })
    }

    fn note_paragraphs(&mut self, content: &'a Node, id: &str, env: &Env) -> Result<(), Error> {
        self.out.extend(["<w:footnote w:id=\"", id, "\">"]);
        let empty = self.out.len();
        for (i, inline) in footnote_paragraphs(content).into_iter().enumerate() {
            self.out.push_str("<w:p>");
            let start = self.out.len();
            if i == 0 {
                self.out.push_str("<w:r>");
                run_props(&mut self.out, &RunProps { style: Some("FootnoteReference"), ..RunProps::default() })?;
                self.out.push_str("<w:footnoteRef/></w:r>");
            }
            self.inline(inline, env, true)?;
            close(&mut self.out, start, "w:p");
        }
        close(&mut self.out, empty, "w:footnote");
        Ok(())
    }

    fn text_props(&self, node: &Node, env: &Env) -> RunProps<'a> {
        let mut run = RunProps { bold: env.bold.then_some(true), ..RunProps::default() };
        for mark in &node.marks {
            let color = || parse_css_color(mark.attrs.get("color"));
            match mark.kind {
                MarkType::Bold => run.bold = Some(true),
                MarkType::Italic => run.italics = Some(true),
                MarkType::Underline => run.underline = true,
                MarkType::Strike => run.strike = true,
                MarkType::Code => {
                    run.font = Some(self.preset.mono_font);
                    run.size = Some(self.mono_size);
                }
                MarkType::Superscript => run.superscript = true,
                MarkType::Subscript => run.subscript = true,
                MarkType::Highlight => match color() {
                    Some(fill) => run.shading = Some(fill),
                    None => run.highlight = true,
                },
                MarkType::TextStyle => {
                    if let Some(color) = color() {
                        run.color = Some(color.into());
                    }
                }
                MarkType::Link => {
                    run.color = Some(LINK_COLOR.into());
                    run.underline = true;
                }
                _ => {}
            }
        }
        run
    }
}
