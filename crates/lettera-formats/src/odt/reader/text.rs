//! The content of a paragraph: text with its formatting, links, notes, pictures, formulas.

use std::rc::Rc;

use lettera_model::{Node, Value};

use super::styles::{Delta, DRAW, MATHML, OFFICE, SVG, TEXT, XLINK};
use super::{is_paragraph, left_out, Walker, MAX_DEPTH};
use crate::import::inline::{clean_text, inlines_are_empty, Inline};
use crate::import::package::{parse_xml, Child, Element, Part};
use crate::import::{picture_extension, Import};

/// The content of a paragraph being read.
pub(super) struct Content<'x> {
    pub(super) out: Vec<Inline>,
    /// Text boxes and shapes anchored here: their blocks come after the paragraph.
    pub(super) boxes: Vec<Element<'x>>,
    /// Another white space would add nothing: ODF makes one space of a run of them, and none at the start.
    space: bool,
}

impl Content<'_> {
    pub(super) fn new() -> Self {
        Content { out: Vec::new(), boxes: Vec::new(), space: true }
    }

    fn text(&mut self, text: &str, delta: Delta, href: Option<&Rc<str>>, import: &mut Import) {
        if delta.hidden() {
            return;
        }
        let mut out = String::with_capacity(text.len());
        for c in clean_text(text).chars() {
            if c == ' ' || c == '\t' {
                if !self.space {
                    out.push(' ');
                }
                self.space = true;
            } else {
                out.push(c);
                self.space = false;
            }
        }
        import.text(&mut self.out, &out, delta.style(), href);
    }
}

/// The text under an element, a piece for each paragraph, with no formatting. It does not recurse.
pub(super) fn flat(element: Element) -> Vec<Vec<Inline>> {
    enum Step<'x> {
        Visit(Child<'x>),
        EndParagraph,
    }
    let mut pieces: Vec<Vec<Inline>> = vec![Vec::new()];
    let mut stack = vec![Step::Visit(Child::Element(element))];
    let new_piece = |pieces: &mut Vec<Vec<Inline>>| {
        if pieces.last().is_some_and(|p| !p.is_empty()) {
            pieces.push(Vec::new());
        }
    };
    while let Some(step) = stack.pop() {
        match step {
            Step::EndParagraph => new_piece(&mut pieces),
            Step::Visit(Child::Text(t)) => {
                if let Some(piece) = pieces.last_mut() {
                    piece.push(Inline::plain(&clean_text(t)));
                }
            }
            Step::Visit(Child::Element(e)) if left_out(e) => {}
            Step::Visit(Child::Element(e)) => {
                if is_paragraph(e) {
                    new_piece(&mut pieces);
                    stack.push(Step::EndParagraph);
                } else if e.ns() == TEXT && matches!(e.local(), "s" | "tab" | "line-break") {
                    if let Some(piece) = pieces.last_mut() {
                        piece.push(Inline::plain(" "));
                    }
                }
                stack.extend(e.children().rev().map(Step::Visit));
            }
        }
    }
    // The indentation of the file is not text.
    pieces.retain(|p| !inlines_are_empty(p));
    pieces
}

impl<'x> Walker<'x, '_> {
    /// The content of a paragraph whose style says `base`.
    pub(super) fn content(&mut self, element: Element<'x>, base: Delta) -> Content<'x> {
        let mut content = Content::new();
        self.inlines(element, base, None, &mut content);
        content
    }

    /// The content of an element that is in a paragraph.
    fn inlines(&mut self, element: Element<'x>, delta: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        for child in element.children() {
            match child {
                Child::Text(t) => content.text(t, delta, href, &mut self.import),
                Child::Element(e) => self.inline(e, delta, href, content),
            }
        }
    }

    /// Only chooses who reads the element, to take little stack at each level.
    fn inline(&mut self, e: Element<'x>, delta: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        if left_out(e) {
            return;
        }
        if self.depth >= MAX_DEPTH {
            return self.flat_inlines(e, content);
        }
        self.depth += 1;
        match (e.ns(), e.local()) {
            (TEXT, "span") => {
                let delta = delta.with(self.styles.text(e.attr(TEXT, "style-name")));
                self.inlines(e, delta, href, content);
            }
            (TEXT, "a") => self.link(e, delta, content),
            (TEXT, "s" | "tab" | "line-break") => self.blank(e, delta, href, content),
            (TEXT, "note") => {
                if !delta.hidden() {
                    self.note(e, content);
                }
            }
            (DRAW, "a") => self.inlines(e, delta, href, content),
            (DRAW, _) => {
                if !delta.hidden() {
                    self.frame(e, content);
                }
            }
            _ => self.inlines(e, delta, href, content),
        }
        self.depth -= 1;
    }

    #[inline(never)]
    fn flat_inlines(&mut self, element: Element<'x>, content: &mut Content<'x>) {
        for piece in self.flat_text(element) {
            content.out.extend(piece);
        }
    }

    /// A link to a bookmark of the file is only its text.
    #[inline(never)]
    fn link(&mut self, element: Element<'x>, delta: Delta, content: &mut Content<'x>) {
        let address = element.attr(XLINK, "href").map(str::trim).filter(|h| !h.is_empty() && !h.starts_with('#'));
        let href = address.and_then(|h| self.import.losses.link(h));
        self.inlines(element, delta, href.as_ref(), content);
    }

    /// `text:s`, `text:tab` (a space, as in the other formats) and `text:line-break`.
    #[inline(never)]
    fn blank(&mut self, element: Element<'x>, delta: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        if delta.hidden() {
            return;
        }
        if element.local() == "line-break" {
            content.out.push(Inline::LineBreak);
        } else {
            let asked = element.attr(TEXT, "c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
            let extra = asked.saturating_sub(1).min(1000).min(self.spaces_left);
            self.spaces_left -= extra;
            let count = if element.local() == "s" && asked > 0 { 1 + extra } else { usize::from(asked > 0) };
            self.import.text(&mut content.out, &" ".repeat(count), delta.style(), href);
        }
        // Written as elements so that they stay: what follows does not merge with them.
        content.space = false;
    }

    /// A footnote or an endnote: the paragraphs of its body, one to a line.
    #[inline(never)]
    fn note(&mut self, element: Element<'x>, content: &mut Content<'x>) {
        // A note cannot have notes.
        if self.in_note {
            return;
        }
        let Some(body) = element.find(TEXT, "note-body") else { return };
        self.in_note = true;
        let mut note = Vec::new();
        let mut stack = vec![body];
        while let Some(e) = stack.pop() {
            if is_paragraph(e) {
                let base = self.styles.paragraph(e.attr(TEXT, "style-name")).text;
                let paragraph = self.content(e, base);
                if !inlines_are_empty(&paragraph.out) {
                    if !note.is_empty() {
                        note.push(Inline::LineBreak);
                    }
                    note.extend(paragraph.out);
                }
                stack.extend(paragraph.boxes.into_iter().rev());
            } else {
                stack.extend(e.elements().rev().filter(|&c| !left_out(c)));
            }
        }
        self.in_note = false;
        if !inlines_are_empty(&note) {
            let number = self.import.note(note);
            content.out.push(Inline::NoteRef(number));
            content.space = false;
        }
    }

    /// A frame (a picture, a formula, a text box), a shape or a group of them.
    #[inline(never)]
    pub(super) fn frame(&mut self, element: Element<'x>, content: &mut Content<'x>) {
        match element.local() {
            "frame" => {
                if let Some(formula) = element.find(DRAW, "object").and_then(|o| self.formula(o)) {
                    self.import.losses.equations = true;
                    content.text(&formula, Delta::default(), None, &mut self.import);
                    return;
                }
                content.boxes.extend(element.elements().filter(|e| e.is(DRAW, "text-box")));
                self.picture(element, content);
            }
            // A group, or a link around a frame.
            "g" | "a" => {
                if self.depth >= MAX_DEPTH {
                    return self.flat_inlines(element, content);
                }
                self.depth += 1;
                for child in element.elements().filter(|e| e.ns() == DRAW) {
                    self.frame(child, content);
                }
                self.depth -= 1;
            }
            _ => {
                // A shape may have text.
                content.boxes.extend(element.elements().filter(|e| e.ns() == TEXT));
            }
        }
    }

    /// The picture of a frame: the first of its images in a format that the document can have (LibreOffice
    /// writes an SVG with a PNG after it).
    fn picture(&mut self, frame: Element<'x>, content: &mut Content<'x>) {
        let images = || frame.elements().filter(|e| e.is(DRAW, "image"));
        if images().next().is_none() {
            return;
        }
        if self.in_note {
            content.out.push(Import::note_picture());
            return;
        }
        let described = |name| frame.find(SVG, name).map(|e| clean_text(&e.text())).filter(|t| !t.trim().is_empty());
        let alt = described("title").or_else(|| described("desc")).unwrap_or_default();
        for image in images() {
            let href = image.attr(XLINK, "href").unwrap_or("");
            let href = href.strip_prefix("./").unwrap_or(href);
            let node = match self.pictures.get(href) {
                Some(known) => known.clone(),
                None => {
                    let node = self.new_picture(image, href);
                    if !href.is_empty() {
                        self.pictures.insert(href, node.clone());
                    }
                    node
                }
            };
            if let Some(mut node) = node {
                node.attrs.insert("alt", Value::String(alt.trim().to_owned()));
                content.out.push(Inline::Image(node));
                return;
            }
        }
        self.import.losses.picture_left_out();
    }

    /// The `image` node of a `draw:image` not read before, if the document can have its format.
    fn new_picture(&mut self, image: Element<'x>, href: &str) -> Option<Node> {
        let data = match image.find(OFFICE, "binary-data") {
            Some(binary) => base64(&binary.text()),
            None => self.linked(href),
        }?;
        // Not counted as left out: the frame may have another one.
        picture_extension(&data)?;
        match self.import.picture(data, "") {
            Some(Inline::Image(node)) => Some(node),
            _ => None,
        }
    }

    /// The bytes of a file of the package. An address outside of it is not followed.
    fn linked(&mut self, href: &str) -> Option<Vec<u8>> {
        if href.is_empty() || href.starts_with('/') || href.contains(':') || href.split('/').any(|p| p == "..") {
            return None;
        }
        match self.package.part(href) {
            Part::Data(data, whole) => {
                self.import.losses.damaged |= !whole;
                Some(data)
            }
            Part::Missing => {
                self.import.losses.damaged = true;
                None
            }
            Part::Encrypted => None,
        }
    }

    /// The text of an embedded formula, or `None` for another kind of object.
    fn formula(&mut self, object: Element<'x>) -> Option<String> {
        if let Some(math) = object.descendants().find(|e| e.is(MATHML, "math")) {
            return math_text(math);
        }
        let href = object.attr(XLINK, "href")?;
        let href = href.strip_prefix("./").unwrap_or(href).trim_end_matches('/');
        if let Some(known) = self.formulas.get(href) {
            // Shown again, it is a copy as those of a cell are.
            let known = known.clone()?;
            return Some(if self.copies(1, 1 + known.len() / 64) == 1 { known } else { String::new() });
        }
        let text = self.linked_object(&format!("{href}/content.xml")).and_then(|data| {
            let (xml, _) = parse_xml(&data);
            let math = xml.root().descendants().find(|e| e.is(MATHML, "math"))?;
            math_text(math)
        });
        self.formulas.insert(href, text.clone());
        text
    }

    /// Like `linked`, but an object that is not there is not a damage: it can have only a picture.
    fn linked_object(&mut self, path: &str) -> Option<Vec<u8>> {
        let damaged = self.import.losses.damaged;
        let data = self.linked(path);
        if data.is_none() {
            self.import.losses.damaged = damaged;
        }
        data
    }
}

/// The source that the formula was written from, if it is kept beside it (LibreOffice does), or else the
/// text of its symbols.
fn math_text(math: Element) -> Option<String> {
    let annotation = math.descendants().find(|e| e.is(MATHML, "annotation")).map(Element::text);
    let text = annotation.filter(|a| !a.trim().is_empty()).unwrap_or_else(|| math.text());
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    (!text.is_empty()).then_some(text)
}

/// `office:binary-data`, or `None` if it is not base64.
fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0u32);
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' => break,
            b if b.is_ascii_whitespace() => continue,
            _ => return None,
        };
        bits = (bits << 6) | u32::from(value);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
            bits &= (1 << count) - 1;
        }
    }
    (!out.is_empty()).then_some(out)
}
