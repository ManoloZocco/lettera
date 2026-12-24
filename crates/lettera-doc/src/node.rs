//! The nodes of the document that is being edited.

use std::sync::Arc;

use lettera_model::{schema, AttrDef, Attrs, NodeDef, NodeType};

use crate::content::{self, completed, ContentMatch};
use crate::fragment::Fragment;
use crate::mark::Mark;
use crate::resolve::ResolvedPos;
use crate::slice::{self, Slice};
use crate::Error;

/// A node of the document. Immutable and cheap to clone: a change to the document makes new
/// nodes only along the path from the root to the change, and shares all the others.
#[derive(Debug, Clone)]
pub struct Node(Arc<Inner>);

#[derive(Debug)]
struct Inner {
    def: &'static NodeDef,
    attrs: Arc<Attrs>,
    marks: Vec<Mark>,
    content: Fragment,
    /// Only for text nodes, and then never empty.
    text: String,
    size: usize,
}

impl PartialEq for Node {
    fn eq(&self, other: &Self) -> bool {
        self.is_same(other)
            || (self.0.size == other.0.size
                && self.same_markup(other)
                && self.0.text == other.0.text
                && self.0.content == other.0.content)
    }
}

/// The length of a text in UTF-16 units, which is how positions count.
pub(crate) fn utf16_len(text: &str) -> usize {
    text.chars().map(char::len_utf16).sum()
}

/// All the attributes of a type, in its order: those given, or their defaults.
pub(crate) fn full_attrs(defs: &'static [AttrDef], given: &Attrs) -> Attrs {
    let mut attrs = Attrs::new();
    for def in defs {
        let value = given.get(def.name).cloned();
        attrs.insert(def.name, value.unwrap_or_else(|| def.default.to_value()));
    }
    attrs
}

/// The definition of a node type, or an error for `Other`.
pub fn node_def(kind: &NodeType) -> Result<&'static NodeDef, Error> {
    schema()
        .node(kind)
        .ok_or_else(|| Error::UnknownType(kind.name().to_owned()))
}

impl Node {
    fn build(
        def: &'static NodeDef,
        attrs: Arc<Attrs>,
        content: Fragment,
        marks: Vec<Mark>,
        text: String,
    ) -> Self {
        let size = if def.kind == NodeType::Text {
            utf16_len(&text)
        } else if content::is_leaf(def) {
            1
        } else {
            content.size() + 2
        };
        Node(Arc::new(Inner {
            def,
            attrs,
            marks,
            content,
            text,
            size,
        }))
    }

    /// A node of the given type. The missing attributes take their default. The content is not
    /// checked.
    pub fn new(
        def: &'static NodeDef,
        attrs: Option<&Attrs>,
        content: Fragment,
        marks: Vec<Mark>,
    ) -> Self {
        let attrs = attrs.map_or_else(|| def.default_attrs(), |a| full_attrs(def.attrs, a));
        Self::build(
            def,
            Arc::new(attrs),
            content,
            Mark::sorted(marks),
            String::new(),
        )
    }

    /// A text node, or `None` if the text is empty (the document has no empty texts).
    pub fn new_text(text: impl Into<String>, marks: Vec<Mark>) -> Option<Self> {
        let text = text.into();
        let def = schema().node(&NodeType::Text)?;
        (!text.is_empty()).then(|| {
            Self::build(
                def,
                Arc::default(),
                Fragment::empty(),
                Mark::sorted(marks),
                text,
            )
        })
    }

    /// A node with the content completed so that it respects the schema: a new list, for
    /// example, gets an item with a paragraph. `None` if there is no way.
    pub fn create_and_fill(
        def: &'static NodeDef,
        attrs: Option<&Attrs>,
        content: Fragment,
    ) -> Option<Self> {
        let content = completed(def, &content, true)?;
        Some(Self::new(def, attrs, content, Vec::new()))
    }

    /// A node with the default attributes and no marks.
    pub(crate) fn plain(def: &'static NodeDef, content: impl Into<Fragment>) -> Self {
        Self::new(def, None, content.into(), Vec::new())
    }

    /// Reads a document of the model. Like the editor, it drops the attributes that the schema
    /// does not know and the empty texts; an unknown type is an error.
    pub fn from_model(node: &lettera_model::Node) -> Result<Self, Error> {
        let marks = node
            .marks
            .iter()
            .map(|m| Mark::new(&m.kind, &m.attrs))
            .collect::<Result<Vec<_>, _>>()?;
        let def = node_def(&node.kind)?;
        if node.kind == NodeType::Text {
            return Node::new_text(node.text.as_deref().unwrap_or_default(), marks)
                .ok_or(Error::InvalidContent(def.name));
        }
        let content = node
            .content
            .iter()
            .filter(|n| {
                n.kind != NodeType::Text || n.text.as_deref().is_some_and(|t| !t.is_empty())
            })
            .map(Node::from_model)
            .collect::<Result<Vec<_>, _>>()?;
        let content = Fragment::from_nodes(content);
        Ok(Node::new(def, Some(&node.attrs), content, marks))
    }

    /// The node as a document of the model, to save or export it.
    pub fn to_model(&self) -> lettera_model::Node {
        let mut node = lettera_model::Node::new(self.kind().clone());
        node.attrs = self.attrs().clone();
        node.content = self.content().iter().map(Node::to_model).collect();
        node.marks = self
            .marks()
            .iter()
            .map(|m| {
                let mut mark = lettera_model::Mark::new(m.kind().clone());
                mark.attrs = m.attrs().clone();
                mark
            })
            .collect();
        node.text = self.text().map(str::to_owned);
        node
    }

    /// The definition of the type.
    pub fn def(&self) -> &'static NodeDef {
        self.0.def
    }

    /// The type.
    pub fn kind(&self) -> &'static NodeType {
        &self.0.def.kind
    }

    /// The attributes, all those of the type and in its order.
    pub fn attrs(&self) -> &Attrs {
        &self.0.attrs
    }

    /// The marks, in the order of the schema.
    pub fn marks(&self) -> &[Mark] {
        &self.0.marks
    }

    /// The children.
    pub fn content(&self) -> &Fragment {
        &self.0.content
    }

    /// The text, for a text node.
    pub fn text(&self) -> Option<&str> {
        self.is_text().then_some(self.0.text.as_str())
    }

    /// How many positions the node takes: the UTF-16 length for a text, 1 for a leaf, the content
    /// plus 2 for the others.
    pub fn size(&self) -> usize {
        self.0.size
    }

    /// The child at an index.
    pub fn child(&self, index: usize) -> Option<&Node> {
        self.content().child(index)
    }

    /// How many children.
    pub fn child_count(&self) -> usize {
        self.content().len()
    }

    /// True for a text node.
    pub fn is_text(&self) -> bool {
        self.0.def.kind == NodeType::Text
    }

    /// True if it can never have content.
    pub fn is_leaf(&self) -> bool {
        content::is_leaf(self.0.def)
    }

    /// True if it is edited as one thing: leaves, and nodes like a footnote reference.
    pub fn is_atom(&self) -> bool {
        self.0.def.atom
    }

    /// True if it sits inside a line of text.
    pub fn is_inline(&self) -> bool {
        self.0.def.inline
    }

    /// True if it is not inline.
    pub fn is_block(&self) -> bool {
        !self.0.def.inline
    }

    /// True for a block that contains text.
    pub fn is_textblock(&self) -> bool {
        content::is_textblock(self.0.def)
    }

    /// True if the two are the very same node in memory. If not, they can still be equal.
    pub fn is_same(&self, other: &Node) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// Same type, attributes and marks.
    pub fn same_markup(&self, other: &Node) -> bool {
        content::same(self.0.def, other.0.def)
            && self.0.marks == other.0.marks
            && (Arc::ptr_eq(&self.0.attrs, &other.0.attrs) || self.0.attrs == other.0.attrs)
    }

    /// The same node with other children.
    pub(crate) fn copy(&self, content: Fragment) -> Node {
        Self::build(
            self.0.def,
            self.0.attrs.clone(),
            content,
            self.0.marks.clone(),
            String::new(),
        )
    }

    /// The same node with other marks.
    pub fn with_marks(&self, marks: Vec<Mark>) -> Node {
        if marks == self.0.marks {
            return self.clone();
        }
        Self::build(
            self.0.def,
            self.0.attrs.clone(),
            self.0.content.clone(),
            marks,
            self.0.text.clone(),
        )
    }

    /// The same node with other attributes.
    pub(crate) fn with_attrs(&self, attrs: &Attrs) -> Node {
        let marks = self.marks().to_vec();
        Node::new(self.def(), Some(attrs), self.content().clone(), marks)
    }

    pub(crate) fn with_text(&self, text: String) -> Node {
        Self::build(
            self.0.def,
            self.0.attrs.clone(),
            Fragment::empty(),
            self.0.marks.clone(),
            text,
        )
    }

    /// The byte at which a UTF-16 offset falls; past the end, the end. Inside a character it is
    /// an error, with the byte after it.
    fn byte_offset(&self, offset: usize) -> Result<usize, usize> {
        let text = &self.0.text;
        if text.len() == self.0.size {
            return Ok(offset.min(text.len()));
        }
        let mut units = 0;
        for (byte, c) in text.char_indices() {
            if units == offset {
                return Ok(byte);
            }
            if units > offset {
                return Err(byte);
            }
            units += c.len_utf16();
        }
        if units > offset {
            Err(text.len())
        } else {
            Ok(text.len())
        }
    }

    /// True if the offset does not split a character of this text.
    pub(crate) fn is_boundary(&self, offset: usize) -> bool {
        self.byte_offset(offset).is_ok()
    }

    /// The part of a text between two UTF-16 offsets. The positions come from resolved ones,
    /// which are never inside a character.
    pub(crate) fn cut_text(&self, from: usize, to: usize) -> Node {
        if from == 0 && to >= self.size() {
            return self.clone();
        }
        let at = |offset| self.byte_offset(offset).unwrap_or_else(|byte| byte);
        self.with_text(
            self.0
                .text
                .get(at(from)..at(to))
                .unwrap_or_default()
                .to_owned(),
        )
    }

    /// The position with its ancestors.
    pub fn resolve(&self, pos: usize) -> Result<ResolvedPos, Error> {
        ResolvedPos::new(self, pos)
    }

    /// The part of the document between two positions, open at the depth of the edges.
    pub fn slice(&self, from: usize, to: usize) -> Result<Slice, Error> {
        self.slice_from(from, to, false)
    }

    /// Like [`Node::slice`]; with `parents`, the slice contains all the ancestors.
    pub(crate) fn slice_from(&self, from: usize, to: usize, parents: bool) -> Result<Slice, Error> {
        let (a, b) = (self.resolve(from)?, self.resolve(to)?);
        if from == to {
            return Ok(Slice::empty());
        }
        if from > to {
            return Err(Error::OutOfRange(from));
        }
        let depth = if parents { 0 } else { a.shared_depth(to) };
        let start = a.start(depth);
        Ok(Slice {
            content: a.node(depth).content().cut(from - start, to - start),
            open_start: a.depth() - depth,
            open_end: b.depth() - depth,
        })
    }

    /// The document with a range replaced. The two sides and the slice must fit together.
    pub fn replace(&self, from: usize, to: usize, slice: &Slice) -> Result<Node, Error> {
        if from > to {
            return Err(Error::OutOfRange(from));
        }
        slice::replace(&self.resolve(from)?, &self.resolve(to)?, slice)
    }

    /// The node that starts at the position, or the text that contains it.
    pub fn node_at(&self, mut pos: usize) -> Option<&Node> {
        let mut node = self;
        loop {
            let (index, offset) = node.content().find_index(pos).ok()?;
            node = node.child(index)?;
            if offset == pos || node.is_text() {
                return Some(node);
            }
            pos -= offset + 1;
        }
    }

    /// Calls `f` on every descendant that overlaps the range, in document order: the node, its
    /// position, its parent, its index. If `f` returns false, the children of that node are
    /// skipped.
    pub fn nodes_between(
        &self,
        from: usize,
        to: usize,
        mut f: impl FnMut(&Node, usize, &Node, usize) -> bool,
    ) {
        self.content()
            .nodes_between(from, to, 0, Some(self), &mut |node, pos, parent, index| {
                f(node, pos, parent.unwrap_or(self), index)
            });
    }

    /// The text of a range, with `separator` between blocks. Leaves count as nothing.
    pub fn text_between(&self, from: usize, to: usize, separator: &str) -> String {
        self.text_with_leaves(from, to, separator, &|_| String::new())
    }

    /// The text of a range, with `separator` between blocks and the text that `leaf` gives for
    /// each leaf.
    pub fn text_with_leaves(
        &self,
        from: usize,
        to: usize,
        separator: &str,
        leaf: &dyn Fn(&Node) -> String,
    ) -> String {
        self.content().text_between(from, to, separator, leaf)
    }

    /// Visits all the nodes inside this one, with their positions. If `f` answers false, it does
    /// not enter the node.
    pub fn descendants(&self, mut f: impl FnMut(&Node, usize) -> bool) {
        self.nodes_between(0, self.content().size(), |node, pos, _, _| f(node, pos));
    }

    /// All the text inside.
    pub fn text_content(&self) -> String {
        self.text_between(0, self.content().size(), "")
    }

    /// The state of the content automaton after the first `index` children.
    pub fn content_match_at(&self, index: usize) -> Result<ContentMatch, Error> {
        self.content()
            .nodes()
            .get(..index)
            .and_then(|before| ContentMatch::start(self.def()).match_nodes(before))
            .ok_or(Error::InvalidContent(self.def().name))
    }

    /// Can the children from one index to another become `replacement`?
    pub fn can_replace(&self, from: usize, to: usize, replacement: &Fragment) -> bool {
        self.content_match_at(from)
            .ok()
            .and_then(|m| m.match_fragment(replacement))
            .and_then(|m| m.match_nodes(self.content().nodes().get(to..)?))
            .is_some_and(ContentMatch::valid_end)
            && replacement
                .iter()
                .all(|n| content::allows_marks(self.def(), n))
    }

    /// Can the children from one index to another become one node of this type?
    pub fn can_replace_with(&self, from: usize, to: usize, kind: &NodeType) -> bool {
        self.content_match_at(from)
            .ok()
            .and_then(|m| m.match_type(kind))
            .and_then(|m| m.match_nodes(self.content().nodes().get(to..)?))
            .is_some_and(ContentMatch::valid_end)
    }
}
