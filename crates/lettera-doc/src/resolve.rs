//! Positions with their context.

use crate::fragment::Fragment;
use crate::mark::Mark;
use crate::node::Node;
use crate::Error;

#[derive(Debug, Clone)]
struct Level {
    node: Node,
    /// The index of the child at (or after) the position.
    index: usize,
    /// Where that child starts, in the document.
    offset: usize,
}

/// A position in a document, with all the nodes that contain it.
///
/// Depth 0 is the root; [`ResolvedPos::depth`] is that of the innermost node, the parent.
#[derive(Debug, Clone)]
pub struct ResolvedPos {
    pos: usize,
    parent_offset: usize,
    /// Never empty: the first level is the root.
    path: Vec<Level>,
}

impl ResolvedPos {
    pub(crate) fn new(doc: &Node, pos: usize) -> Result<Self, Error> {
        let mut path = Vec::new();
        let (mut start, mut parent_offset) = (0, pos);
        let mut node = doc;
        loop {
            let (index, offset) = node
                .content()
                .find_index(parent_offset)
                .map_err(|_| Error::OutOfRange(pos))?;
            path.push(Level {
                node: node.clone(),
                index,
                offset: start + offset,
            });
            let rest = parent_offset - offset;
            let Some(child) = node.child(index).filter(|_| rest > 0) else {
                break;
            };
            if child.is_text() {
                if !child.is_boundary(rest) {
                    return Err(Error::InsideCharacter(pos));
                }
                break;
            }
            node = child;
            parent_offset = rest - 1;
            start += offset + 1;
        }
        Ok(ResolvedPos {
            pos,
            parent_offset,
            path,
        })
    }

    /// The position.
    pub fn pos(&self) -> usize {
        self.pos
    }

    /// The depth of the parent.
    pub fn depth(&self) -> usize {
        self.path.len() - 1
    }

    /// The distance from the start of the parent.
    pub fn parent_offset(&self) -> usize {
        self.parent_offset
    }

    /// The innermost node that contains the position.
    pub fn parent(&self) -> &Node {
        self.node(self.depth())
    }

    /// The root.
    pub fn doc(&self) -> &Node {
        self.node(0)
    }

    /// The ancestor at a depth.
    pub fn node(&self, depth: usize) -> &Node {
        &self.path[depth].node
    }

    /// The index, in the ancestor at a depth, of the child that contains the position (or that
    /// follows it).
    pub fn index(&self, depth: usize) -> usize {
        self.path[depth].index
    }

    /// The index after the position in the ancestor at a depth.
    pub fn index_after(&self, depth: usize) -> usize {
        self.index(depth) + usize::from(depth != self.depth() || self.text_offset() > 0)
    }

    /// Where the content of the ancestor at a depth starts.
    pub fn start(&self, depth: usize) -> usize {
        if depth == 0 {
            0
        } else {
            self.path[depth - 1].offset + 1
        }
    }

    /// Where the content of the ancestor at a depth ends.
    pub fn end(&self, depth: usize) -> usize {
        self.start(depth) + self.node(depth).content().size()
    }

    /// The position before the ancestor at a depth (from 1; `depth() + 1` is the position itself).
    pub fn before(&self, depth: usize) -> usize {
        if depth > self.depth() {
            self.pos
        } else {
            self.start(depth).saturating_sub(1)
        }
    }

    /// The position after the ancestor at a depth (from 1; `depth() + 1` is the position itself).
    pub fn after(&self, depth: usize) -> usize {
        if depth > self.depth() {
            self.pos
        } else {
            self.before(depth) + self.node(depth).size()
        }
    }

    /// The distance from the start of the text that contains the position, or 0 between nodes.
    pub fn text_offset(&self) -> usize {
        self.pos - self.path[self.depth()].offset
    }

    /// The node after the position (what is left of the text, inside one).
    pub fn node_after(&self) -> Option<Node> {
        let child = self.parent().child(self.index(self.depth()))?;
        Some(match self.text_offset() {
            0 => child.clone(),
            offset => child.cut_text(offset, child.size()),
        })
    }

    /// The node before the position (the first part of the text, inside one).
    pub fn node_before(&self) -> Option<Node> {
        let index = self.index(self.depth());
        match self.text_offset() {
            0 => self.parent().child(index.checked_sub(1)?).cloned(),
            offset => Some(self.parent().child(index)?.cut_text(0, offset)),
        }
    }

    /// Where the child at an index of the ancestor at a depth starts.
    pub fn pos_at_index(&self, index: usize, depth: usize) -> usize {
        let before = self.node(depth).content().iter().take(index);
        self.start(depth) + before.map(Node::size).sum::<usize>()
    }

    /// The marks that a text typed here takes.
    pub fn marks(&self) -> Vec<Mark> {
        let (parent, index) = (self.parent(), self.index(self.depth()));
        if self.text_offset() > 0 {
            return parent
                .child(index)
                .map_or(Vec::new(), |n| n.marks().to_vec());
        }
        let before = index.checked_sub(1).and_then(|i| parent.child(i));
        let after = parent.child(index);
        match (before, after) {
            (Some(main), other) => inclusive_marks(main, other),
            (None, Some(main)) => inclusive_marks(main, None),
            (None, None) => Vec::new(),
        }
    }

    /// The marks of the content that follows, for a text that replaces it up to `end`. `None` if
    /// what follows is not inline.
    pub(crate) fn marks_across(&self, end: &ResolvedPos) -> Option<Vec<Mark>> {
        let after = self.parent().child(self.index(self.depth()))?;
        let next = end.parent().child(end.index(end.depth()));
        after.is_inline().then(|| inclusive_marks(after, next))
    }

    /// The depth of the innermost ancestor that also contains the other position.
    pub fn shared_depth(&self, pos: usize) -> usize {
        (1..=self.depth())
            .rev()
            .find(|&d| self.start(d) <= pos && self.end(d) >= pos)
            .unwrap_or(0)
    }

    /// The blocks around this position and the other: the range of children, in the innermost
    /// possible ancestor that satisfies `accept`.
    pub fn block_range(
        &self,
        other: &ResolvedPos,
        accept: &dyn Fn(&Node) -> bool,
    ) -> Option<NodeRange> {
        if other.pos < self.pos {
            // Like ProseMirror, the condition is not passed on when the order is reversed.
            return other.block_range(self, &|_| true);
        }
        let inner = self.parent().def().inline_content || self.pos == other.pos;
        let top = self.depth().checked_sub(usize::from(inner))?;
        (0..=top)
            .rev()
            .find(|&d| other.pos <= self.end(d) && accept(self.node(d)))
            .map(|depth| NodeRange {
                from: self.clone(),
                to: other.clone(),
                depth,
            })
    }

    /// Do the two positions have the same parent?
    pub fn same_parent(&self, other: &ResolvedPos) -> bool {
        self.pos - self.parent_offset == other.pos - other.parent_offset
    }
}

/// The marks of a node, without those that do not extend past it, unless the other side has them.
fn inclusive_marks(main: &Node, other: Option<&Node>) -> Vec<Mark> {
    main.marks()
        .iter()
        .filter(|m| m.def().inclusive || other.is_some_and(|o| o.marks().contains(m)))
        .cloned()
        .collect()
}

/// A flat range of siblings: the children of one ancestor that two positions cover.
#[derive(Debug, Clone)]
pub struct NodeRange {
    /// A position in the first node of the range.
    pub from: ResolvedPos,
    /// A position in the last one.
    pub to: ResolvedPos,
    /// The depth of the ancestor that holds the range.
    pub depth: usize,
}

impl NodeRange {
    /// Where the range starts.
    pub fn start(&self) -> usize {
        self.from.before(self.depth + 1)
    }

    /// Where the range ends.
    pub fn end(&self) -> usize {
        self.to.after(self.depth + 1)
    }

    /// The node that holds the range.
    pub fn parent(&self) -> &Node {
        self.from.node(self.depth)
    }

    /// The index of the first child.
    pub fn start_index(&self) -> usize {
        self.from.index(self.depth)
    }

    /// The index after the last child.
    pub fn end_index(&self) -> usize {
        self.to.index_after(self.depth)
    }

    /// The children of the range.
    pub(crate) fn content(&self) -> Fragment {
        self.parent()
            .content()
            .cut_by_index(self.start_index(), self.end_index())
    }
}
