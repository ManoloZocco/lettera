//! Fitting a slice into a place where it does not fit as it is.
//!
//! The nodes of the slice are placed one by one on the *frontier*: the open nodes to the left of
//! the replaced range. When a node does not go anywhere, it is opened, wrapped or dropped.

use lettera_model::{Attrs, NodeDef};

use crate::content::{self, ContentMatch};
use crate::fragment::Fragment;
use crate::node::Node;
use crate::resolve::ResolvedPos;
use crate::slice::Slice;
use crate::step::Step;
use crate::Error;

const NO_FIT: Error = Error::DoesNotFit("the content cannot be completed");

/// The step that replaces a range with a slice, adapting the slice to the place. `None` if there
/// is nothing to do.
pub(crate) fn replace_step(
    doc: &Node,
    from: usize,
    to: usize,
    slice: &Slice,
) -> Result<Option<Step>, Error> {
    if from == to && slice.size() == 0 {
        return Ok(None);
    }
    if from > to {
        return Err(Error::OutOfRange(from));
    }
    let (from, to) = (doc.resolve(from)?, doc.resolve(to)?);
    if fits_trivially(&from, &to, slice) {
        return Ok(Some(Step::Replace {
            from: from.pos(),
            to: to.pos(),
            slice: slice.clone(),
            structure: false,
        }));
    }
    Fitter::new(&from, &to, slice)?.fit()
}

pub(crate) fn fits_trivially(from: &ResolvedPos, to: &ResolvedPos, slice: &Slice) -> bool {
    slice.open_start == 0
        && slice.open_end == 0
        && from.same_parent(to)
        && from.parent().can_replace(
            from.index(from.depth()),
            to.index(to.depth()),
            &slice.content,
        )
}

struct Frontier {
    def: &'static NodeDef,
    /// `None` when the content is already past what the type allows; it is an error only if
    /// something still has to be added.
    at: Option<ContentMatch>,
}

/// How to place the next nodes.
struct Fittable {
    slice_depth: usize,
    frontier_depth: usize,
    parent: Option<Node>,
    /// The nodes to add before.
    inject: Option<Fragment>,
    /// The nodes to open around.
    wrap: Vec<&'static NodeDef>,
}

struct CloseLevel {
    depth: usize,
    fit: Fragment,
    to: ResolvedPos,
}

struct Fitter<'a> {
    from: &'a ResolvedPos,
    to: &'a ResolvedPos,
    unplaced: Slice,
    frontier: Vec<Frontier>,
    placed: Fragment,
}

impl<'a> Fitter<'a> {
    fn new(from: &'a ResolvedPos, to: &'a ResolvedPos, slice: &Slice) -> Result<Self, Error> {
        let mut frontier = Vec::with_capacity(from.depth() + 1);
        for depth in 0..=from.depth() {
            let node = from.node(depth);
            frontier.push(Frontier {
                def: node.def(),
                at: Some(node.content_match_at(from.index_after(depth))?),
            });
        }
        let mut placed = Fragment::empty();
        for depth in (1..=from.depth()).rev() {
            placed = from.node(depth).copy(placed).into();
        }
        Ok(Fitter {
            from,
            to,
            unplaced: slice.clone(),
            frontier,
            placed,
        })
    }

    fn depth(&self) -> usize {
        self.frontier.len() - 1
    }

    /// The size left to place. Signed: an empty node left open counts as minus one.
    fn unplaced_size(&self) -> isize {
        let open = self.unplaced.open_start + self.unplaced.open_end;
        self.unplaced.content.size() as isize - open as isize
    }

    fn fit(mut self) -> Result<Option<Step>, Error> {
        while self.unplaced_size() != 0 {
            if let Some(fit) = self.find_fittable() {
                self.place_nodes(fit)?;
            } else if !self.open_more() {
                self.drop_node()?;
            }
        }
        let move_inline = self.must_move_inline();
        let placed_size = self
            .placed
            .size()
            .checked_sub(self.depth() + self.from.depth());
        let target = match move_inline {
            Some(pos) => self.from.doc().resolve(pos)?,
            None => self.to.clone(),
        };
        let Some(to) = self.close(&target)? else {
            return Ok(None);
        };
        let mut content = self.placed;
        let (mut open_start, mut open_end) = (self.from.depth(), to.depth());
        while open_start > 0 && open_end > 0 && content.len() == 1 {
            let Some(only) = content.first() else { break };
            content = only.content().clone();
            open_start -= 1;
            open_end -= 1;
        }
        let slice = Slice {
            content,
            open_start,
            open_end,
        };
        if let Some(moved) = move_inline {
            return Ok(Some(Step::ReplaceAround {
                from: self.from.pos(),
                to: moved,
                gap_from: self.to.pos(),
                gap_to: self.to.end(self.to.depth()),
                slice,
                insert: placed_size.ok_or(NO_FIT)?,
                structure: false,
            }));
        }
        // No step that changes nothing.
        let changes = slice.size() > 0 || self.from.pos() != self.to.pos();
        Ok(changes.then(|| Step::Replace {
            from: self.from.pos(),
            to: to.pos(),
            slice,
            structure: false,
        }))
    }

    /// The first place, from the innermost, where the start of the slice can go: as it is, then
    /// with wrappers around.
    fn find_fittable(&self) -> Option<Fittable> {
        let mut start_depth = self.unplaced.open_start;
        let mut cur = &self.unplaced.content;
        let mut open_end = self.unplaced.open_end;
        for depth in 0..start_depth {
            let node = cur.first()?;
            if cur.len() > 1 {
                open_end = 0;
            }
            if node.def().isolating && open_end <= depth {
                start_depth = depth;
                break;
            }
            cur = node.content();
        }
        for wrapping in [false, true] {
            let top = if wrapping {
                self.unplaced.open_start
            } else {
                start_depth
            };
            for slice_depth in (0..=top).rev() {
                let parent = match slice_depth {
                    0 => None,
                    d => Some(content_at(&self.unplaced.content, d - 1)?.first()?),
                };
                let fragment = parent.map_or(&self.unplaced.content, |p| p.content());
                let first = fragment.first();
                for (frontier_depth, frontier) in self.frontier.iter().enumerate().rev() {
                    let Some(at) = frontier.at else { continue };
                    let found = |inject, wrap| {
                        Some(Fittable {
                            slice_depth,
                            frontier_depth,
                            parent: parent.cloned(),
                            inject,
                            wrap,
                        })
                    };
                    match (wrapping, first) {
                        (false, Some(first)) => {
                            if at.match_type(first.kind()).is_some() {
                                return found(None, Vec::new());
                            }
                            let before = at.fill_before(std::slice::from_ref(first), false);
                            if before.is_some() {
                                return found(before, Vec::new());
                            }
                        }
                        (false, None) => {
                            if parent.is_some_and(|p| content::compatible(frontier.def, p.def())) {
                                return found(None, Vec::new());
                            }
                        }
                        (true, Some(first)) => {
                            if let Some(wrap) = at.find_wrapping(first.kind()) {
                                return found(None, wrap);
                            }
                        }
                        (true, None) => {}
                    }
                    if parent.is_some_and(|p| at.match_type(p.kind()).is_some()) {
                        break;
                    }
                }
            }
        }
        None
    }

    /// Opens one more level of the slice. False if there is none.
    fn open_more(&mut self) -> bool {
        let slice = &self.unplaced;
        if max_open(&slice.content, Fragment::first) <= slice.open_start {
            return false;
        }
        let more =
            self.unplaced_size() > 1 && max_open(&slice.content, Fragment::last) > slice.open_end;
        self.unplaced.open_start += 1;
        self.unplaced.open_end += usize::from(more);
        true
    }

    /// Gives up on the first node.
    fn drop_node(&mut self) -> Result<(), Error> {
        let Slice {
            content,
            open_start,
            open_end,
        } = &self.unplaced;
        let (open_start, open_end) = (*open_start, *open_end);
        let inner = content_at(content, open_start).ok_or(NO_FIT)?;
        self.unplaced = if inner.len() <= 1 && open_start > 0 {
            let open_at_end = content.size() <= open_start * 2 + inner.size();
            Slice {
                content: drop_from(content, open_start - 1, 1).ok_or(NO_FIT)?,
                open_start: open_start - 1,
                open_end: if open_at_end {
                    open_start - 1
                } else {
                    open_end
                },
            }
        } else {
            Slice {
                content: drop_from(content, open_start, 1).ok_or(NO_FIT)?,
                open_start,
                open_end,
            }
        };
        Ok(())
    }

    fn place_nodes(&mut self, fit: Fittable) -> Result<(), Error> {
        let Fittable {
            slice_depth,
            frontier_depth,
            parent,
            inject,
            wrap,
        } = fit;
        while self.depth() > frontier_depth {
            self.close_frontier_node()?;
        }
        for def in wrap {
            self.open_frontier_node(def, None, Fragment::empty())?;
        }
        let slice = std::mem::take(&mut self.unplaced);
        let fragment = parent.as_ref().map_or(&slice.content, |p| p.content());
        let open_start = slice.open_start - slice_depth;
        let Frontier { def, at } = self.frontier[frontier_depth];
        let mut at = at.ok_or(NO_FIT)?;
        let mut add = Vec::new();
        if let Some(inject) = inject {
            at = at.match_fragment(&inject).ok_or(NO_FIT)?;
            add.extend(inject.iter().cloned());
        }
        // How many levels stay open at the end of the placed part. Negative when the rest of the
        // slice goes on after it.
        let mut open_end = (fragment.size() + slice_depth + slice.open_end) as isize
            - slice.content.size() as isize;
        let mut taken = 0;
        for next in fragment.iter() {
            let Some(matches) = at.match_type(next.kind()) else {
                break;
            };
            taken += 1;
            // An open node without content is dropped.
            if taken > 1 || open_start == 0 || !next.content().is_empty() {
                at = matches;
                let allowed = next
                    .marks()
                    .iter()
                    .filter(|m| def.allows_mark(m.kind()))
                    .cloned();
                add.push(close_node_start(
                    &next.with_marks(allowed.collect()),
                    if taken == 1 { open_start } else { 0 },
                    if taken == fragment.len() {
                        open_end
                    } else {
                        -1
                    },
                )?);
            }
        }
        let to_end = taken == fragment.len();
        if !to_end {
            open_end = -1;
        }
        let last = add.last().cloned();
        self.place(frontier_depth, Fragment::from_nodes(add))?;
        self.frontier[frontier_depth].at = Some(at);
        // When all the content of a node has been placed in a node of its type, that one is done.
        if to_end
            && open_end < 0
            && self.frontier.len() > 1
            && parent
                .as_ref()
                .is_some_and(|p| content::same(p.def(), self.frontier[self.depth()].def))
        {
            self.close_frontier_node()?;
        }
        let mut cur = last;
        for _ in 0..open_end {
            let Some(node) = cur else { break };
            self.frontier.push(Frontier {
                def: node.def(),
                at: Some(node.content_match_at(node.child_count())?),
            });
            cur = node.content().last().cloned();
        }
        self.unplaced = if !to_end {
            Slice {
                content: drop_from(&slice.content, slice_depth, taken).ok_or(NO_FIT)?,
                open_start: slice_depth,
                open_end: slice.open_end,
            }
        } else if slice_depth == 0 {
            Slice::empty()
        } else {
            Slice {
                content: drop_from(&slice.content, slice_depth - 1, 1).ok_or(NO_FIT)?,
                open_start: slice_depth - 1,
                open_end: if open_end < 0 {
                    slice.open_end
                } else {
                    slice_depth - 1
                },
            }
        };
        Ok(())
    }

    /// When the text after the range has to move into the last placed node: the position after
    /// its block, with all the ancestors that end there.
    fn must_move_inline(&self) -> Option<usize> {
        if !self.to.parent().is_textblock() {
            return None;
        }
        let top = &self.frontier[self.depth()];
        let mut depth = self.to.depth();
        if !content::is_textblock(top.def)
            || content_after_fits(self.to, depth, top, false).is_none()
            || (depth == self.depth()
                && self
                    .find_close_level(self.to)
                    .is_some_and(|l| l.depth == self.depth()))
        {
            return None;
        }
        let mut after = self.to.after(depth);
        while depth > 1 {
            depth -= 1;
            if after != self.to.end(depth) {
                break;
            }
            after += 1;
        }
        Some(after)
    }

    /// The innermost level at which the content after the position can continue the frontier.
    fn find_close_level(&self, to: &ResolvedPos) -> Option<CloseLevel> {
        (0..=self.depth().min(to.depth())).rev().find_map(|depth| {
            let drop_inner =
                depth < to.depth() && to.end(depth + 1) == to.pos() + (to.depth() - (depth + 1));
            let fit = content_after_fits(to, depth, &self.frontier[depth], drop_inner)?;
            let outer_fit = (0..depth).all(|d| {
                content_after_fits(to, d, &self.frontier[d], true).is_some_and(|f| f.is_empty())
            });
            let to = if drop_inner {
                to.doc().resolve(to.after(depth + 1)).ok()?
            } else {
                to.clone()
            };
            outer_fit.then_some(CloseLevel { depth, fit, to })
        })
    }

    fn close(&mut self, to: &ResolvedPos) -> Result<Option<ResolvedPos>, Error> {
        let Some(CloseLevel { depth, fit, to }) = self.find_close_level(to) else {
            return Ok(None);
        };
        while self.depth() > depth {
            self.close_frontier_node()?;
        }
        self.place(depth, fit)?;
        for d in depth + 1..=to.depth() {
            let node = to.node(d);
            let after = node.content().nodes().get(to.index(d)..).unwrap_or(&[]);
            let add = ContentMatch::start(node.def())
                .fill_before(after, true)
                .ok_or(NO_FIT)?;
            self.open_frontier_node(node.def(), Some(node.attrs()), add)?;
        }
        Ok(Some(to))
    }

    fn open_frontier_node(
        &mut self,
        def: &'static NodeDef,
        attrs: Option<&Attrs>,
        content: Fragment,
    ) -> Result<(), Error> {
        let depth = self.depth();
        let top = &mut self.frontier[depth];
        top.at = top.at.and_then(|at| at.match_type(&def.kind));
        self.place(depth, Node::new(def, attrs, content, Vec::new()).into())?;
        self.frontier.push(Frontier {
            def,
            at: Some(ContentMatch::start(def)),
        });
        Ok(())
    }

    fn close_frontier_node(&mut self) -> Result<(), Error> {
        let open = self.frontier.pop().ok_or(NO_FIT)?;
        let add = open
            .at
            .and_then(|at| at.fill_before(&[], true))
            .ok_or(NO_FIT)?;
        self.place(self.frontier.len(), add)
    }

    /// Adds content to the last node at a depth of what has been placed.
    fn place(&mut self, depth: usize, add: Fragment) -> Result<(), Error> {
        fn add_to(content: &Fragment, depth: usize, add: &Fragment) -> Option<Fragment> {
            if depth == 0 {
                return Some(content.append(add));
            }
            let last = content.last()?;
            let inner = add_to(last.content(), depth - 1, add)?;
            Some(content.replace_child(content.len() - 1, last.copy(inner)))
        }
        if !add.is_empty() {
            self.placed = add_to(&self.placed, depth, &add).ok_or(NO_FIT)?;
        }
        Ok(())
    }
}

/// Without the first `count` nodes at a depth, on the left edge.
fn drop_from(content: &Fragment, depth: usize, count: usize) -> Option<Fragment> {
    if depth == 0 {
        return Some(content.cut_by_index(count, content.len()));
    }
    let first = content.first()?;
    let inner = drop_from(first.content(), depth - 1, count)?;
    Some(content.replace_child(0, first.copy(inner)))
}

/// The content at a depth, on the left edge.
fn content_at(mut content: &Fragment, depth: usize) -> Option<&Fragment> {
    for _ in 0..depth {
        content = content.first()?.content();
    }
    Some(content)
}

/// The node with the levels open at its start completed, and those at its end too unless they
/// stay open (`open_end` > 0).
fn close_node_start(node: &Node, open_start: usize, open_end: isize) -> Result<Node, Error> {
    if open_start == 0 {
        // A container whose only child has already been placed elsewhere: ProseMirror leaves it
        // empty even when it cannot be (a table cell, for example).
        let needs_content = !ContentMatch::start(node.def()).valid_end();
        if node.content().is_empty() && open_end <= 0 && needs_content {
            let filled = content::completed(node.def(), node.content(), true);
            return Ok(node.copy(filled.ok_or(NO_FIT)?));
        }
        // The same at the end, where the slice was cut right inside a container.
        if let Some(last) = node.content().last() {
            let whole = close_node_start(last, 0, open_end - 1)?;
            if !whole.is_same(last) {
                let content = node.content();
                return Ok(node.copy(content.replace_child(content.len() - 1, whole)));
            }
        }
        return Ok(node.clone());
    }
    let mut content = node.content().clone();
    // The first level that is not open can be a container that was left empty: see above.
    if let Some(first) = content.first() {
        let open_end = if content.len() == 1 { open_end - 1 } else { 0 };
        let first = close_node_start(first, open_start - 1, open_end)?;
        content = content.replace_child(0, first);
    }
    let content = content::completed(node.def(), &content, open_end <= 0).ok_or(NO_FIT)?;
    Ok(node.copy(content))
}

/// The nodes to add so that the content after the position, at a depth, can continue a frontier.
fn content_after_fits(
    to: &ResolvedPos,
    depth: usize,
    frontier: &Frontier,
    open: bool,
) -> Option<Fragment> {
    let node = to.node(depth);
    let index = if open {
        to.index_after(depth)
    } else {
        to.index(depth)
    };
    if index == node.child_count() && !content::compatible(frontier.def, node.def()) {
        return None;
    }
    let after = node.content().nodes().get(index..)?;
    let fit = frontier.at?.fill_before(after, true)?;
    after
        .iter()
        .all(|n| content::allows_marks(frontier.def, n))
        .then_some(fit)
}

/// How many levels can be opened on a side.
fn max_open(content: &Fragment, side: fn(&Fragment) -> Option<&Node>) -> usize {
    let mut count = 0;
    let mut node = side(content);
    while let Some(inner) = node.filter(|n| !n.is_atom()) {
        count += 1;
        node = side(inner.content());
    }
    count
}

/// The levels between two depths of the slice, completed so that they are open only down to
/// `new_open`.
fn close_fragment(
    content: &Fragment,
    depth: usize,
    old_open: usize,
    new_open: usize,
    parent: Option<&Node>,
) -> Result<Fragment, Error> {
    let mut content = content.clone();
    if depth < old_open {
        let first = content.first().ok_or(NO_FIT)?;
        let inner = close_fragment(first.content(), depth + 1, old_open, new_open, Some(first))?;
        let first = first.copy(inner);
        content = content.replace_child(0, first);
    }
    if let Some(parent) = parent.filter(|_| depth > new_open) {
        content = content::completed(parent.def(), &content, true).ok_or(NO_FIT)?;
    }
    Ok(content)
}

impl Slice {
    /// The slice open at its start only down to `open`, which is not more than it is now.
    pub(crate) fn close_start(&self, open: usize) -> Result<Slice, Error> {
        Ok(Slice {
            content: close_fragment(&self.content, 0, self.open_start, open, None)?,
            open_start: open,
            open_end: self.open_end,
        })
    }
}
