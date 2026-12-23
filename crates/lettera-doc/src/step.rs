//! The elementary changes to a document.

use lettera_model::{NodeType, Value};

use crate::content;
use crate::fragment::Fragment;
use crate::map::{Bias, Mapping, Replaced, StepMap};
use crate::mark::Mark;
use crate::node::Node;
use crate::slice::Slice;
use crate::Error;

/// An elementary change. It can be applied, undone, and moved past other changes.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Replaces a range with a slice.
    Replace {
        /// Where the range starts.
        from: usize,
        /// Where it ends.
        to: usize,
        /// What takes its place.
        slice: Slice,
        /// If true, the step fails when the range has content and not only edges of nodes.
        structure: bool,
    },
    /// Replaces a range with a slice, keeping a part of it (the gap), which moves inside the
    /// slice.
    ReplaceAround {
        /// Where the range starts.
        from: usize,
        /// Where it ends.
        to: usize,
        /// Where the part to keep starts.
        gap_from: usize,
        /// Where it ends.
        gap_to: usize,
        /// What takes the place of the rest.
        slice: Slice,
        /// Where the gap goes, in the slice.
        insert: usize,
        /// Like in `Replace`, for the two parts around the gap.
        structure: bool,
    },
    /// Adds a mark to the inline content of a range.
    AddMark {
        /// Where the range starts.
        from: usize,
        /// Where it ends.
        to: usize,
        /// The mark.
        mark: Mark,
    },
    /// Removes a mark from the inline content of a range.
    RemoveMark {
        /// Where the range starts.
        from: usize,
        /// Where it ends.
        to: usize,
        /// The mark.
        mark: Mark,
    },
    /// Several `AddMark` and `RemoveMark` together, one after the other.
    MarkSet(Vec<Step>),
    /// Sets an attribute of the node at a position.
    Attr {
        /// The position of the node.
        pos: usize,
        /// The name of the attribute.
        attr: String,
        /// The new value.
        value: Value,
    },
}

impl Step {
    /// Applies the step to a document.
    pub fn apply(&self, doc: &Node) -> Result<Node, Error> {
        const OVERWRITES: Error =
            Error::DoesNotFit("a change of structure would overwrite content");
        match self {
            Step::Replace {
                from,
                to,
                slice,
                structure,
            } => {
                if *structure && content_between(doc, *from, *to)? {
                    return Err(OVERWRITES);
                }
                doc.replace(*from, *to, slice)
            }
            Step::ReplaceAround {
                from,
                to,
                gap_from,
                gap_to,
                slice,
                insert,
                structure,
            } => {
                if *structure
                    && (content_between(doc, *from, *gap_from)?
                        || content_between(doc, *gap_to, *to)?)
                {
                    return Err(OVERWRITES);
                }
                let gap = doc.slice(*gap_from, *gap_to)?;
                if gap.open_start > 0 || gap.open_end > 0 {
                    return Err(Error::DoesNotFit("the gap is not a flat range"));
                }
                let slice = slice
                    .insert_at(*insert, &gap.content)?
                    .ok_or(Error::DoesNotFit("the content does not fit in the gap"))?;
                doc.replace(*from, *to, &slice)
            }
            Step::AddMark { from, to, mark } => map_inline(doc, *from, *to, &|node, parent| {
                if node.is_atom() && parent.def().allows_mark(mark.kind()) {
                    node.with_marks(mark.add_to(node.marks()))
                } else {
                    node.clone()
                }
            }),
            Step::RemoveMark { from, to, mark } => map_inline(doc, *from, *to, &|node, _| {
                node.with_marks(mark.remove_from(node.marks()))
            }),
            Step::MarkSet(steps) => for_each_mark(doc, steps, |_, _, _| Ok(())),
            Step::Attr { pos, attr, value } => {
                let node = doc.node_at(*pos).ok_or(Error::NoNode(*pos))?;
                let mut attrs = node.attrs().clone();
                attrs.insert(attr.as_str(), value.clone());
                if node.is_text() {
                    return Err(Error::NoNode(*pos));
                }
                let marks = node.marks().to_vec();
                let updated = Node::new(node.def(), Some(&attrs), Fragment::empty(), marks);
                let slice = Slice {
                    content: updated.into(),
                    open_start: 0,
                    open_end: usize::from(!node.is_leaf()),
                };
                doc.replace(*pos, *pos + 1, &slice)
            }
        }
    }

    /// A step on marks, at other positions.
    fn with_positions(&self, f: impl Fn(usize) -> usize) -> Step {
        let mut step = self.clone();
        if let Step::AddMark { from, to, .. } | Step::RemoveMark { from, to, .. } = &mut step {
            (*from, *to) = (f(*from), f(*to));
        }
        step
    }

    /// How the step moves the positions.
    pub fn map(&self) -> StepMap {
        match self {
            Step::Replace {
                from, to, slice, ..
            } => StepMap(vec![Replaced {
                start: *from,
                old: to - from,
                new: slice.size(),
            }]),
            Step::ReplaceAround {
                from,
                to,
                gap_from,
                gap_to,
                slice,
                insert,
                ..
            } => StepMap(vec![
                Replaced {
                    start: *from,
                    old: gap_from - from,
                    new: *insert,
                },
                Replaced {
                    start: *gap_to,
                    old: to - gap_to,
                    new: slice.size() - insert,
                },
            ]),
            _ => StepMap::default(),
        }
    }

    /// The step that undoes this one. `doc` is the document before it.
    pub fn invert(&self, doc: &Node) -> Result<Step, Error> {
        Ok(match self {
            Step::Replace {
                from, to, slice, ..
            } => Step::Replace {
                from: *from,
                to: from + slice.size(),
                slice: doc.slice(*from, *to)?,
                structure: false,
            },
            Step::ReplaceAround {
                from,
                to,
                gap_from,
                gap_to,
                slice,
                insert,
                structure,
            } => {
                let gap = gap_to - gap_from;
                Step::ReplaceAround {
                    from: *from,
                    to: from + slice.size() + gap,
                    gap_from: from + insert,
                    gap_to: from + insert + gap,
                    slice: doc
                        .slice(*from, *to)?
                        .remove_between(gap_from - from, gap_to - from)?,
                    insert: gap_from - from,
                    structure: *structure,
                }
            }
            Step::AddMark { from, to, mark } => {
                let mut steps = Vec::new();
                doc.nodes_between(*from, *to, |node, pos, _, _| {
                    if node.is_inline() && node.is_atom() {
                        let added = mark.add_to(node.marks());
                        if added != node.marks() {
                            let (from, to) = (pos.max(*from), (pos + node.size()).min(*to));
                            push_mark(&mut steps, false, from, to, mark);
                            for lost in node.marks().iter().filter(|m| !added.contains(m)) {
                                push_mark(&mut steps, true, from, to, lost);
                            }
                        }
                    }
                    true
                });
                one_or_set(steps)
            }
            Step::RemoveMark { from, to, mark } => {
                let mut steps = Vec::new();
                doc.nodes_between(*from, *to, |node, pos, _, _| {
                    if node.is_inline() && node.is_atom() && node.marks().contains(mark) {
                        let (from, to) = (pos.max(*from), (pos + node.size()).min(*to));
                        push_mark(&mut steps, true, from, to, mark);
                    }
                    true
                });
                one_or_set(steps)
            }
            // Each step is undone on the document that it found, starting from the last.
            Step::MarkSet(steps) => {
                let mut inverted = Vec::with_capacity(steps.len());
                for_each_mark(doc, steps, |step, doc, offset| {
                    let on = |step: &Step| step.with_positions(|pos| pos + offset);
                    match step.invert(doc)? {
                        // The other way round, because the whole list is reversed at the end.
                        Step::MarkSet(steps) => inverted.extend(steps.iter().rev().map(on)),
                        step => inverted.push(on(&step)),
                    }
                    Ok(())
                })?;
                inverted.reverse();
                one_or_set(inverted)
            }
            Step::Attr { pos, attr, .. } => {
                let node = doc.node_at(*pos).ok_or(Error::NoNode(*pos))?;
                Step::Attr {
                    pos: *pos,
                    attr: attr.clone(),
                    value: node.attrs().get(attr).cloned().unwrap_or(Value::Null),
                }
            }
        })
    }

    /// The same change after others have moved the document. `None` if what it changed is gone.
    pub fn rebase<M: Mapping + ?Sized>(&self, mapping: &M) -> Option<Step> {
        match self {
            Step::Replace {
                from,
                to,
                slice,
                structure,
            } => {
                let to = mapping.map_result(*to, Bias::Before);
                let from = mapping.map_result(*from, Bias::After);
                (!(from.deleted_across && to.deleted_across)).then(|| Step::Replace {
                    from: from.pos,
                    to: from.pos.max(to.pos),
                    slice: slice.clone(),
                    structure: *structure,
                })
            }
            Step::ReplaceAround {
                from,
                to,
                gap_from,
                gap_to,
                slice,
                insert,
                structure,
            } => {
                let new_from = mapping.map_result(*from, Bias::After);
                let new_to = mapping.map_result(*to, Bias::Before);
                let new_gap_from = if from == gap_from {
                    new_from.pos
                } else {
                    mapping.map(*gap_from, Bias::Before)
                };
                let new_gap_to = if to == gap_to {
                    new_to.pos
                } else {
                    mapping.map(*gap_to, Bias::After)
                };
                let gone = (new_from.deleted_across && new_to.deleted_across)
                    || new_gap_from < new_from.pos
                    || new_gap_to > new_to.pos
                    || new_gap_from > new_gap_to;
                (!gone).then(|| Step::ReplaceAround {
                    from: new_from.pos,
                    to: new_to.pos,
                    gap_from: new_gap_from,
                    gap_to: new_gap_to,
                    slice: slice.clone(),
                    insert: *insert,
                    structure: *structure,
                })
            }
            Step::AddMark { from, to, mark } | Step::RemoveMark { from, to, mark } => {
                let from = mapping.map(*from, Bias::After);
                let to = mapping.map(*to, Bias::Before);
                (from < to).then(|| {
                    mark_step(matches!(self, Step::AddMark { .. }), from, to, mark.clone())
                })
            }
            Step::MarkSet(steps) => {
                let steps: Vec<_> = steps.iter().filter_map(|s| s.rebase(mapping)).collect();
                (!steps.is_empty()).then_some(Step::MarkSet(steps))
            }
            Step::Attr { pos, attr, value } => {
                let pos = mapping.map_result(*pos, Bias::After);
                (!pos.deleted_after).then(|| Step::Attr {
                    pos: pos.pos,
                    attr: attr.clone(),
                    value: value.clone(),
                })
            }
        }
    }

    /// One step that does this one and then the other, when they touch: typing one letter after
    /// another, for example.
    pub fn merge(&self, other: &Step) -> Option<Step> {
        match (self, other) {
            (
                Step::Replace {
                    from,
                    to,
                    slice,
                    structure: false,
                },
                Step::Replace {
                    from: other_from,
                    to: other_to,
                    slice: other_slice,
                    structure: false,
                },
            ) => {
                let join = |a: &Slice, b: &Slice| {
                    if a.size() + b.size() == 0 {
                        return Slice::empty();
                    }
                    Slice {
                        content: a.content.append(&b.content),
                        open_start: a.open_start,
                        open_end: b.open_end,
                    }
                };
                if from + slice.size() == *other_from
                    && slice.open_end == 0
                    && other_slice.open_start == 0
                {
                    Some(Step::Replace {
                        from: *from,
                        to: to + (other_to - other_from),
                        slice: join(slice, other_slice),
                        structure: false,
                    })
                } else if other_to == from && slice.open_start == 0 && other_slice.open_end == 0 {
                    Some(Step::Replace {
                        from: *other_from,
                        to: *to,
                        slice: join(other_slice, slice),
                        structure: false,
                    })
                } else {
                    None
                }
            }
            (
                Step::AddMark { from, to, mark },
                Step::AddMark {
                    from: other_from,
                    to: other_to,
                    mark: other_mark,
                },
            )
            | (
                Step::RemoveMark { from, to, mark },
                Step::RemoveMark {
                    from: other_from,
                    to: other_to,
                    mark: other_mark,
                },
            ) if mark == other_mark && from <= other_to && to >= other_from => Some(mark_step(
                matches!(self, Step::AddMark { .. }),
                *from.min(other_from),
                *to.max(other_to),
                mark.clone(),
            )),
            _ => None,
        }
    }
}

pub(crate) fn mark_step(add: bool, from: usize, to: usize, mark: Mark) -> Step {
    if add {
        Step::AddMark { from, to, mark }
    } else {
        Step::RemoveMark { from, to, mark }
    }
}

/// Adds a mark step to the list, extending the last one if it continues it.
pub(crate) fn push_mark(steps: &mut Vec<Step>, add: bool, from: usize, to: usize, mark: &Mark) {
    match (steps.last_mut(), add) {
        (
            Some(Step::AddMark {
                to: end, mark: m, ..
            }),
            true,
        )
        | (
            Some(Step::RemoveMark {
                to: end, mark: m, ..
            }),
            false,
        ) if *end == from && m == mark => {
            *end = to;
            return;
        }
        _ => {}
    }
    steps.push(mark_step(add, from, to, mark.clone()));
}

pub(crate) fn one_or_set(mut steps: Vec<Step>) -> Step {
    if steps.len() == 1 {
        steps.remove(0)
    } else {
        Step::MarkSet(steps)
    }
}

/// Applies the steps of a `MarkSet`, giving each one to `f` with the document it finds. The steps
/// that touch the same child of the root, one after the other, work on that child alone, which `f`
/// sees as a document with its own positions, `offset` less than those of the step: with a step
/// for each paragraph of a novel, remaking the root every time would take too long.
fn for_each_mark(
    doc: &Node,
    steps: &[Step],
    mut f: impl FnMut(&Step, &Node, usize) -> Result<(), Error>,
) -> Result<Node, Error> {
    let mut children = doc.content().nodes().to_vec();
    let starts: Vec<usize> = children
        .iter()
        .scan(0, |pos, child| {
            let start = *pos;
            *pos += child.size();
            Some(start)
        })
        .collect();
    for step in steps {
        let range = match step {
            Step::AddMark { from, to, .. } | Step::RemoveMark { from, to, .. } => {
                Some((*from, *to))
            }
            _ => None,
        };
        // The child that holds the whole step, edges excluded.
        let inside = range
            .filter(|_| !doc.def().inline_content)
            .and_then(|(from, to)| {
                let index = starts
                    .partition_point(|&start| start < from)
                    .checked_sub(1)?;
                let (start, child) = (starts[index], children.get(index)?);
                (to < start + child.size()).then_some((index, start + 1))
            });
        if let Some((index, offset)) = inside {
            let step = step.with_positions(|pos| pos - offset);
            f(&step, &children[index], offset)?;
            children[index] = step.apply(&children[index])?;
        } else {
            let whole = doc.copy(Fragment::from_nodes(std::mem::take(&mut children)));
            f(step, &whole, 0)?;
            children = step.apply(&whole)?.content().nodes().to_vec();
        }
    }
    Ok(doc.copy(Fragment::from_nodes(children)))
}

/// The document with `f` applied to the inline nodes of a range.
fn map_inline(
    doc: &Node,
    from: usize,
    to: usize,
    f: &dyn Fn(&Node, &Node) -> Node,
) -> Result<Node, Error> {
    fn map(content: &Fragment, parent: &Node, f: &dyn Fn(&Node, &Node) -> Node) -> Fragment {
        Fragment::from_nodes(
            content
                .iter()
                .map(|child| {
                    let child = if child.content().is_empty() {
                        child.clone()
                    } else {
                        child.copy(map(child.content(), child, f))
                    };
                    if child.is_inline() {
                        f(&child, parent)
                    } else {
                        child
                    }
                })
                .collect(),
        )
    }
    let old = doc.slice(from, to)?;
    let start = doc.resolve(from)?;
    let parent = start.node(start.shared_depth(to));
    let slice = Slice {
        content: map(&old.content, parent, f),
        open_start: old.open_start,
        open_end: old.open_end,
    };
    doc.replace(from, to, &slice)
}

/// Is there anything other than edges of nodes between the two positions?
fn content_between(doc: &Node, from: usize, to: usize) -> Result<bool, Error> {
    let start = doc.resolve(from)?;
    let mut dist = to.checked_sub(from).ok_or(Error::OutOfRange(from))?;
    let mut depth = start.depth();
    while dist > 0 && depth > 0 && start.index_after(depth) == start.node(depth).child_count() {
        depth -= 1;
        dist -= 1;
    }
    let mut next = start.node(depth).child(start.index_after(depth));
    while dist > 0 {
        let Some(node) = next.filter(|n| !content::is_leaf(n.def())) else {
            return Ok(true);
        };
        debug_assert!(*node.kind() != NodeType::Text);
        next = node.content().first();
        dist -= 1;
    }
    Ok(false)
}
