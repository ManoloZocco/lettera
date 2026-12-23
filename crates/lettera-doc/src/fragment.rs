//! A sequence of sibling nodes.

use std::sync::Arc;

use crate::node::{utf16_len, Node};
use crate::Error;

/// The children of a node. Immutable: every change gives a new fragment, which shares the nodes
/// with the old one. Two adjacent texts with the same marks are always one node.
#[derive(Debug, Clone, Default)]
pub struct Fragment {
    /// `None` when empty, so that leaves do not allocate.
    nodes: Option<Arc<[Node]>>,
    size: usize,
}

impl PartialEq for Fragment {
    fn eq(&self, other: &Self) -> bool {
        self.size == other.size
            && match (&self.nodes, &other.nodes) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b) || a == b,
                (None, None) => true,
                _ => false,
            }
    }
}

impl From<Node> for Fragment {
    fn from(node: Node) -> Self {
        Fragment::raw(vec![node])
    }
}

/// Adds a node to the list, joining it to the last one if they are texts with the same marks.
pub(crate) fn push_node(target: &mut Vec<Node>, node: Node) {
    if let (Some(text), Some(last)) = (node.text(), target.last_mut()) {
        if let Some(before) = last.text().filter(|_| last.same_markup(&node)) {
            let joined = [before, text].concat();
            *last = last.with_text(joined);
            return;
        }
    }
    target.push(node);
}

impl Fragment {
    /// The empty fragment.
    pub fn empty() -> Self {
        Self::default()
    }

    /// A fragment of the given nodes, joining adjacent texts.
    pub fn from_nodes(nodes: Vec<Node>) -> Self {
        let mut joined = Vec::with_capacity(nodes.len());
        for node in nodes {
            push_node(&mut joined, node);
        }
        Self::raw(joined)
    }

    /// Without joining: the caller knows that there is nothing to join.
    pub(crate) fn raw(nodes: Vec<Node>) -> Self {
        let size = nodes.iter().map(Node::size).sum();
        Fragment {
            nodes: (!nodes.is_empty()).then(|| nodes.into()),
            size,
        }
    }

    /// The nodes.
    pub fn nodes(&self) -> &[Node] {
        self.nodes.as_deref().unwrap_or(&[])
    }

    /// The nodes, one by one.
    pub fn iter(&self) -> std::slice::Iter<'_, Node> {
        self.nodes().iter()
    }

    /// The size in positions: the sum of the sizes of the nodes.
    pub fn size(&self) -> usize {
        self.size
    }

    /// How many nodes.
    pub fn len(&self) -> usize {
        self.nodes().len()
    }

    /// True if there are no nodes.
    pub fn is_empty(&self) -> bool {
        self.nodes.is_none()
    }

    /// The node at an index.
    pub fn child(&self, index: usize) -> Option<&Node> {
        self.nodes().get(index)
    }

    /// The first node.
    pub fn first(&self) -> Option<&Node> {
        self.nodes().first()
    }

    /// The last node.
    pub fn last(&self) -> Option<&Node> {
        self.nodes().last()
    }

    /// This fragment followed by the other.
    pub fn append(&self, other: &Fragment) -> Fragment {
        if other.is_empty() {
            return self.clone();
        }
        if self.is_empty() {
            return other.clone();
        }
        let mut nodes = Vec::with_capacity(self.len() + other.len());
        nodes.extend_from_slice(self.nodes());
        let mut rest = other.iter().cloned();
        if let Some(first) = rest.next() {
            push_node(&mut nodes, first);
        }
        nodes.extend(rest);
        Fragment::raw(nodes)
    }

    /// The part between two positions. The nodes that the edges cross are cut.
    pub(crate) fn cut(&self, from: usize, to: usize) -> Fragment {
        if from == 0 && to >= self.size {
            return self.clone();
        }
        let mut nodes = Vec::new();
        let mut pos = 0;
        for child in self.iter() {
            if pos >= to || to <= from {
                break;
            }
            let end = pos + child.size();
            if end > from {
                nodes.push(if pos >= from && end <= to {
                    child.clone()
                } else if child.is_text() {
                    child.cut_text(from.saturating_sub(pos), to - pos)
                } else {
                    child.copy(child.content().cut(
                        from.saturating_sub(pos + 1),
                        (to - pos - 1).min(child.content().size()),
                    ))
                });
            }
            pos = end;
        }
        Fragment::raw(nodes)
    }

    /// From one index to another (excluded).
    pub(crate) fn cut_by_index(&self, from: usize, to: usize) -> Fragment {
        if from == 0 && to == self.len() {
            return self.clone();
        }
        Fragment::raw(self.nodes().get(from..to).unwrap_or(&[]).to_vec())
    }

    /// With the node at the index replaced. Out of range, nothing changes.
    pub(crate) fn replace_child(&self, index: usize, node: Node) -> Fragment {
        let mut nodes = self.nodes().to_vec();
        if let Some(slot) = nodes.get_mut(index) {
            *slot = node;
        }
        Fragment::raw(nodes)
    }

    /// The index of the child that contains (or starts at) the position, and where it starts.
    pub(crate) fn find_index(&self, pos: usize) -> Result<(usize, usize), Error> {
        if pos == 0 {
            return Ok((0, 0));
        }
        if pos == self.size {
            return Ok((self.len(), pos));
        }
        let mut start = 0;
        for (i, child) in self.iter().enumerate() {
            let end = start + child.size();
            if end == pos {
                return Ok((i + 1, end));
            }
            if end > pos {
                return Ok((i, start));
            }
            start = end;
        }
        Err(Error::OutOfRange(pos))
    }

    /// Calls `f` on every node that overlaps the range, in document order: the node, its position
    /// (plus `offset`), its parent if known, its index. If `f` returns false, the children of
    /// that node are skipped.
    pub(crate) fn nodes_between<F>(
        &self,
        from: usize,
        to: usize,
        offset: usize,
        parent: Option<&Node>,
        f: &mut F,
    ) where
        F: FnMut(&Node, usize, Option<&Node>, usize) -> bool,
    {
        let mut pos = 0;
        for (i, child) in self.iter().enumerate() {
            if pos >= to {
                break;
            }
            let end = pos + child.size();
            if end > from && f(child, offset + pos, parent, i) && !child.content().is_empty() {
                let start = pos + 1;
                child.content().nodes_between(
                    from.saturating_sub(start),
                    child.content().size().min(to.saturating_sub(start)),
                    offset + start,
                    Some(child),
                    f,
                );
            }
            pos = end;
        }
    }

    /// The first position where the two fragments differ, or `None` if they are equal.
    pub fn diff_start(&self, other: &Fragment, mut pos: usize) -> Option<usize> {
        for i in 0.. {
            let (a, b) = match (self.child(i), other.child(i)) {
                (Some(a), Some(b)) => (a, b),
                (None, None) => return None,
                _ => return Some(pos),
            };
            if !a.is_same(b) {
                if !a.same_markup(b) {
                    return Some(pos);
                }
                if let (Some(x), Some(y)) = (a.text(), b.text()) {
                    if x != y {
                        let same = x.chars().zip(y.chars()).take_while(|(x, y)| x == y);
                        return Some(pos + same.map(|(c, _)| c.len_utf16()).sum::<usize>());
                    }
                }
                if let Some(inner) = a.content().diff_start(b.content(), pos + 1) {
                    return Some(inner);
                }
            }
            pos += a.size();
        }
        None
    }

    /// The last position where the two fragments differ, in each of the two, or `None` if they
    /// are equal. `pos_a` and `pos_b` are the positions of their ends.
    pub fn diff_end(
        &self,
        other: &Fragment,
        mut pos_a: usize,
        mut pos_b: usize,
    ) -> Option<(usize, usize)> {
        let (mut left, mut right) = (self.iter().rev(), other.iter().rev());
        loop {
            let (a, b) = match (left.next(), right.next()) {
                (Some(a), Some(b)) => (a, b),
                (None, None) => return None,
                _ => return Some((pos_a, pos_b)),
            };
            if !a.is_same(b) {
                if !a.same_markup(b) {
                    return Some((pos_a, pos_b));
                }
                if let (Some(x), Some(y)) = (a.text(), b.text()) {
                    if x != y {
                        let same = x.chars().rev().zip(y.chars().rev());
                        let same: usize = same
                            .take_while(|(x, y)| x == y)
                            .map(|(c, _)| c.len_utf16())
                            .sum();
                        return Some((pos_a - same, pos_b - same));
                    }
                }
                if let Some(inner) =
                    a.content()
                        .diff_end(b.content(), pos_a.wrapping_sub(1), pos_b.wrapping_sub(1))
                {
                    return Some(inner);
                }
            }
            pos_a = pos_a.wrapping_sub(a.size());
            pos_b = pos_b.wrapping_sub(b.size());
        }
    }

    /// The text of the range, with `separator` between blocks and `leaf` for the leaves.
    pub(crate) fn text_between(
        &self,
        from: usize,
        to: usize,
        separator: &str,
        leaf: &dyn Fn(&Node) -> String,
    ) -> String {
        let mut out = String::new();
        let mut first = true;
        self.nodes_between(from, to, 0, None, &mut |node, pos, _, _| {
            let text = if let Some(text) = node.text() {
                debug_assert_eq!(utf16_len(text), node.size());
                node.cut_text(from.saturating_sub(pos), to - pos)
                    .text()
                    .unwrap_or_default()
                    .to_owned()
            } else if node.is_leaf() {
                leaf(node)
            } else {
                String::new()
            };
            if node.is_textblock() || (node.is_block() && node.is_leaf() && !text.is_empty()) {
                if first {
                    first = false;
                } else {
                    out.push_str(separator);
                }
            }
            out.push_str(&text);
            true
        });
        out
    }
}
