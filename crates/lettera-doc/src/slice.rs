//! Pieces of a document, and replacing a range with one of them.

use crate::content::{self, valid_content};
use crate::fragment::{push_node, Fragment};
use crate::node::Node;
use crate::resolve::ResolvedPos;
use crate::Error;

/// A piece cut out of a document. On each side, `open_start` and `open_end` levels of nodes are
/// open: they continue what is on that side, instead of being whole nodes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Slice {
    /// The nodes.
    pub content: Fragment,
    /// How many levels are open at the start.
    pub open_start: usize,
    /// How many levels are open at the end.
    pub open_end: usize,
}

impl Slice {
    /// Nothing.
    pub fn empty() -> Self {
        Self::default()
    }

    /// A slice of whole nodes.
    pub fn closed(content: impl Into<Fragment>) -> Self {
        Slice {
            content: content.into(),
            open_start: 0,
            open_end: 0,
        }
    }

    /// The size that the slice adds to a document: the open levels do not count.
    pub fn size(&self) -> usize {
        self.content
            .size()
            .saturating_sub(self.open_start + self.open_end)
    }

    /// A slice open as deep as possible on both sides.
    pub fn max_open(content: Fragment) -> Self {
        fn depth(content: &Fragment, side: fn(&Fragment) -> Option<&Node>) -> usize {
            let mut depth = 0;
            let mut node = side(content);
            while let Some(inner) = node.filter(|n| !n.is_leaf()) {
                depth += 1;
                node = side(inner.content());
            }
            depth
        }
        Slice {
            open_start: depth(&content, Fragment::first),
            open_end: depth(&content, Fragment::last),
            content,
        }
    }

    /// With a fragment inserted at a position. `None` if it does not fit there.
    pub(crate) fn insert_at(
        &self,
        pos: usize,
        fragment: &Fragment,
    ) -> Result<Option<Slice>, Error> {
        let content = insert_into(
            &self.content,
            pos + self.open_start,
            fragment,
            self.open_start + 1,
            self.open_end + 1,
            None,
        )?;
        Ok(content.map(|content| Slice {
            content,
            open_start: self.open_start,
            open_end: self.open_end,
        }))
    }

    /// Without what is between two positions, which must be in the same node.
    pub(crate) fn remove_between(&self, from: usize, to: usize) -> Result<Slice, Error> {
        Ok(Slice {
            content: remove_range(&self.content, from + self.open_start, to + self.open_start)?,
            open_start: self.open_start,
            open_end: self.open_end,
        })
    }
}

fn remove_range(content: &Fragment, from: usize, to: usize) -> Result<Fragment, Error> {
    const NOT_FLAT: Error = Error::DoesNotFit("the range to remove is not flat");
    let (index, offset) = content.find_index(from)?;
    let (index_to, offset_to) = content.find_index(to)?;
    let child = content.child(index);
    match child.filter(|c| offset != from && !c.is_text()) {
        None => {
            if offset_to != to && !content.child(index_to).is_some_and(Node::is_text) {
                return Err(NOT_FLAT);
            }
            Ok(content
                .cut(0, from)
                .append(&content.cut(to, content.size())))
        }
        Some(child) if index == index_to => {
            let inner = remove_range(child.content(), from - offset - 1, to - offset - 1)?;
            Ok(content.replace_child(index, child.copy(inner)))
        }
        Some(_) => Err(NOT_FLAT),
    }
}

fn insert_into(
    content: &Fragment,
    at: usize,
    insert: &Fragment,
    open_start: usize,
    open_end: usize,
    parent: Option<&Node>,
) -> Result<Option<Fragment>, Error> {
    let (index, offset) = content.find_index(at)?;
    let Some(child) = content
        .child(index)
        .filter(|c| offset != at && !c.is_text())
    else {
        let closed = open_start == 0 && open_end == 0;
        if parent.is_some_and(|p| closed && !p.can_replace(index, index, insert)) {
            return Ok(None);
        }
        let before = content.cut(0, at).append(insert);
        return Ok(Some(before.append(&content.cut(at, content.size()))));
    };
    let inner = insert_into(
        child.content(),
        at - offset - 1,
        insert,
        if index == 0 {
            open_start.saturating_sub(1)
        } else {
            0
        },
        if index + 1 == content.len() {
            open_end.saturating_sub(1)
        } else {
            0
        },
        Some(child),
    )?;
    Ok(inner.map(|inner| content.replace_child(index, child.copy(inner))))
}

pub(crate) fn replace(from: &ResolvedPos, to: &ResolvedPos, slice: &Slice) -> Result<Node, Error> {
    if slice.open_start > from.depth() {
        return Err(Error::DoesNotFit(
            "the inserted content is deeper than the insertion position",
        ));
    }
    if from.depth() + slice.open_end != to.depth() + slice.open_start {
        return Err(Error::DoesNotFit("inconsistent open depths"));
    }
    replace_outer(from, to, slice, 0)
}

fn replace_outer(
    from: &ResolvedPos,
    to: &ResolvedPos,
    slice: &Slice,
    depth: usize,
) -> Result<Node, Error> {
    let (index, node) = (from.index(depth), from.node(depth));
    if index == to.index(depth) && depth + slice.open_start < from.depth() {
        let inner = replace_outer(from, to, slice, depth + 1)?;
        Ok(node.copy(node.content().replace_child(index, inner)))
    } else if slice.content.is_empty() {
        close(node, replace_two_way(from, to, depth)?)
    } else if slice.open_start == 0
        && slice.open_end == 0
        && from.depth() == depth
        && to.depth() == depth
    {
        let content = node.content();
        let before = content.cut(0, from.parent_offset()).append(&slice.content);
        close(
            node,
            before.append(&content.cut(to.parent_offset(), content.size())),
        )
    } else {
        let (start, end) = prepare_slice(slice, from)?;
        close(node, replace_three_way(from, &start, &end, to, depth)?)
    }
}

fn check_join(main: &Node, sub: &Node) -> Result<(), Error> {
    if content::compatible(sub.def(), main.def()) {
        Ok(())
    } else {
        Err(Error::DoesNotFit("the two nodes cannot be joined"))
    }
}

/// The node at the depth on the left, if the one on the right can continue it.
fn joinable<'a>(
    before: &'a ResolvedPos,
    after: &ResolvedPos,
    depth: usize,
) -> Result<&'a Node, Error> {
    if depth > after.depth() {
        return Err(Error::DoesNotFit("inconsistent open depths"));
    }
    let node = before.node(depth);
    check_join(node, after.node(depth))?;
    Ok(node)
}

/// Adds to `target` the children at a depth between the two positions; without one of the two,
/// from the first child or to the last.
fn add_range(
    start: Option<&ResolvedPos>,
    end: Option<&ResolvedPos>,
    depth: usize,
    target: &mut Vec<Node>,
) {
    let Some(node) = end.or(start).map(|p| p.node(depth)) else {
        return;
    };
    let mut first = 0;
    if let Some(start) = start {
        first = start.index(depth);
        if start.depth() > depth {
            first += 1;
        } else if start.text_offset() > 0 {
            target_push(target, start.node_after());
            first += 1;
        }
    }
    let last = end.map_or(node.child_count(), |p| p.index(depth));
    for child in node.content().nodes().get(first..last).unwrap_or(&[]) {
        push_node(target, child.clone());
    }
    if let Some(end) = end.filter(|p| p.depth() == depth && p.text_offset() > 0) {
        target_push(target, end.node_before());
    }
}

fn target_push(target: &mut Vec<Node>, node: Option<Node>) {
    if let Some(node) = node {
        push_node(target, node);
    }
}

fn close(node: &Node, content: Fragment) -> Result<Node, Error> {
    if valid_content(node.def(), &content) {
        Ok(node.copy(content))
    } else {
        Err(Error::InvalidContent(node.def().name))
    }
}

fn replace_three_way(
    from: &ResolvedPos,
    start: &ResolvedPos,
    end: &ResolvedPos,
    to: &ResolvedPos,
    depth: usize,
) -> Result<Fragment, Error> {
    let open_start = (from.depth() > depth)
        .then(|| joinable(from, start, depth + 1))
        .transpose()?;
    let open_end = (to.depth() > depth)
        .then(|| joinable(end, to, depth + 1))
        .transpose()?;
    let mut content = Vec::new();
    add_range(None, Some(from), depth, &mut content);
    match (open_start, open_end) {
        (Some(left), Some(right)) if start.index(depth) == end.index(depth) => {
            check_join(left, right)?;
            let inner = replace_three_way(from, start, end, to, depth + 1)?;
            push_node(&mut content, close(left, inner)?);
        }
        _ => {
            if let Some(left) = open_start {
                let inner = replace_two_way(from, start, depth + 1)?;
                push_node(&mut content, close(left, inner)?);
            }
            add_range(Some(start), Some(end), depth, &mut content);
            if let Some(right) = open_end {
                let inner = replace_two_way(end, to, depth + 1)?;
                push_node(&mut content, close(right, inner)?);
            }
        }
    }
    add_range(Some(to), None, depth, &mut content);
    Ok(Fragment::raw(content))
}

fn replace_two_way(from: &ResolvedPos, to: &ResolvedPos, depth: usize) -> Result<Fragment, Error> {
    let mut content = Vec::new();
    add_range(None, Some(from), depth, &mut content);
    if from.depth() > depth {
        let node = joinable(from, to, depth + 1)?;
        let inner = replace_two_way(from, to, depth + 1)?;
        push_node(&mut content, close(node, inner)?);
    }
    add_range(Some(to), None, depth, &mut content);
    Ok(Fragment::raw(content))
}

/// The slice inside copies of the ancestors of the position, so that its edges have the same
/// depths as the document around it.
fn prepare_slice(slice: &Slice, along: &ResolvedPos) -> Result<(ResolvedPos, ResolvedPos), Error> {
    let extra = along.depth() - slice.open_start;
    let mut node = along.node(extra).copy(slice.content.clone());
    for depth in (0..extra).rev() {
        node = along.node(depth).copy(node.into());
    }
    let end = (node.content().size())
        .checked_sub(slice.open_end + extra)
        .ok_or(Error::DoesNotFit(
            "the slice is open deeper than its content",
        ))?;
    Ok((node.resolve(slice.open_start + extra)?, node.resolve(end)?))
}
