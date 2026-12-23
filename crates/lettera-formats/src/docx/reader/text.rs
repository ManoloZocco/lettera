//! The content of a paragraph: runs with their formatting, links, fields, notes, pictures, formulas.

use std::collections::HashSet;
use std::rc::Rc;

use lettera_model::{Node, Value};

use super::names::{attr, branch, child, child_val, is_on, is_word, ns, relationship, Ns};
use super::rels::{percent_decoded, resolve};
use super::styles::Delta;
use super::symbols::symbol;
use super::{mark_of, Walker, BODY, ENDNOTES, FOOTNOTES, MAX_DEPTH};
use crate::import::fields::hyperlink_target;
use crate::import::inline::{clean_text, inlines_are_empty, Inline, Style};
use crate::import::package::{Element, Part};
use crate::import::{picture_extension, Import, MAX_ADDRESS};

/// The longest name of a part that is looked up: every name is kept, and a part can have a very long one that
/// all the targets of its relationships start with.
const MAX_PART_NAME: usize = 4 << 10;

/// The content of a paragraph being read.
#[derive(Default)]
pub(super) struct Content<'x> {
    pub(super) out: Vec<Inline>,
    /// Text boxes anchored here: their blocks come after the paragraph.
    pub(super) boxes: Vec<Element<'x>>,
}

/// A complex field (`w:fldChar`) that is open.
pub(super) struct Field {
    instruction: String,
    /// The instruction is over: what follows is what the field shows.
    separated: bool,
    /// The link of what it shows: its own, or that of the field around it.
    href: Option<Rc<str>>,
}

/// True if nothing of the element is text of the document.
fn left_out(element: Element) -> bool {
    match ns(element) {
        Ns::Word => matches!(element.local(), "del" | "moveFrom" | "delText" | "delInstrText" | "pPr" | "rPr"),
        _ => false,
    }
}

/// The elements to visit under `element`: of the two versions of an `mc:AlternateContent`, only one.
fn shown_children(element: Element) -> impl DoubleEndedIterator<Item = Element> {
    let element = match ns(element) {
        Ns::Compat if element.local() == "AlternateContent" => branch(element),
        _ => Some(element),
    };
    element.into_iter().flat_map(Element::elements)
}

/// Adds to `ignored` the marks of the fields of `part` that have no end: the fields of a text box or of a
/// note are not those of the text around it.
pub(super) fn unclosed_fields(root: Element, part: usize, ignored: &mut HashSet<(usize, u32)>) {
    enum Step<'x> {
        Visit(Element<'x>),
        EndScope,
    }
    let mut scopes: Vec<Vec<(u32, Option<u32>)>> = vec![Vec::new()];
    let mut stack = vec![Step::Visit(root)];
    let mut close = |scope: Vec<(u32, Option<u32>)>| {
        for (begin, separate) in scope {
            ignored.insert((part, begin));
            ignored.extend(separate.map(|id| (part, id)));
        }
    };
    while let Some(step) = stack.pop() {
        match step {
            Step::EndScope => close(scopes.pop().unwrap_or_default()),
            Step::Visit(element) => {
                if is_word(element, "del") || is_word(element, "moveFrom") {
                    continue;
                }
                if ["txbxContent", "footnote", "endnote"].iter().any(|local| is_word(element, local)) {
                    scopes.push(Vec::new());
                    stack.push(Step::EndScope);
                } else if is_word(element, "fldChar") {
                    if let Some(scope) = scopes.last_mut() {
                        match attr(element, "fldCharType") {
                            Some("begin") => scope.push((element.id(), None)),
                            Some("separate") => {
                                if let Some(field) = scope.last_mut() {
                                    field.1 = Some(element.id());
                                }
                            }
                            Some("end") => {
                                scope.pop();
                            }
                            _ => {}
                        }
                    }
                }
                stack.extend(shown_children(element).rev().map(Step::Visit));
            }
        }
    }
    while let Some(scope) = scopes.pop() {
        close(scope);
    }
}

/// The text under an element, a piece for each paragraph, with no formatting. It does not recurse.
pub(super) fn flat(element: Element) -> Vec<Vec<Inline>> {
    let mut pieces: Vec<Vec<Inline>> = vec![Vec::new()];
    let mut stack = vec![element];
    while let Some(element) = stack.pop() {
        if left_out(element) {
            continue;
        }
        let hidden = |run| child(run, "rPr").and_then(|p| child(p, "vanish")).is_some_and(is_on);
        if is_word(element, "r") && hidden(element) {
            continue;
        }
        if is_word(element, "p") {
            pieces.push(Vec::new());
        }
        let text = match (ns(element), element.local()) {
            (Ns::Word | Ns::Math, "t") => Some(clean_text(&element.text()).replace('\t', " ")),
            (Ns::Word, "tab" | "br" | "cr") => Some(" ".to_owned()),
            _ => None,
        };
        match text {
            Some(text) => {
                if let Some(piece) = pieces.last_mut() {
                    piece.push(Inline::plain(&text));
                }
            }
            None => stack.extend(shown_children(element).rev()),
        }
    }
    pieces.retain(|p| !inlines_are_empty(p));
    pieces
}

/// The text of the formulas under an element: that of its symbols.
fn formula_text(element: Element) -> String {
    let mut out = String::new();
    let mut stack = vec![element];
    while let Some(element) = stack.pop() {
        if left_out(element) {
            continue;
        }
        match (ns(element), element.local()) {
            (Ns::Math, "t") => out.push_str(&element.text()),
            (math, local) => {
                if math == Ns::Math && local == "oMath" && !out.is_empty() {
                    out.push(' ');
                }
                stack.extend(shown_children(element).rev());
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The pictures and the text boxes of a `w:drawing`, `w:pict` or `w:object`.
#[derive(Default)]
struct Drawing<'x> {
    pictures: Vec<&'x str>,
    boxes: Vec<Element<'x>>,
    alt: Option<&'x str>,
}

fn drawing_of(element: Element) -> Drawing {
    let mut drawing = Drawing::default();
    let mut stack = vec![element];
    while let Some(element) = stack.pop() {
        let mut alt = None;
        match (ns(element), element.local()) {
            (Ns::Word, "txbxContent") => {
                drawing.boxes.push(element);
                continue;
            }
            (Ns::Anchor, "docPr") => {
                if matches!(element.attr("", "hidden"), Some("1" | "true")) {
                    return Drawing::default();
                }
                // The title before the description, as in the other formats.
                alt = [element.attr("", "title"), element.attr("", "descr")]
                    .into_iter()
                    .flatten()
                    .find(|v| !v.trim().is_empty());
            }
            (Ns::Drawing, "blip") => {
                drawing.pictures.extend(relationship(element, "embed").or_else(|| relationship(element, "link")));
            }
            (Ns::Vml, "shape") => alt = element.attr("", "alt").filter(|v| !v.trim().is_empty()),
            (Ns::Vml, "imagedata") => {
                drawing.pictures.extend(relationship(element, "id"));
                alt = element.attr("urn:schemas-microsoft-com:office:office", "title").filter(|v| !v.trim().is_empty());
            }
            _ => {}
        }
        drawing.alt = drawing.alt.or(alt);
        stack.extend(shown_children(element).rev());
    }
    drawing
}

impl<'x> Walker<'x, '_> {
    /// The runs of a paragraph whose style says `style`.
    pub(super) fn paragraph_content(&mut self, element: Element<'x>, style: Delta, content: &mut Content<'x>) {
        self.inlines(element, style, None, content);
    }

    fn inlines(&mut self, element: Element<'x>, style: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        for child in element.elements() {
            self.inline(child, style, href, content);
        }
    }

    /// Only chooses who reads the element, to take little stack at each level.
    fn inline(&mut self, e: Element<'x>, style: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        if left_out(e) {
            return;
        }
        if self.depth >= MAX_DEPTH {
            return self.flat_inlines(e, content);
        }
        self.depth += 1;
        match (ns(e), e.local()) {
            (Ns::Word, "r") => self.run(e, style, href, content),
            (Ns::Word, "hyperlink") => self.hyperlink(e, style, href, content),
            (Ns::Word, "fldSimple") => self.simple_field(e, style, href, content),
            (Ns::Word, "ins" | "moveTo" | "smartTag" | "customXml" | "bdo" | "dir" | "rubyBase") => {
                self.inlines(e, style, href, content);
            }
            (Ns::Word, "sdt") => self.wrapped(e, "sdtContent", style, href, content),
            (Ns::Word, "ruby") => self.wrapped(e, "rubyBase", style, href, content),
            (Ns::Compat, "AlternateContent") => self.alternate_inlines(e, style, href, content),
            (Ns::Math, "oMath" | "oMathPara") => self.formula(e, style, href, content),
            _ => {}
        }
        self.depth -= 1;
    }

    #[inline(never)]
    fn wrapped(
        &mut self,
        element: Element<'x>,
        local: &str,
        style: Delta,
        href: Option<&Rc<str>>,
        content: &mut Content<'x>,
    ) {
        if let Some(inside) = child(element, local) {
            self.inlines(inside, style, href, content);
        }
    }

    #[inline(never)]
    fn alternate_inlines(
        &mut self,
        element: Element<'x>,
        style: Delta,
        href: Option<&Rc<str>>,
        content: &mut Content<'x>,
    ) {
        if let Some(branch) = branch(element) {
            self.inlines(branch, style, href, content);
        }
    }

    #[inline(never)]
    fn flat_inlines(&mut self, element: Element<'x>, content: &mut Content<'x>) {
        for piece in self.flat_text(element) {
            content.out.extend(piece);
        }
    }

    #[inline(never)]
    fn run(&mut self, element: Element<'x>, style: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        let (direct, name) = child(element, "rPr").map_or((Delta::default(), None), Delta::of);
        let character = self.styles.character(name);
        let delta = Delta::styled(self.styles.defaults, style, character).with(direct);
        self.run_content(element, delta, href, content);
    }

    fn run_content(&mut self, run: Element<'x>, delta: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        for e in run.elements() {
            match (ns(e), e.local()) {
                (Ns::Word, "t") => self.text(&e.text(), delta, href, content),
                (Ns::Word, "tab" | "ptab") => self.text(" ", delta, href, content),
                (Ns::Word, "noBreakHyphen") => self.text("-", delta, href, content),
                // A page or column break is a break all the same.
                (Ns::Word, "br" | "cr") => {
                    if self.shows(delta) {
                        content.out.push(Inline::LineBreak);
                    }
                }
                (Ns::Word, "sym") => self.symbol(e, delta, href, content),
                (Ns::Word, "footnoteReference") => self.cite(FOOTNOTES, e, delta, content),
                (Ns::Word, "endnoteReference") => self.cite(ENDNOTES, e, delta, content),
                (Ns::Word, "drawing" | "pict" | "object") => {
                    if self.shows(delta) {
                        self.drawing(e, content);
                    }
                }
                (Ns::Word, "fldChar") => self.field_mark(e),
                (Ns::Word, "instrText") => {
                    if let Some(field) = self.fields.last_mut().filter(|f| !f.separated) {
                        field.instruction.push_str(&e.text());
                    }
                }
                (Ns::Word, "ruby") => self.inline(e, delta, href, content),
                (Ns::Compat, "AlternateContent") => self.alternate_run(e, delta, href, content),
                _ => {}
            }
        }
    }

    #[inline(never)]
    fn alternate_run(&mut self, element: Element<'x>, delta: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        if self.depth >= MAX_DEPTH {
            return self.flat_inlines(element, content);
        }
        if let Some(branch) = branch(element) {
            self.depth += 1;
            self.run_content(branch, delta, href, content);
            self.depth -= 1;
        }
    }

    /// True if what a run holds is shown: it is not hidden, and no field around it is in its instruction.
    fn shows(&self, delta: Delta) -> bool {
        !delta.hidden() && self.instructions == 0
    }

    fn text(&mut self, text: &str, delta: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        if self.shows(delta) {
            let text = clean_text(text).replace('\t', " ");
            self.push(&text, delta.style(), href, content);
        }
    }

    /// Adds text, with the link of the field that it is in or else of the element around it.
    fn push(&mut self, text: &str, style: Style, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        let field = self.fields.last().and_then(|f| f.href.clone());
        self.import.text(&mut content.out, text, style, field.as_ref().or(href));
    }

    #[inline(never)]
    fn symbol(&mut self, element: Element<'x>, delta: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        let code = attr(element, "char").and_then(|c| u32::from_str_radix(c, 16).ok());
        match code.and_then(|code| symbol(attr(element, "font").unwrap_or(""), code)) {
            Some(c) => self.text(c.encode_utf8(&mut [0; 4]), delta, href, content),
            None => self.import.losses.symbols += usize::from(self.shows(delta)),
        }
    }

    /// A link to a bookmark of the file is only its text.
    #[inline(never)]
    fn hyperlink(&mut self, element: Element<'x>, style: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        let own = relationship(element, "id").and_then(|id| self.external(id));
        let anchor = attr(element, "anchor").filter(|a| !a.is_empty());
        let own = match (own, anchor) {
            (Some(address), Some(anchor)) if address.len() + anchor.len() < MAX_ADDRESS => {
                Some(Rc::from(format!("{address}#{anchor}")))
            }
            (own, _) => own,
        };
        self.inlines(element, style, own.as_ref().or(href), content);
    }

    /// The address that the relationship `id` points to outside the package.
    fn external(&mut self, id: &'x str) -> Option<Rc<str>> {
        if let Some(known) = self.links.get(&(self.part, id)) {
            return known.clone();
        }
        let relationship = self.parts[self.part].relationships.get(id).filter(|r| r.external);
        let target = relationship.map(|r| r.target.trim()).filter(|t| !t.is_empty() && !t.starts_with('#'));
        let address = target.and_then(|t| self.import.losses.link(t));
        self.links.insert((self.part, id), address.clone());
        address
    }

    #[inline(never)]
    fn simple_field(&mut self, element: Element<'x>, style: Delta, href: Option<&Rc<str>>, content: &mut Content<'x>) {
        let target = attr(element, "instr").and_then(hyperlink_target);
        let own = target.and_then(|t| self.import.losses.link(&t));
        self.inlines(element, style, own.as_ref().or(href), content);
    }

    /// The start, the end of the instruction and the end of a complex field.
    #[inline(never)]
    fn field_mark(&mut self, element: Element<'x>) {
        if self.ignored.contains(&(self.part, element.id())) {
            return;
        }
        match attr(element, "fldCharType") {
            Some("begin") => {
                let href = self.fields.last().and_then(|f| f.href.clone());
                self.fields.push(Field { instruction: String::new(), separated: false, href });
                self.instructions += 1;
            }
            Some("separate") => {
                let Some(field) = self.fields.last_mut().filter(|f| !f.separated) else { return };
                field.separated = true;
                self.instructions -= 1;
                // The instruction is read once: a field has one result.
                let target = hyperlink_target(&std::mem::take(&mut field.instruction));
                if let Some(address) = target.and_then(|t| self.import.losses.link(&t)) {
                    field.href = Some(address);
                }
            }
            Some("end") => {
                if let Some(field) = self.fields.pop() {
                    self.instructions -= usize::from(!field.separated);
                }
            }
            _ => {}
        }
    }

    #[inline(never)]
    pub(super) fn formula(
        &mut self,
        element: Element<'x>,
        style: Delta,
        href: Option<&Rc<str>>,
        content: &mut Content<'x>,
    ) {
        let text = formula_text(element);
        if !text.is_empty() && self.instructions == 0 {
            self.import.losses.equations = true;
            self.push(&text, style.style(), href, content);
        }
    }

    #[inline(never)]
    fn drawing(&mut self, element: Element<'x>, content: &mut Content<'x>) {
        let drawing = drawing_of(element);
        content.boxes.extend(drawing.boxes);
        // The description is that of the drawing: it is not copied to each picture of a group.
        let mut alt = drawing.alt;
        for id in drawing.pictures {
            if self.part != BODY {
                content.out.push(Import::note_picture());
                continue;
            }
            match self.picture(id) {
                Some(mut node) => {
                    let alt = alt.take().unwrap_or("");
                    node.attrs.insert("alt", Value::String(clean_text(alt).trim().to_owned()));
                    content.out.push(Inline::Image(node));
                }
                None => self.import.losses.picture_left_out(),
            }
        }
    }

    /// The `image` node of the picture that the relationship `id` points to, if the document can have its format.
    fn picture(&mut self, id: &'x str) -> Option<Node> {
        if let Some(known) = self.pictures.get(&(self.part, id)) {
            return known.clone();
        }
        let context = &self.parts[self.part];
        let node = match context.relationships.get(id) {
            // A picture outside the file is not fetched.
            Some(relationship) if relationship.external => None,
            Some(relationship) => match resolve(&context.name, &relationship.target) {
                Some(name) if name.len() <= MAX_PART_NAME => self.picture_part(name),
                _ => None,
            },
            None => {
                self.import.losses.damaged = true;
                None
            }
        };
        self.pictures.insert((self.part, id), node.clone());
        node
    }

    fn picture_part(&mut self, name: String) -> Option<Node> {
        if let Some(known) = self.files.get(&name) {
            return known.clone();
        }
        let mut part = self.package.part(&name);
        if let (Part::Missing, Some(decoded)) = (&part, percent_decoded(&name)) {
            part = self.package.part(&decoded);
        }
        let node = match part {
            Part::Data(data, whole) => {
                self.import.losses.damaged |= !whole;
                // Not handed to `Import::picture` if it cannot be kept: it would be counted twice.
                picture_extension(&data).and_then(|_| match self.import.picture(data, "") {
                    Some(Inline::Image(node)) => Some(node),
                    _ => None,
                })
            }
            Part::Missing => {
                self.import.losses.damaged = true;
                None
            }
            Part::Encrypted => None,
        };
        self.files.insert(name, node.clone());
        node
    }

    /// A reference to a footnote or an endnote.
    #[inline(never)]
    fn cite(&mut self, part: usize, element: Element<'x>, delta: Delta, content: &mut Content<'x>) {
        // A note cannot have notes.
        if self.part != BODY || !self.shows(delta) {
            return;
        }
        let Some(id) = attr(element, "id") else { return };
        match self.cited.get(&(part, id)) {
            // Cited again: its number, as the writer does; the note is one.
            Some(&Some(number)) => {
                let style = Style { superscript: true, ..Style::default() };
                self.push(&number.to_string(), style, None, content);
            }
            Some(None) => {}
            None => {
                let Some(&note) = self.notes.get(&(part, id)) else {
                    self.import.losses.damaged = true;
                    return;
                };
                let text = self.note(part, note);
                let number = if inlines_are_empty(&text) {
                    None
                } else {
                    let number = self.import.note(text);
                    content.out.push(Inline::NoteRef(number));
                    Some(number)
                };
                self.cited.insert((part, id), number);
            }
        }
    }

    /// The paragraphs of a note, one to a line. The containers are followed without recursion.
    fn note(&mut self, part: usize, note: Element<'x>) -> Vec<Inline> {
        let outer = std::mem::replace(&mut self.part, part);
        let fields = std::mem::take(&mut self.fields);
        let instructions = std::mem::take(&mut self.instructions);
        let mut out: Vec<Inline> = Vec::new();
        let mut joined = false;
        let mut stack = vec![note];
        while let Some(e) = stack.pop() {
            if left_out(e) {
                continue;
            }
            if is_word(e, "p") {
                let name = child(e, "pPr").and_then(|p| child_val(p, "pStyle"));
                let style = self.styles.paragraph(name).run;
                let mut content = Content::default();
                self.paragraph_content(e, style, &mut content);
                if !inlines_are_empty(&content.out) {
                    if !joined && !out.is_empty() {
                        out.push(Inline::LineBreak);
                    }
                    out.extend(content.out);
                    joined = mark_of(e).0;
                }
                stack.extend(content.boxes.into_iter().rev());
            } else if matches!(ns(e), Ns::Math) && matches!(e.local(), "oMath" | "oMathPara") {
                let mut content = Content::default();
                self.formula(e, Delta::default(), None, &mut content);
                out.extend(content.out);
            } else {
                stack.extend(shown_children(e).rev());
            }
        }
        self.instructions = instructions;
        self.fields = fields;
        self.part = outer;
        out
    }
}
