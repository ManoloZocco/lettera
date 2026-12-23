//! Changes to the structure: lifting, wrapping, splitting, joining.

use lettera_model::{Attrs, NodeDef, NodeType};

use crate::content::{valid_content, ContentMatch};
use crate::fragment::Fragment;
use crate::map::{Bias, Mapping};
use crate::node::Node;
use crate::resolve::NodeRange;
use crate::slice::Slice;
use crate::step::Step;
use crate::transform::{Newlines, Transform};
use crate::Error;

/// A type with its attributes, for the nodes created by wrapping and splitting. Without
/// attributes, the defaults.
#[derive(Debug, Clone)]
pub struct Markup {
    /// The type.
    pub def: &'static NodeDef,
    /// The attributes.
    pub attrs: Option<Attrs>,
}

impl Markup {
    /// A type with the default attributes.
    pub fn new(def: &'static NodeDef) -> Self {
        Markup { def, attrs: None }
    }

    /// The type and the attributes of a node.
    pub fn of(node: &Node) -> Self {
        Markup {
            def: node.def(),
            attrs: Some(node.attrs().clone()),
        }
    }

    pub(crate) fn node(&self, content: Fragment) -> Node {
        Node::new(self.def, self.attrs.as_ref(), content, Vec::new())
    }
}

/// The depth to which the range can be lifted out of its ancestors, or `None`.
pub fn lift_target(range: &NodeRange) -> Option<usize> {
    let content = range.content();
    let (mut before, mut after) = (0, 0);
    for depth in (0..=range.depth).rev() {
        let node = range.from.node(depth);
        let index = range.from.index(depth) + before;
        let end = range.to.index_after(depth).checked_sub(after)?;
        if depth < range.depth && node.can_replace(index, end, &content) {
            return Some(depth);
        }
        let count = node.child_count();
        let empty = Fragment::empty();
        if depth == 0
            || node.def().isolating
            || !(index == 0 || node.can_replace(index, count, &empty))
            || !(end == count || node.can_replace(0, end, &empty))
        {
            return None;
        }
        if index > 0 {
            before = 1;
        }
        if end < count {
            after = 1;
        }
    }
    None
}

/// The nodes to put around the range so that it ends up inside a node of the given type, from the
/// outermost. `inner` is the range that has to fit inside, if it is not the same.
pub fn find_wrapping(range: &NodeRange, markup: Markup, inner: &NodeRange) -> Option<Vec<Markup>> {
    let (parent, start, end) = (range.parent(), range.start_index(), range.end_index());
    let kind = &markup.def.kind;
    let around = parent.content_match_at(start).ok()?.find_wrapping(kind)?;
    let outer = around.first().map_or(kind, |def| &def.kind);
    if !parent.can_replace_with(start, end, outer) {
        return None;
    }
    let content = inner.content();
    let inside = ContentMatch::start(markup.def).find_wrapping(content.first()?.kind())?;
    let last = inside.last().copied().unwrap_or(markup.def);
    if !ContentMatch::start(last)
        .match_fragment(&content)?
        .valid_end()
    {
        return None;
    }
    let mut result: Vec<_> = around.into_iter().map(Markup::new).collect();
    result.push(markup);
    result.extend(inside.into_iter().map(Markup::new));
    Some(result)
}

/// Can the node at a position be split at `depth` levels? `types` gives the types of the nodes
/// after the split, from the outermost; `None` keeps the type.
pub fn can_split(
    doc: &Node,
    pos: usize,
    depth: usize,
    types: &[Option<Markup>],
) -> Result<bool, Error> {
    let pos = doc.resolve(pos)?;
    let inner = pos.depth();
    let Some(base) = inner.checked_sub(depth) else {
        return Ok(false);
    };
    let type_at = |i: usize| types.get(i).and_then(Option::as_ref);
    let parent = pos.parent();
    let (index, count) = (pos.index(inner), parent.child_count());
    let inner_type = types
        .last()
        .and_then(Option::as_ref)
        .map_or(parent.def(), |m| m.def);
    if parent.def().isolating
        || !parent.can_replace(index, count, &Fragment::empty())
        || !valid_content(inner_type, &parent.content().cut_by_index(index, count))
    {
        return Ok(false);
    }
    for d in (base + 1..inner).rev() {
        // The level `d` is the `i`-th of the split, from the outermost.
        let i = d - base - 1;
        let node = pos.node(d);
        let (index, count) = (pos.index(d), node.child_count());
        if node.def().isolating {
            return Ok(false);
        }
        let mut rest = node.content().cut_by_index(index, count);
        if let Some(child) = type_at(i + 1) {
            rest = rest.replace_child(0, child.node(Fragment::empty()));
        }
        let after = type_at(i).map_or(node.def(), |m| m.def);
        if !node.can_replace(index + 1, count, &Fragment::empty()) || !valid_content(after, &rest) {
            return Ok(false);
        }
    }
    let index = pos.index_after(base);
    let kind = match type_at(0) {
        Some(markup) => &markup.def.kind,
        None if depth == 0 => return Ok(false),
        None => pos.node(base + 1).kind(),
    };
    Ok(pos.node(base).can_replace_with(index, index, kind))
}

/// Can the second node continue the first, with line breaks and newlines turned into each other?
fn joinable(a: Option<&Node>, b: Option<&Node>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    if a.is_leaf() {
        return false;
    }
    let linebreak = lettera_model::schema().linebreak();
    let Ok(mut at) = a.content_match_at(a.child_count()) else {
        return false;
    };
    for child in b.content().iter() {
        let kind = if child.kind() == linebreak {
            &NodeType::Text
        } else {
            child.kind()
        };
        match at.match_type(kind) {
            Some(next) if crate::content::allows_marks(a.def(), child) => at = next,
            _ => return false,
        }
    }
    at.valid_end()
}

/// Can the two nodes around a position be joined?
pub fn can_join(doc: &Node, pos: usize) -> Result<bool, Error> {
    let pos = doc.resolve(pos)?;
    let index = pos.index(pos.depth());
    Ok(
        joinable(pos.node_before().as_ref(), pos.node_after().as_ref())
            && pos
                .parent()
                .can_replace(index, index + 1, &Fragment::empty()),
    )
}

/// The nearest position, going out from the given one, where two blocks that are not text can be
/// joined.
pub fn join_point(doc: &Node, pos: usize, side: Bias) -> Result<Option<usize>, Error> {
    let start = doc.resolve(pos)?;
    let mut at = pos;
    for d in (0..=start.depth()).rev() {
        let (node, mut index) = (start.node(d), start.index(d));
        let (before, after) = if d == start.depth() {
            (start.node_before(), start.node_after())
        } else if side == Bias::After {
            index += 1;
            (Some(start.node(d + 1).clone()), node.child(index).cloned())
        } else {
            (
                index.checked_sub(1).and_then(|i| node.child(i)).cloned(),
                Some(start.node(d + 1).clone()),
            )
        };
        if before.as_ref().is_some_and(|n| !n.is_textblock())
            && joinable(before.as_ref(), after.as_ref())
            && node.can_replace(index, index + 1, &Fragment::empty())
        {
            return Ok(Some(at));
        }
        if d > 0 {
            at = if side == Bias::Before {
                start.before(d)
            } else {
                start.after(d)
            };
        }
    }
    Ok(None)
}

/// The nearest position where a node of a type can go: the given one, or the edge of the ancestors
/// if the position is at their edge.
pub fn insert_point(doc: &Node, pos: usize, kind: &NodeType) -> Result<Option<usize>, Error> {
    let start = doc.resolve(pos)?;
    let inner = start.depth();
    let index = start.index(inner);
    if start.parent().can_replace_with(index, index, kind) {
        return Ok(Some(pos));
    }
    if start.parent_offset() == 0 {
        for d in (0..inner).rev() {
            let index = start.index(d);
            if start.node(d).can_replace_with(index, index, kind) {
                return Ok(Some(start.before(d + 1)));
            }
            if index > 0 {
                return Ok(None);
            }
        }
    }
    if start.parent_offset() == start.parent().content().size() {
        for d in (0..inner).rev() {
            let index = start.index_after(d);
            if start.node(d).can_replace_with(index, index, kind) {
                return Ok(Some(start.after(d + 1)));
            }
            if index < start.node(d).child_count() {
                return Ok(None);
            }
        }
    }
    Ok(None)
}

/// The nearest position where a slice can be dropped.
pub fn drop_point(doc: &Node, pos: usize, slice: &Slice) -> Result<Option<usize>, Error> {
    let start = doc.resolve(pos)?;
    if slice.content.is_empty() {
        return Ok(Some(pos));
    }
    let mut content = &slice.content;
    for _ in 0..slice.open_start {
        match content.first() {
            Some(first) => content = first.content(),
            None => return Ok(None),
        }
    }
    let wrap_too = slice.open_start == 0 && slice.size() > 0;
    for wrapping in [false, true] {
        if wrapping && !wrap_too {
            break;
        }
        for d in (0..=start.depth()).rev() {
            let sides: &[Option<Bias>] = if d == start.depth() {
                &[None]
            } else if pos * 2 <= start.start(d + 1) + start.end(d + 1) {
                &[Some(Bias::Before), Some(Bias::After)]
            } else {
                &[Some(Bias::After), Some(Bias::Before)]
            };
            for side in sides {
                let at = start.index(d) + usize::from(*side == Some(Bias::After));
                let parent = start.node(d);
                let fits = if wrapping {
                    let wrap = content
                        .first()
                        .and_then(|n| parent.content_match_at(at).ok()?.find_wrapping(n.kind()));
                    wrap.and_then(|w| w.first().copied())
                        .is_some_and(|def| parent.can_replace_with(at, at, &def.kind))
                } else {
                    parent.can_replace(at, at, content)
                };
                if fits {
                    return Ok(Some(match side {
                        None => pos,
                        Some(Bias::Before) => start.before(d + 1),
                        Some(Bias::After) => start.after(d + 1),
                    }));
                }
            }
        }
    }
    Ok(None)
}

impl Transform {
    /// Lifts a range out of its ancestors, up to the depth `target` (see [`lift_target`]).
    pub fn lift(&mut self, range: &NodeRange, target: usize) -> Result<(), Error> {
        let NodeRange { from, to, depth } = range;
        let (gap_from, gap_to) = (range.start(), range.end());
        let (mut start, mut end) = (gap_from, gap_to);
        let (mut before, mut open_start) = (Fragment::empty(), 0);
        let (mut after, mut open_end) = (Fragment::empty(), 0);
        for d in (target + 1..=*depth).rev() {
            if open_start > 0 || from.index(d) > 0 {
                before = from.node(d).copy(before).into();
                open_start += 1;
            } else {
                start -= 1;
            }
            if open_end > 0 || to.after(d + 1) < to.end(d) {
                after = to.node(d).copy(after).into();
                open_end += 1;
            } else {
                end += 1;
            }
        }
        let insert = before.size() - open_start;
        self.step(Step::ReplaceAround {
            from: start,
            to: end,
            gap_from,
            gap_to,
            slice: Slice {
                content: before.append(&after),
                open_start,
                open_end,
            },
            insert,
            structure: true,
        })
    }

    /// Puts a range inside new nodes, from the outermost (see [`find_wrapping`]).
    pub fn wrap(&mut self, range: &NodeRange, wrappers: &[Markup]) -> Result<(), Error> {
        let mut content = Fragment::empty();
        for wrapper in wrappers.iter().rev() {
            let complete = ContentMatch::start(wrapper.def)
                .match_fragment(&content)
                .is_some_and(ContentMatch::valid_end);
            if !content.is_empty() && !complete {
                return Err(Error::InvalidContent(wrapper.def.name));
            }
            content = wrapper.node(content).into();
        }
        let (from, to) = (range.start(), range.end());
        self.step(Step::ReplaceAround {
            from,
            to,
            gap_from: from,
            gap_to: to,
            slice: Slice::closed(content),
            insert: wrappers.len(),
            structure: true,
        })
    }

    /// Splits the node at a position, and `depth - 1` of its ancestors. `types` as in
    /// [`can_split`].
    pub fn split(
        &mut self,
        pos: usize,
        depth: usize,
        types: &[Option<Markup>],
    ) -> Result<(), Error> {
        let at = self.doc().resolve(pos)?;
        let (mut before, mut after) = (Fragment::empty(), Fragment::empty());
        for i in (0..depth).rev() {
            let level = (at.depth() + i + 1).checked_sub(depth);
            let node = at.node(level.ok_or(Error::OutOfRange(pos))?);
            before = node.copy(before).into();
            after = match types.get(i).and_then(Option::as_ref) {
                Some(markup) => markup.node(after).into(),
                None => node.copy(after).into(),
            };
        }
        self.step(Step::Replace {
            from: pos,
            to: pos,
            slice: Slice {
                content: before.append(&after),
                open_start: depth,
                open_end: depth,
            },
            structure: true,
        })
    }

    /// Joins the nodes around a position, and `depth - 1` levels inside them.
    pub fn join(&mut self, pos: usize, depth: usize) -> Result<(), Error> {
        let left = pos.checked_sub(depth).ok_or(Error::OutOfRange(pos))?;
        let before = self.doc().resolve(left)?;
        let def = before.parent().def();
        let inline = def.inline_content;
        let how = Newlines::for_type(def);
        let since = self.steps().len();
        if inline {
            if how == Newlines::FromBreaks {
                let after = self.doc().resolve(pos + depth)?;
                let start = after.before(after.depth());
                self.convert_newlines(after.parent(), start, since, how)?;
            }
            let at = before
                .parent()
                .content_match_at(before.index(before.depth()))?;
            self.clear_incompatible(pos + depth - 1, def, at, how == Newlines::ToSpaces)?;
        }
        let from = self.maps()[since..].map(left, Bias::After);
        let to = self.maps()[since..].map(pos + depth, Bias::Before);
        self.step(Step::Replace {
            from,
            to,
            slice: Slice::empty(),
            structure: true,
        })?;
        if inline && how == Newlines::ToBreaks {
            let full = self.doc().resolve(from)?;
            let start = full.before(full.depth());
            let since = self.steps().len();
            self.convert_newlines(full.parent(), start, since, how)?;
        }
        Ok(())
    }
}
