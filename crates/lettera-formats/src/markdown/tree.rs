//! The tree the conversion works on: the elements the editor produces, with only the attributes
//! that the turndown rules read.
//!
//! It is not a generic DOM and no HTML is read or written: the tree is built directly from the
//! model (`from_model.rs`), with the shape the DOM would have after `editor.getHTML()` and
//! turndown's parser. It is needed because turndown's logic (spaces, flanking whitespace, blank
//! blocks, joining) reasons about parents and siblings.

pub(crate) type Id = u32;

/// The absence of a node (parent, sibling, child).
pub(crate) const NONE: Id = u32::MAX;

/// The elements an editor document can contain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tag {
    /// `x-turndown`, the root turndown puts around the HTML.
    Root,
    P,
    /// `h1`..`h6`, with the level.
    H(u8),
    Blockquote,
    Ul,
    Ol,
    Li,
    Pre,
    Code,
    Hr,
    Br,
    Img,
    Div,
    Span,
    Strong,
    Em,
    S,
    U,
    A,
    Mark,
    Sup,
    Sub,
    Table,
    Tbody,
    Tr,
    Th,
    Td,
    Label,
    Input,
}

impl Tag {
    /// turndown's `blockElements` (`isBlock`).
    pub(crate) fn is_block(self) -> bool {
        matches!(
            self,
            Tag::H(_)
                | Tag::P
                | Tag::Blockquote
                | Tag::Ul
                | Tag::Ol
                | Tag::Li
                | Tag::Pre
                | Tag::Hr
                | Tag::Div
                | Tag::Table
                | Tag::Tbody
                | Tag::Tr
                | Tag::Th
                | Tag::Td
        )
    }

    /// turndown's `voidElements` (`isVoid`).
    pub(crate) fn is_void(self) -> bool {
        matches!(self, Tag::Br | Tag::Hr | Tag::Img | Tag::Input)
    }

    /// turndown's `meaningfulWhenBlankElements`.
    pub(crate) fn is_meaningful_when_blank(self) -> bool {
        matches!(self, Tag::A | Tag::Table | Tag::Tbody | Tag::Th | Tag::Td)
    }
}

/// An element: the tag and the attributes present.
#[derive(Debug, Clone)]
pub(crate) struct Element {
    pub(crate) tag: Tag,
    attrs: Vec<(&'static str, String)>,
}

impl Element {
    pub(crate) fn new(tag: Tag) -> Self {
        Element {
            tag,
            attrs: Vec::new(),
        }
    }

    pub(crate) fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.set(name, value.into());
        self
    }

    /// Like `setAttribute`: if the attribute is already there, changes its value.
    pub(crate) fn set(&mut self, name: &'static str, value: String) {
        match self.attrs.iter_mut().find(|(n, _)| *n == name) {
            Some((_, v)) => *v = value,
            None => self.attrs.push((name, value)),
        }
    }

    /// `getAttribute`, with `None` for `null`.
    pub(crate) fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug)]
enum Data {
    Text(String),
    Element(Element),
}

#[derive(Debug)]
struct Node {
    data: Data,
    parent: Id,
    first_child: Id,
    last_child: Id,
    prev_sibling: Id,
    next_sibling: Id,
}

/// A tree of nodes in a vector, with the links of a DOM (parent, first and last child, siblings)
/// and removal in constant time.
#[derive(Debug, Default)]
pub(crate) struct Tree {
    nodes: Vec<Node>,
}

impl Tree {
    pub(crate) fn new() -> Self {
        Tree { nodes: Vec::new() }
    }

    fn add_node(&mut self, data: Data) -> Id {
        let id = self.nodes.len() as Id;
        self.nodes.push(Node {
            data,
            parent: NONE,
            first_child: NONE,
            last_child: NONE,
            prev_sibling: NONE,
            next_sibling: NONE,
        });
        id
    }

    /// Creates a new element, still without a parent.
    pub(crate) fn element(&mut self, e: Element) -> Id {
        self.add_node(Data::Element(e))
    }

    /// Puts `child` after the last child of `parent`.
    pub(crate) fn append(&mut self, parent: Id, child: Id) {
        let last = self.nodes[parent as usize].last_child;
        self.nodes[child as usize].parent = parent;
        self.nodes[child as usize].prev_sibling = last;
        self.nodes[child as usize].next_sibling = NONE;
        if last == NONE {
            self.nodes[parent as usize].first_child = child;
        } else {
            self.nodes[last as usize].next_sibling = child;
        }
        self.nodes[parent as usize].last_child = child;
    }

    /// Creates an element and puts it after the last child of `parent`.
    pub(crate) fn append_element(&mut self, parent: Id, e: Element) -> Id {
        let id = self.element(e);
        self.append(parent, id);
        id
    }

    /// Adds text at the end of `parent`. The HTML parser merges adjacent texts and produces no
    /// empty ones: the same happens here.
    pub(crate) fn append_text(&mut self, parent: Id, text: &str) {
        if text.is_empty() {
            return;
        }
        let last = self.nodes[parent as usize].last_child;
        if last != NONE {
            if let Data::Text(t) = &mut self.nodes[last as usize].data {
                t.push_str(text);
                return;
            }
        }
        let id = self.add_node(Data::Text(text.to_owned()));
        self.append(parent, id);
    }

    /// Removes the node from its parent (`removeChild`).
    pub(crate) fn remove(&mut self, id: Id) {
        let Node {
            parent,
            prev_sibling,
            next_sibling,
            ..
        } = self.nodes[id as usize];
        if parent == NONE {
            return;
        }
        if prev_sibling == NONE {
            self.nodes[parent as usize].first_child = next_sibling;
        } else {
            self.nodes[prev_sibling as usize].next_sibling = next_sibling;
        }
        if next_sibling == NONE {
            self.nodes[parent as usize].last_child = prev_sibling;
        } else {
            self.nodes[next_sibling as usize].prev_sibling = prev_sibling;
        }
        let n = &mut self.nodes[id as usize];
        n.parent = NONE;
        n.prev_sibling = NONE;
        n.next_sibling = NONE;
    }

    pub(crate) fn parent(&self, id: Id) -> Id {
        self.nodes[id as usize].parent
    }
    pub(crate) fn first_child(&self, id: Id) -> Id {
        self.nodes[id as usize].first_child
    }
    pub(crate) fn last_child(&self, id: Id) -> Id {
        self.nodes[id as usize].last_child
    }
    pub(crate) fn prev_sibling(&self, id: Id) -> Id {
        self.nodes[id as usize].prev_sibling
    }
    pub(crate) fn next_sibling(&self, id: Id) -> Id {
        self.nodes[id as usize].next_sibling
    }

    pub(crate) fn is_text(&self, id: Id) -> bool {
        matches!(self.nodes[id as usize].data, Data::Text(_))
    }

    /// The text of a text node (`nodeValue`); empty for an element.
    pub(crate) fn data(&self, id: Id) -> &str {
        match &self.nodes[id as usize].data {
            Data::Text(t) => t,
            Data::Element(_) => "",
        }
    }

    pub(crate) fn set_data(&mut self, id: Id, new: String) {
        if let Data::Text(t) = &mut self.nodes[id as usize].data {
            *t = new;
        }
    }

    pub(crate) fn update_data(&mut self, id: Id, f: impl FnOnce(&mut String)) {
        if let Data::Text(t) = &mut self.nodes[id as usize].data {
            f(t);
        }
    }

    /// Returns the element, if the node is one.
    pub(crate) fn el(&self, id: Id) -> Option<&Element> {
        if id == NONE {
            return None;
        }
        match &self.nodes[id as usize].data {
            Data::Element(e) => Some(e),
            Data::Text(_) => None,
        }
    }

    pub(crate) fn tag(&self, id: Id) -> Option<Tag> {
        self.el(id).map(|e| e.tag)
    }

    pub(crate) fn attr(&self, id: Id, name: &str) -> Option<&str> {
        self.el(id).and_then(|e| e.attr(name))
    }

    /// The children, in order.
    pub(crate) fn children(&self, id: Id) -> Children<'_> {
        Children {
            tree: self,
            current: self.first_child(id),
        }
    }

    /// `textContent`.
    pub(crate) fn text_content(&self, id: Id) -> String {
        let mut out = String::new();
        self.push_text_content(id, &mut out);
        out
    }

    fn push_text_content(&self, id: Id, out: &mut String) {
        match &self.nodes[id as usize].data {
            Data::Text(t) => out.push_str(t),
            Data::Element(_) => {
                for f in self.children(id) {
                    self.push_text_content(f, out);
                }
            }
        }
    }

    /// The descendants (not the node itself), in document order.
    pub(crate) fn descendants(&self, id: Id) -> Vec<Id> {
        let mut out = Vec::new();
        self.collect(id, &mut out);
        out
    }

    fn collect(&self, id: Id, out: &mut Vec<Id>) {
        for f in self.children(id) {
            out.push(f);
            self.collect(f, out);
        }
    }

    /// Finds the first descendant (in document order) that satisfies the condition.
    pub(crate) fn find(&self, id: Id, condition: &dyn Fn(&Tree, Id) -> bool) -> Option<Id> {
        for f in self.children(id) {
            if condition(self, f) {
                return Some(f);
            }
            if let Some(t) = self.find(f, condition) {
                return Some(t);
            }
        }
        None
    }

    /// Returns true if a descendant satisfies the condition.
    pub(crate) fn has_descendant(&self, id: Id, condition: &dyn Fn(&Tree, Id) -> bool) -> bool {
        self.find(id, condition).is_some()
    }

    /// `closest(tag)`: the element itself or its nearest ancestor with this tag.
    pub(crate) fn closest(&self, id: Id, tag: Tag) -> Option<Id> {
        let mut g = id;
        while g != NONE {
            if self.tag(g) == Some(tag) {
                return Some(g);
            }
            g = self.parent(g);
        }
        None
    }
}

pub(crate) struct Children<'a> {
    tree: &'a Tree,
    current: Id,
}

impl Iterator for Children<'_> {
    type Item = Id;
    fn next(&mut self) -> Option<Id> {
        if self.current == NONE {
            return None;
        }
        let id = self.current;
        self.current = self.tree.next_sibling(id);
        Some(id)
    }
}
