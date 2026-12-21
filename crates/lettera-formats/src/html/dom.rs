//! A small DOM tree: a vector of nodes addressed by index (no `Rc`), with only the operations that
//! DOMPurify, the tab handling and ProseMirror's `DOMParser` need.
//!
//! Detached nodes stay in the vector (the tree is built for one read and then dropped). Siblings
//! and children are doubly linked lists, so adding and removing a node is O(1): DOMPurify removes
//! nodes one at a time, and with a `Vec` of children a long list would become quadratic.

/// The index of a node.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub(crate) struct Id(pub(crate) u32);

impl Id {
    fn ix(self) -> usize {
        self.0 as usize
    }
}

/// The namespace of an element.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Ns {
    Html,
    Svg,
    MathMl,
}

/// The namespace of an attribute (only those the HTML parser can create).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AttrNs {
    Plain,
    Xml,
    Xmlns,
    Xlink,
}

#[derive(Clone, Debug)]
pub(crate) struct Attr {
    pub(crate) ns: AttrNs,
    /// The local name (no prefix).
    pub(crate) name: String,
    pub(crate) value: String,
}

impl Attr {
    pub(crate) fn plain(name: &str, value: &str) -> Self {
        Attr { ns: AttrNs::Plain, name: name.to_owned(), value: value.to_owned() }
    }

    /// The qualified name, as in `attr.name` and as the serializer writes it.
    pub(crate) fn qualified(&self) -> String {
        match self.ns {
            AttrNs::Plain => self.name.clone(),
            AttrNs::Xml => format!("xml:{}", self.name),
            AttrNs::Xlink => format!("xlink:{}", self.name),
            AttrNs::Xmlns => {
                if self.name == "xmlns" {
                    "xmlns".to_owned()
                } else {
                    format!("xmlns:{}", self.name)
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Data {
    Document,
    Fragment,
    Element(Element),
    Text(String),
    Comment(String),
}

#[derive(Clone, Debug)]
pub(crate) struct Element {
    pub(crate) ns: Ns,
    /// The local name as the parser gives it: lowercase for HTML, with the right capitals for SVG
    /// (`foreignObject`).
    pub(crate) name: String,
    pub(crate) attrs: Vec<Attr>,
    /// For `<template>`: the fragment that holds its content.
    pub(crate) content: Option<Id>,
}

#[derive(Clone, Debug)]
struct Node {
    data: Data,
    parent: Option<Id>,
    first: Option<Id>,
    last: Option<Id>,
    prev: Option<Id>,
    next: Option<Id>,
}

#[derive(Default, Debug)]
pub(crate) struct Dom {
    nodes: Vec<Node>,
}

impl Dom {
    pub(crate) fn new() -> Self {
        Dom::default()
    }

    fn create(&mut self, data: Data) -> Id {
        let id = Id(self.nodes.len() as u32);
        self.nodes.push(Node { data, parent: None, first: None, last: None, prev: None, next: None });
        id
    }

    pub(crate) fn create_document(&mut self) -> Id {
        self.create(Data::Document)
    }

    pub(crate) fn create_fragment(&mut self) -> Id {
        self.create(Data::Fragment)
    }

    pub(crate) fn create_text(&mut self, text: impl Into<String>) -> Id {
        self.create(Data::Text(text.into()))
    }

    pub(crate) fn create_comment(&mut self, text: impl Into<String>) -> Id {
        self.create(Data::Comment(text.into()))
    }

    pub(crate) fn create_element(&mut self, ns: Ns, name: &str, attrs: Vec<Attr>) -> Id {
        let content = if ns == Ns::Html && name == "template" { Some(self.create_fragment()) } else { None };
        self.create(Data::Element(Element { ns, name: name.to_owned(), attrs, content }))
    }

    pub(crate) fn data(&self, id: Id) -> &Data {
        &self.nodes[id.ix()].data
    }

    pub(crate) fn data_mut(&mut self, id: Id) -> &mut Data {
        &mut self.nodes[id.ix()].data
    }

    pub(crate) fn element(&self, id: Id) -> Option<&Element> {
        match &self.nodes[id.ix()].data {
            Data::Element(e) => Some(e),
            _ => None,
        }
    }

    pub(crate) fn element_mut(&mut self, id: Id) -> Option<&mut Element> {
        match &mut self.nodes[id.ix()].data {
            Data::Element(e) => Some(e),
            _ => None,
        }
    }

    pub(crate) fn is_element(&self, id: Id) -> bool {
        matches!(self.nodes[id.ix()].data, Data::Element(_))
    }

    pub(crate) fn is_text(&self, id: Id) -> bool {
        matches!(self.nodes[id.ix()].data, Data::Text(_))
    }

    pub(crate) fn text(&self, id: Id) -> Option<&str> {
        match &self.nodes[id.ix()].data {
            Data::Text(t) => Some(t),
            _ => None,
        }
    }

    pub(crate) fn parent(&self, id: Id) -> Option<Id> {
        self.nodes[id.ix()].parent
    }

    /// `parentElement`: the parent, if it is an element.
    pub(crate) fn parent_element(&self, id: Id) -> Option<Id> {
        self.parent(id).filter(|&p| self.is_element(p))
    }

    pub(crate) fn first_child(&self, id: Id) -> Option<Id> {
        self.nodes[id.ix()].first
    }

    pub(crate) fn last_child(&self, id: Id) -> Option<Id> {
        self.nodes[id.ix()].last
    }

    pub(crate) fn next(&self, id: Id) -> Option<Id> {
        self.nodes[id.ix()].next
    }

    pub(crate) fn prev(&self, id: Id) -> Option<Id> {
        self.nodes[id.ix()].prev
    }

    pub(crate) fn has_children(&self, id: Id) -> bool {
        self.nodes[id.ix()].first.is_some()
    }

    /// The children, in order, in a vector (so the tree can change while the caller walks them).
    pub(crate) fn children(&self, id: Id) -> Vec<Id> {
        let mut v = Vec::new();
        let mut c = self.first_child(id);
        while let Some(x) = c {
            v.push(x);
            c = self.next(x);
        }
        v
    }

    /// The children that are elements (`children`).
    pub(crate) fn element_children(&self, id: Id) -> Vec<Id> {
        self.children(id).into_iter().filter(|&c| self.is_element(c)).collect()
    }

    pub(crate) fn first_element_child(&self, id: Id) -> Option<Id> {
        let mut c = self.first_child(id);
        while let Some(x) = c {
            if self.is_element(x) {
                return Some(x);
            }
            c = self.next(x);
        }
        None
    }

    /// Detaches a node from its parent (`remove()`); does nothing if it is already detached.
    pub(crate) fn detach(&mut self, id: Id) {
        let (parent, prev, next) = {
            let n = &self.nodes[id.ix()];
            (n.parent, n.prev, n.next)
        };
        if let Some(p) = prev {
            self.nodes[p.ix()].next = next;
        } else if let Some(pa) = parent {
            self.nodes[pa.ix()].first = next;
        }
        if let Some(s) = next {
            self.nodes[s.ix()].prev = prev;
        } else if let Some(pa) = parent {
            self.nodes[pa.ix()].last = prev;
        }
        let n = &mut self.nodes[id.ix()];
        n.parent = None;
        n.prev = None;
        n.next = None;
    }

    /// `parent.appendChild(child)`: if the child already has a parent it is detached first.
    pub(crate) fn append(&mut self, parent: Id, child: Id) {
        self.detach(child);
        let last = self.nodes[parent.ix()].last;
        self.nodes[child.ix()].parent = Some(parent);
        self.nodes[child.ix()].prev = last;
        match last {
            Some(u) => self.nodes[u.ix()].next = Some(child),
            None => self.nodes[parent.ix()].first = Some(child),
        }
        self.nodes[parent.ix()].last = Some(child);
    }

    /// `parent.insertBefore(child, before)`; with no `before` it is `appendChild`.
    pub(crate) fn insert_before(&mut self, parent: Id, child: Id, before: Option<Id>) {
        let Some(before) = before else {
            self.append(parent, child);
            return;
        };
        if before == child {
            return;
        }
        self.detach(child);
        let prev = self.nodes[before.ix()].prev;
        self.nodes[child.ix()].parent = Some(parent);
        self.nodes[child.ix()].prev = prev;
        self.nodes[child.ix()].next = Some(before);
        self.nodes[before.ix()].prev = Some(child);
        match prev {
            Some(p) => self.nodes[p.ix()].next = Some(child),
            None => self.nodes[parent.ix()].first = Some(child),
        }
    }

    /// `textContent`: for elements and fragments the text of the descendants, for text nodes the
    /// text itself, for comments the empty string.
    pub(crate) fn text_content(&self, id: Id) -> String {
        match self.text(id) {
            Some(text) => text.to_owned(),
            None => self.descendants(id).filter_map(|d| self.text(d)).collect(),
        }
    }

    /// The nodes below `root`, in document order, without entering the content of `<template>`
    /// elements (which is not among their children). No recursion, so a very deep tree does not use
    /// up the stack.
    pub(crate) fn descendants(&self, root: Id) -> impl Iterator<Item = Id> + '_ {
        std::iter::successors(self.first_child(root), move |&id| self.following(id, root))
    }

    /// How many levels of nodes there are below `root`.
    pub(crate) fn depth(&self, root: Id) -> usize {
        let (mut deepest, mut level) = (0, 0);
        let mut previous = root;
        for id in self.descendants(root) {
            // The parent is the node before or, going back up, an ancestor of it.
            let mut from = previous;
            while Some(from) != self.parent(id) {
                level -= 1;
                match self.parent(from) {
                    Some(p) => from = p,
                    None => break,
                }
            }
            level += 1;
            deepest = deepest.max(level);
            previous = id;
        }
        deepest
    }

    /// `element.closest(name)` for a type selector: the element or its nearest ancestor.
    pub(crate) fn closest(&self, id: Id, name: &str) -> Option<Id> {
        std::iter::successors(Some(id), |&e| self.parent_element(e)).find(|&e| self.element_name(e) == Some(name))
    }

    /// The node that follows `id` in document order, staying inside `root` (`NodeIterator`): the
    /// first child, else the next sibling of the node or of an ancestor.
    pub(crate) fn following(&self, id: Id, root: Id) -> Option<Id> {
        if let Some(f) = self.first_child(id) {
            return Some(f);
        }
        self.following_skip_children(id, root)
    }

    /// Like `following`, but without going down into the children of `id`.
    pub(crate) fn following_skip_children(&self, id: Id, root: Id) -> Option<Id> {
        let mut x = id;
        loop {
            if x == root {
                return None;
            }
            if let Some(s) = self.next(x) {
                return Some(s);
            }
            x = self.parent(x)?;
        }
    }

    pub(crate) fn element_name(&self, id: Id) -> Option<&str> {
        self.element(id).map(|e| e.name.as_str())
    }

    /// True if `id` is an HTML element with this name.
    pub(crate) fn is_html(&self, id: Id, name: &str) -> bool {
        self.element(id).is_some_and(|e| e.ns == Ns::Html && e.name == name)
    }

    pub(crate) fn attr(&self, id: Id, name: &str) -> Option<&str> {
        self.element(id)?.attrs.iter().find(|a| a.ns == AttrNs::Plain && a.name == name).map(|a| a.value.as_str())
    }

    pub(crate) fn has_attr(&self, id: Id, name: &str) -> bool {
        self.attr(id, name).is_some()
    }

    /// `setAttribute`: changes the value if the attribute exists, else adds it at the end.
    pub(crate) fn set_attr(&mut self, id: Id, name: &str, value: &str) {
        if let Some(e) = self.element_mut(id) {
            match e.attrs.iter_mut().find(|a| a.ns == AttrNs::Plain && a.name == name) {
                Some(a) => a.value = value.to_owned(),
                None => e.attrs.push(Attr::plain(name, value)),
            }
        }
    }

    /// `document.body`: the first `body` or `frameset` child of the root element.
    pub(crate) fn body(&self, doc: Id) -> Option<Id> {
        let root = self.first_element_child(doc)?;
        let mut c = self.first_child(root);
        while let Some(n) = c {
            if self.is_html(n, "body") || self.is_html(n, "frameset") {
                return Some(n);
            }
            c = self.next(n);
        }
        None
    }

    /// The first HTML element with this name below `root`.
    pub(crate) fn first_by_name(&self, root: Id, name: &str) -> Option<Id> {
        self.descendants(root).find(|&n| self.is_html(n, name))
    }
}
