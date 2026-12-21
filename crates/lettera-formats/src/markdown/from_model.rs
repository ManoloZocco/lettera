//! From the model to the tree turndown reads.
//!
//! Today the Markdown comes from JSON → HTML (`editor.getHTML()`) → DOM → turndown. Here the HTML
//! is skipped: every node and every mark become the elements its `renderHTML` writes
//! (`src/components/editor/extensions/*.ts` and the TipTap 3.35 extensions), with the shape the
//! DOM has after turndown's parser. Marks are grouped as in ProseMirror's
//! `DOMSerializer.serializeFragment`.

use lettera_model::{schema, Mark, MarkType, Node, NodeType, Value};

use super::js;
use super::tree::{Element, Id, Tag, Tree};
use super::Error;

/// The tree and its root.
pub(super) struct Built {
    pub(super) tree: Tree,
    pub(super) root: Id,
    /// True if some text has a tab (needed by `tab::protect`).
    pub(super) has_tab: bool,
}

pub(super) fn build(doc: &Node) -> Result<Built, Error> {
    if doc.kind != NodeType::Doc {
        return Err(Error::RootNotDoc(doc.kind.name().to_owned()));
    }
    let mut c = Builder {
        tree: Tree::new(),
        has_tab: false,
    };
    let root = c.tree.element(Element::new(Tag::Root));
    c.content(root, &doc.content)?;
    Ok(Built {
        tree: c.tree,
        root,
        has_tab: c.has_tab,
    })
}

struct Builder {
    tree: Tree,
    has_tab: bool,
}

/// Returns the value of a node attribute, with the schema default if it is missing.
fn node_attr(n: &Node, name: &str) -> Value {
    if let Some(v) = n.attrs.get(name) {
        return v.clone();
    }
    schema()
        .node(&n.kind)
        .and_then(|d| d.attrs.iter().find(|a| a.name == name))
        .map_or(Value::Null, |a| a.default.to_value())
}

fn mark_attr(m: &Mark, name: &str) -> Value {
    if let Some(v) = m.attrs.get(name) {
        return v.clone();
    }
    schema()
        .mark(&m.kind)
        .and_then(|d| d.attrs.iter().find(|a| a.name == name))
        .map_or(Value::Null, |a| a.default.to_value())
}

/// Like `Mark.eq`: same type and same attributes (missing ones count as their defaults).
fn marks_equal(a: &Mark, b: &Mark) -> bool {
    if a.kind != b.kind {
        return false;
    }
    if a.attrs == b.attrs {
        return true;
    }
    let names: Vec<&str> = a.attrs.keys().chain(b.attrs.keys()).collect();
    names.iter().all(|n| mark_attr(a, n) == mark_attr(b, n))
}

/// Sets the HTML attribute of a value that is written only if it is not `null` (as ProseMirror
/// does).
fn with_attribute(e: Element, name: &'static str, v: &Value) -> Element {
    match js::attribute(v) {
        Some(s) => e.with(name, js::html_attribute_value(&s)),
        None => e,
    }
}

/// Like `isAllowedUri` of `@tiptap/extension-link` (`link.ts:176`), with the default protocols.
fn is_allowed_uri(uri: &str) -> bool {
    let clean: String = uri
        .chars()
        .filter(|c| {
            !matches!(c, '\u{0}'..='\u{20}' | '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{2029}' | '\u{205f}' | '\u{3000}')
        })
        .collect();
    const PROTOCOLS: [&str; 10] = [
        "http", "https", "ftp", "ftps", "mailto", "tel", "callto", "sms", "cid", "xmpp",
    ];
    let lower = clean.to_ascii_lowercase();
    // `(?:protocol):`
    if PROTOCOLS
        .iter()
        .any(|p| lower.strip_prefix(p).is_some_and(|r| r.starts_with(':')))
    {
        return true;
    }
    let chars: Vec<char> = clean.chars().collect();
    let Some(&first) = chars.first() else {
        return false;
    };
    // `[^a-z]`, case-insensitive: anything that is not an ASCII letter.
    if !first.is_ascii_alphabetic() {
        return true;
    }
    // `[a-z0-9+.\-]+(?:[^a-z+.\-:]|$)`
    let is_scheme_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-');
    let mut k = 0;
    while k < chars.len() && is_scheme_char(chars[k]) {
        k += 1;
        match chars.get(k) {
            None => return true,
            Some(&c) if !(c.is_ascii_alphabetic() || matches!(c, '+' | '.' | '-' | ':')) => {
                return true
            }
            Some(_) => {}
        }
    }
    false
}

impl Builder {
    /// `serializeFragment`: the nodes of a content, with marks grouped as ProseMirror does.
    fn content(&mut self, target: Id, fragment: &[Node]) -> Result<(), Error> {
        let mut top = target;
        // The open marks, each with the element it was opened in.
        let mut active: Vec<(&Mark, Id)> = Vec::new();
        for node in fragment {
            if !active.is_empty() || !node.marks.is_empty() {
                let (mut kept, mut rendered) = (0, 0);
                while kept < active.len() && rendered < node.marks.len() {
                    if !marks_equal(&node.marks[rendered], active[kept].0) {
                        break;
                    }
                    kept += 1;
                    rendered += 1;
                }
                while kept < active.len() {
                    if let Some((_, outer)) = active.pop() {
                        top = outer;
                    }
                }
                while rendered < node.marks.len() {
                    let added = &node.marks[rendered];
                    rendered += 1;
                    let element = self.mark_element(added)?;
                    active.push((added, top));
                    top = self.tree.append_element(top, element);
                }
            }
            self.node(top, node)?;
        }
        Ok(())
    }

    /// The `renderHTML` of a mark.
    fn mark_element(&mut self, m: &Mark) -> Result<Element, Error> {
        Ok(match m.kind {
            MarkType::Link => {
                let href = mark_attr(m, "href");
                let allowed = !js::is_truthy(&href) || is_allowed_uri(&js::to_js_string(&href));
                let mut e = Element::new(Tag::A);
                if !allowed {
                    e = e.with("href", "");
                } else {
                    e = with_attribute(e, "href", &href);
                }
                with_attribute(e, "title", &mark_attr(m, "title"))
            }
            MarkType::Highlight => Element::new(Tag::Mark),
            MarkType::TextStyle => Element::new(Tag::Span),
            MarkType::Bold => Element::new(Tag::Strong),
            MarkType::Code => Element::new(Tag::Code),
            MarkType::Italic => Element::new(Tag::Em),
            MarkType::Strike => Element::new(Tag::S),
            MarkType::Underline => Element::new(Tag::U),
            MarkType::Superscript => Element::new(Tag::Sup),
            MarkType::Subscript => Element::new(Tag::Sub),
            MarkType::Other(ref name) => return Err(Error::UnknownMark(name.clone())),
        })
    }

    /// Appends a block with the given tag and its children.
    fn with_children(&mut self, parent: Id, e: Element, n: &Node) -> Result<Id, Error> {
        let id = self.tree.append_element(parent, e);
        self.content(id, &n.content)?;
        Ok(id)
    }

    /// The `renderHTML` of a node, put at the end of `parent`.
    fn node(&mut self, parent: Id, n: &Node) -> Result<(), Error> {
        match &n.kind {
            NodeType::Text => {
                let t = n.text.as_deref().ok_or(Error::MissingText)?;
                self.has_tab |= t.contains('\t');
                self.tree.append_text(parent, &js::html_text(t));
            }
            NodeType::Paragraph => {
                self.with_children(parent, Element::new(Tag::P), n)?;
            }
            NodeType::Heading => {
                // `levels.includes(level)`: strict equality with 1..6, otherwise h1.
                let level = match node_attr(n, "level") {
                    Value::Number(x) if (1.0..=6.0).contains(&x) && x.fract() == 0.0 => x as u8,
                    _ => 1,
                };
                self.with_children(parent, Element::new(Tag::H(level)), n)?;
            }
            NodeType::Blockquote => {
                self.with_children(parent, Element::new(Tag::Blockquote), n)?;
            }
            NodeType::BulletList => {
                self.with_children(parent, Element::new(Tag::Ul), n)?;
            }
            NodeType::OrderedList => {
                let mut e = Element::new(Tag::Ol);
                // `if (start !== 1) attrs.start = start`
                let start = node_attr(n, "start");
                if start != Value::Number(1.0) {
                    e = with_attribute(e, "start", &start);
                }
                self.with_children(parent, e, n)?;
            }
            NodeType::ListItem => {
                self.with_children(parent, Element::new(Tag::Li), n)?;
            }
            NodeType::TaskList => {
                self.with_children(
                    parent,
                    Element::new(Tag::Ul).with("data-type", "taskList"),
                    n,
                )?;
            }
            NodeType::TaskItem => {
                let li = self
                    .tree
                    .append_element(parent, Element::new(Tag::Li).with("data-type", "taskItem"));
                let label = self.tree.append_element(li, Element::new(Tag::Label));
                let mut input = Element::new(Tag::Input).with("type", "checkbox");
                if js::is_truthy(&node_attr(n, "checked")) {
                    input = input.with("checked", "checked");
                }
                self.tree.append_element(label, input);
                self.tree.append_element(label, Element::new(Tag::Span));
                self.with_children(li, Element::new(Tag::Div), n)?;
            }
            NodeType::CodeBlock => {
                let pre = self.tree.append_element(parent, Element::new(Tag::Pre));
                let language = node_attr(n, "language");
                let mut code = Element::new(Tag::Code);
                if js::is_truthy(&language) {
                    code = code.with(
                        "class",
                        js::html_attribute_value(&format!(
                            "language-{}",
                            js::to_js_string(&language)
                        )),
                    );
                }
                self.with_children(pre, code, n)?;
            }
            NodeType::HorizontalRule => {
                self.tree.append_element(parent, Element::new(Tag::Hr));
            }
            NodeType::HardBreak => {
                self.tree.append_element(parent, Element::new(Tag::Br));
            }
            NodeType::Image => {
                let mut e = Element::new(Tag::Img);
                e = with_attribute(e, "src", &node_attr(n, "src"));
                e = with_attribute(e, "alt", &node_attr(n, "alt"));
                e = with_attribute(e, "title", &node_attr(n, "title"));
                let v = node_attr(n, "relativeSrc");
                if js::is_truthy(&v) {
                    e = with_attribute(e, "data-relative-src", &v);
                }
                e = with_attribute(e, "data-width", &node_attr(n, "width"));
                for (attr, html) in [
                    ("widthPreset", "data-width-preset"),
                    ("caption", "data-caption"),
                ] {
                    let v = node_attr(n, attr);
                    if js::is_truthy(&v) {
                        e = with_attribute(e, html, &v);
                    }
                }
                if js::is_truthy(&node_attr(n, "placeholder")) {
                    e = e.with("data-placeholder", "true");
                }
                e = with_attribute(e, "data-ph-width", &node_attr(n, "phWidth"));
                e = with_attribute(e, "data-ph-height", &node_attr(n, "phHeight"));
                self.tree.append_element(parent, e);
            }
            NodeType::Table => {
                let table = self.tree.append_element(parent, Element::new(Tag::Table));
                self.with_children(table, Element::new(Tag::Tbody), n)?;
            }
            NodeType::TableRow => {
                self.with_children(parent, Element::new(Tag::Tr), n)?;
            }
            NodeType::TableCell => {
                self.with_children(parent, Element::new(Tag::Td), n)?;
            }
            NodeType::TableHeader => {
                self.with_children(parent, Element::new(Tag::Th), n)?;
            }
            NodeType::MathBlock => {
                // `prepareForTurndown` puts the LaTeX in a <pre>: turndown leaves its spaces alone.
                let div = self.tree.append_element(
                    parent,
                    Element::new(Tag::Div).with("data-type", "math-block"),
                );
                let pre = self.tree.append_element(div, Element::new(Tag::Pre));
                self.content(pre, &n.content)?;
                // The HTML parser drops a newline right after `<pre>`.
                let first = self.tree.first_child(pre);
                if first != super::tree::NONE
                    && self.tree.is_text(first)
                    && self.tree.data(first).starts_with('\n')
                {
                    let rest = self.tree.data(first)[1..].to_owned();
                    if rest.is_empty() {
                        self.tree.remove(first);
                    } else {
                        self.tree.set_data(first, rest);
                    }
                }
            }
            NodeType::MathInline => {
                self.with_children(
                    parent,
                    Element::new(Tag::Span).with("data-type", "math-inline"),
                    n,
                )?;
            }
            NodeType::MermaidDiagram => {
                let div = self.tree.append_element(
                    parent,
                    Element::new(Tag::Div).with("data-type", "mermaid-diagram"),
                );
                let pre = self.tree.append_element(div, Element::new(Tag::Pre));
                self.with_children(pre, Element::new(Tag::Code), n)?;
            }
            NodeType::Callout => {
                let e = with_attribute(
                    Element::new(Tag::Div).with("data-type", "callout"),
                    "data-callout-type",
                    &node_attr(n, "type"),
                );
                self.with_children(parent, e, n)?;
            }
            NodeType::FootnoteRef => {
                let index = js::to_js_string(&node_attr(n, "index"));
                let sup = self
                    .tree
                    .append_element(parent, Element::new(Tag::Sup).with("data-footnote-ref", ""));
                self.tree.append_text(sup, &js::html_text(&index));
            }
            NodeType::FootnoteContent => {
                let index = js::to_js_string(&node_attr(n, "index"));
                let div = self.tree.append_element(
                    parent,
                    Element::new(Tag::Div).with("data-footnote-content", ""),
                );
                let back = self.tree.append_element(
                    div,
                    Element::new(Tag::Span).with("class", "lettera-footnote-back"),
                );
                self.tree
                    .append_text(back, &js::html_text(&format!("{index}. ")));
                self.with_children(
                    div,
                    Element::new(Tag::Span).with("class", "lettera-footnote-text"),
                    n,
                )?;
            }
            NodeType::Variable => {
                let key = node_attr(n, "key");
                let mut e = Element::new(Tag::Span).with("data-type", "variable");
                let text = js::attribute(&key);
                if let Some(t) = &text {
                    e = e.with("data-key", js::html_attribute_value(t));
                }
                let span = self.tree.append_element(parent, e);
                // `prepareForTurndown` gives the variable its key as text, if it has `data-key`.
                if let Some(t) = text {
                    self.tree
                        .append_text(span, &format!("{{{{{}}}}}", js::html_text(&t)));
                }
            }
            NodeType::LayoutRow => {
                self.with_children(
                    parent,
                    Element::new(Tag::Div).with("data-type", "layout-row"),
                    n,
                )?;
            }
            NodeType::LayoutColumn => {
                let mut e = Element::new(Tag::Div).with("data-type", "layout-column");
                let width = node_attr(n, "width");
                if js::is_truthy(&width) {
                    e = with_attribute(e, "data-width", &width);
                }
                self.with_children(parent, e, n)?;
            }
            NodeType::Doc | NodeType::FootnoteRenumber => {
                return Err(Error::UnwritableNode(n.kind.name().to_owned()))
            }
            NodeType::Other(name) => return Err(Error::UnwritableNode(name.clone())),
        }
        Ok(())
    }
}
