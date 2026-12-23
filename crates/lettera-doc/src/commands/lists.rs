//! Commands on lists.

use lettera_model::{Attrs, NodeDef, NodeType};

use super::{find_ancestor, marks_kept_on_split, split_attrs, Done};
use crate::content::valid_content;
use crate::fragment::Fragment;
use crate::map::{Bias, Mapping};
use crate::node::Node;
use crate::resolve::NodeRange;
use crate::selection::Selection;
use crate::slice::Slice;
use crate::state::Transaction;
use crate::step::Step;
use crate::structure::{can_join, can_split, find_wrapping, lift_target, Markup};
use crate::Error;

fn is_list(node: &Node) -> bool {
    node.def().in_group("list")
}

/// The selected items, if they are of the given type.
fn item_range(tr: &Transaction, item: &NodeType) -> Result<Option<NodeRange>, Error> {
    let (from, to) = tr.selection_ends()?;
    Ok(from.block_range(&to, &|n| {
        n.content().first().is_some_and(|c| c.kind() == item)
    }))
}

/// Puts the selected blocks in a list, one per item. At the start of an item, they go in a list
/// inside the item before.
pub fn wrap_in_list(tr: &mut Transaction, list: &Markup) -> Done {
    let (from, to) = tr.selection_ends()?;
    let Some(range) = from.block_range(&to, &|_| true) else {
        return Ok(false);
    };
    let depth = range.depth;
    let (mut outer, mut inner, mut join) = (range.clone(), range.clone(), false);
    if depth >= 2
        && crate::content::compatible(range.from.node(depth - 1).def(), list.def)
        && range.start_index() == 0
    {
        if range.from.index(depth - 1) == 0 {
            return Ok(false);
        }
        let insert = tr.doc().resolve(range.start() - 2)?;
        outer = NodeRange {
            from: insert.clone(),
            to: insert,
            depth,
        };
        if range.end_index() < range.parent().child_count() {
            inner = NodeRange {
                from: range.from.clone(),
                to: tr.doc().resolve(range.to.end(depth))?,
                depth,
            };
        }
        join = true;
    }
    let Some(around) = find_wrapping(&outer, list.clone(), &inner) else {
        return Ok(false);
    };
    let mut content = Fragment::empty();
    for wrapper in around.iter().rev() {
        content = wrapper.node(content).into();
    }
    let (start, end) = (inner.start(), inner.end());
    let from = start - if join { 2 } else { 0 };
    tr.step(Step::ReplaceAround {
        from,
        to: end,
        gap_from: start,
        gap_to: end,
        slice: Slice::closed(content),
        insert: around.len(),
        structure: true,
    })?;
    // One item for each block.
    let found = around.iter().rposition(|m| m.def.kind == list.def.kind);
    let split_depth = around.len() - found.map_or(0, |i| i + 1);
    let mut split = from + around.len();
    let (first, last) = (inner.start_index(), inner.end_index());
    for i in first..last {
        if i > first && split_depth > 0 && can_split(tr.doc(), split, split_depth, &[])? {
            tr.split(split, split_depth, &[])?;
            split += 2 * split_depth;
        }
        split += inner.parent().child(i).map_or(0, Node::size);
    }
    Ok(true)
}

/// Enter in an item: a new item after it. In an empty last item of an inner list, the new item is
/// in the outer one; in the others, the command leaves the key to those that follow.
pub fn split_list_item(tr: &mut Transaction, item: &'static NodeDef) -> Done {
    let (from, to) = tr.selection_ends()?;
    let depth = from.depth();
    let block_selected = matches!(tr.selection(), Selection::Node(pos)
        if tr.doc().node_at(pos).is_some_and(Node::is_block));
    if block_selected || depth < 2 || !from.same_parent(&to) {
        return Ok(false);
    }
    let old_item = from.node(depth - 1);
    if old_item.kind() != &item.kind {
        return Ok(false);
    }
    let start = crate::ContentMatch::start(item);
    let next_attrs = split_attrs(from.parent());
    if from.parent().content().is_empty() && old_item.child_count() == from.index_after(depth - 1) {
        if depth < 4
            || from.node(depth - 3).kind() != &item.kind
            || from.index(depth - 2) + 1 != from.node(depth - 2).child_count()
        {
            return Ok(false);
        }
        let mut wrap = Fragment::empty();
        let depth_before = if from.index(depth - 1) > 0 {
            1
        } else if from.index(depth - 2) > 0 {
            2
        } else {
            3
        };
        for d in (depth - 3..=depth - depth_before).rev() {
            wrap = from.node(d).copy(wrap).into();
        }
        let depth_after = if from.index_after(depth - 2) < from.node(depth - 2).child_count() {
            1
        } else if from.index_after(depth - 3) < from.node(depth - 3).child_count() {
            2
        } else {
            3
        };
        let next = start
            .default_type()
            .and_then(|def| Node::create_and_fill(def, Some(&next_attrs), Fragment::empty()));
        let next = next.map_or(Fragment::empty(), Fragment::from);
        let new_item = Node::create_and_fill(item, None, next);
        wrap = wrap.append(&new_item.map_or(Fragment::empty(), Fragment::from));
        let begin = from.before(depth + 1 - depth_before);
        return tr.attempt(|tr| {
            let slice = Slice {
                content: wrap,
                open_start: 4 - depth_before,
                open_end: 0,
            };
            tr.replace(begin, from.after(depth - depth_after), &slice)?;
            let mut empty = None;
            let size = tr.doc().content().size();
            tr.doc().nodes_between(begin, size, |node, pos, _, _| {
                if empty.is_none() && node.is_textblock() && node.content().is_empty() {
                    empty = Some(pos + 1);
                }
                empty.is_none()
            });
            if let Some(pos) = empty {
                let near = Selection::near(&tr.doc().resolve(pos)?, Bias::After);
                tr.set_selection(near)?;
            }
            Ok(true)
        });
    }
    let marks = marks_kept_on_split(tr)?;
    let at_end = to.pos() == from.end(depth);
    let next = start.default_type().filter(|_| at_end).map(|def| Markup {
        def,
        attrs: Some(next_attrs),
    });
    let item_attrs = split_attrs(old_item);
    let at_start = from.parent_offset() == 0 && from.index(depth - 1) == 0;
    // At the start of an item, the new one is the empty one before it.
    let trailing = if at_start {
        old_item.attrs().clone()
    } else {
        item_attrs.clone()
    };
    let types = [
        Some(Markup {
            def: item,
            attrs: Some(trailing),
        }),
        next,
    ];
    tr.attempt(|tr| {
        tr.delete(from.pos(), to.pos())?;
        if !can_split(tr.doc(), from.pos(), 2, &[])? {
            return Ok(false);
        }
        tr.split(from.pos(), 2, &types)?;
        if at_start {
            tr.set_node_markup(from.before(depth - 1), None, Some(&item_attrs))?;
        }
        if let Some(marks) = marks {
            tr.ensure_marks(marks)?;
        }
        Ok(true)
    })
}

/// Shift+Tab: moves the selected items to the outer list, or out of the list if there is none.
pub fn lift_list_item(tr: &mut Transaction, item: &NodeType) -> Done {
    let Some(range) = item_range(tr, item)? else {
        return Ok(false);
    };
    let nested = range
        .depth
        .checked_sub(1)
        .is_some_and(|d| range.from.node(d).kind() == item);
    tr.attempt(|tr| {
        if nested {
            lift_to_outer_list(tr, range)
        } else {
            lift_out_of_list(tr, &range)
        }
    })
}

fn lift_to_outer_list(tr: &mut Transaction, mut range: NodeRange) -> Done {
    let since = tr.steps().len();
    let (end, end_of_list) = (range.end(), range.to.end(range.depth));
    if end < end_of_list {
        // The items that follow become children of the last one lifted.
        let last = range.parent().child(range.end_index() - 1);
        let Some(last) = last else { return Ok(false) };
        let list = range.parent().copy(Fragment::empty());
        let wrapper = Node::new(last.def(), None, list.into(), Vec::new());
        tr.step(Step::ReplaceAround {
            from: end - 1,
            to: end_of_list,
            gap_from: end,
            gap_to: end_of_list,
            slice: Slice {
                content: wrapper.into(),
                open_start: 1,
                open_end: 0,
            },
            insert: 1,
            structure: true,
        })?;
        range = NodeRange {
            from: tr.doc().resolve(range.from.pos())?,
            to: tr.doc().resolve(end_of_list)?,
            depth: range.depth,
        };
    }
    let Some(target) = lift_target(&range) else {
        return Ok(false);
    };
    tr.lift(&range, target)?;
    let after = tr.maps()[since..].map(end, Bias::Before) - 1;
    let at = tr.doc().resolve(after)?;
    let same_kind = match (at.node_before(), at.node_after()) {
        (Some(before), Some(after)) => before.kind() == after.kind(),
        _ => false,
    };
    if same_kind && can_join(tr.doc(), after)? {
        tr.join(after, 1)?;
    }
    Ok(true)
}

fn lift_out_of_list(tr: &mut Transaction, range: &NodeRange) -> Done {
    let since = tr.steps().len();
    let list = range.parent();
    // Join the items into one.
    let mut pos = range.end();
    for i in (range.start_index() + 1..range.end_index()).rev() {
        pos -= list.child(i).map_or(0, Node::size);
        tr.delete(pos - 1, pos + 1)?;
    }
    let start = tr.doc().resolve(range.start())?;
    let Some(item) = start.node_after() else {
        return Ok(false);
    };
    if tr.mapped(since, range.end()) != range.start() + item.size() {
        return Ok(false);
    }
    let at_start = range.start_index() == 0;
    let at_end = range.end_index() == list.child_count();
    let Some(outer) = start.depth().checked_sub(1) else {
        return Ok(false);
    };
    let (parent, index) = (start.node(outer), start.index(outer));
    let rest = if at_end {
        Fragment::empty()
    } else {
        list.clone().into()
    };
    let content = item.content().append(&rest);
    if !parent.can_replace(index + usize::from(!at_start), index + 1, &content) {
        return Ok(false);
    }
    let edge = |at_edge: bool| {
        if at_edge {
            Fragment::empty()
        } else {
            list.copy(Fragment::empty()).into()
        }
    };
    let (from, to) = (start.pos(), start.pos() + item.size());
    tr.step(Step::ReplaceAround {
        from: from - usize::from(at_start),
        to: to + usize::from(at_end),
        gap_from: from + 1,
        gap_to: to - 1,
        slice: Slice {
            content: edge(at_start).append(&edge(at_end)),
            open_start: usize::from(!at_start),
            open_end: usize::from(!at_end),
        },
        insert: usize::from(!at_start),
        structure: false,
    })?;
    Ok(true)
}

/// Tab: moves the selected items into the item before them.
pub fn sink_list_item(tr: &mut Transaction, item: &NodeType) -> Done {
    let Some(range) = item_range(tr, item)? else {
        return Ok(false);
    };
    let list = range.parent();
    let before = range.start_index().checked_sub(1);
    let Some(before) = before.and_then(|i| list.child(i)) else {
        return Ok(false);
    };
    if before.kind() != item {
        return Ok(false);
    }
    // If the item before already ends with a list of the same type, the items go there.
    let nested = before.content().last().filter(|n| n.kind() == list.kind());
    let inner = nested.and_then(|n| n.content().last());
    let empty = |def, content| Node::new(def, None, content, Vec::new());
    let inner = inner.map_or(Fragment::empty(), |n| {
        empty(n.def(), Fragment::empty()).into()
    });
    let open = if nested.is_some() { 3 } else { 1 };
    let content = empty(before.def(), empty(list.def(), inner).into());
    let (start, end) = (range.start(), range.end());
    tr.step(Step::ReplaceAround {
        from: start - open,
        to: end,
        gap_from: start,
        gap_to: end,
        slice: Slice {
            content: content.into(),
            open_start: open,
            open_end: 0,
        },
        insert: 1,
        structure: true,
    })?;
    Ok(true)
}

/// Joins the list around the cursor to the ones next to it, if they are of the same type.
fn join_lists(tr: &mut Transaction, list: &NodeType) -> Result<(), Error> {
    for side in [Bias::Before, Bias::After] {
        let (from, _) = tr.selection_ends()?;
        let Some(depth) = find_ancestor(&from, |n| n.kind() == list) else {
            return Ok(());
        };
        let pos = match side {
            Bias::Before => from.before(depth),
            Bias::After => from.after(depth),
        };
        let at = tr.doc().resolve(pos)?;
        let (Some(before), Some(after)) = (at.node_before(), at.node_after()) else {
            continue;
        };
        // Numbered with letters and numbered with figures are two different lists.
        let numbering = |n: &Node| {
            let kind = n.attrs().get("type").cloned();
            kind.filter(|v| *v != lettera_model::Value::Null)
                .filter(|v| *v != lettera_model::Value::String("1".to_owned()))
        };
        if before.kind() == after.kind()
            && numbering(&before) == numbering(&after)
            && can_join(tr.doc(), pos)?
        {
            tr.join(pos, 1)?;
        }
    }
    Ok(())
}

/// Turns the selected blocks into a list, or the list into another type, or the items back into
/// paragraphs if the list already is of this type.
pub fn toggle_list(tr: &mut Transaction, list: &Markup, item: &'static NodeDef) -> Done {
    let (from, to) = tr.selection_ends()?;
    let Some(range) = from.block_range(&to, &|_| true) else {
        return Ok(false);
    };
    let around = find_ancestor(&from, is_list);
    let whole = tr.selection().range(tr.doc()) == (0, tr.doc().content().size());
    let only = tr.doc().content().first().cloned();
    let only = only.filter(|n| whole && tr.doc().child_count() == 1 && is_list(n));
    let current = match (around, only) {
        (Some(depth), _) if range.depth >= 1 && range.depth <= depth + 1 => {
            Some((from.node(depth).clone(), from.before(depth)))
        }
        (_, Some(node)) => Some((node, 0)),
        _ => None,
    };
    if let Some((node, pos)) = current {
        if node.kind() == &list.def.kind {
            return tr.attempt(|tr| {
                if around.is_none() {
                    let start = tr.doc().resolve(1)?;
                    let end = tr.doc().resolve(node.size() - 1)?;
                    tr.set_selection(Selection::between(&start, &end))?;
                }
                lift_list_item(tr, &item.kind)
            });
        }
        if valid_content(list.def, node.content()) {
            return tr.attempt(|tr| {
                tr.set_node_markup(pos, Some(list.def), None)?;
                join_lists(tr, &list.def.kind)?;
                Ok(true)
            });
        }
        if node
            .content()
            .first()
            .is_some_and(|c| c.kind() != &item.kind)
        {
            let Some(items) = convert_items(&node, list.def, item) else {
                return Ok(false);
            };
            let items = Fragment::from_nodes(items);
            if !valid_content(list.def, &items) {
                return Ok(false);
            }
            return tr.attempt(|tr| {
                convert_list(tr, &node, pos, &list.node(items))?;
                join_lists(tr, &list.def.kind)?;
                Ok(true)
            });
        }
    }
    tr.attempt(|tr| {
        if !wrap_in_list(tr, list)? {
            super::clear_nodes(tr)?;
            if !wrap_in_list(tr, list)? {
                return Ok(false);
            }
        }
        join_lists(tr, &list.def.kind)?;
        Ok(true)
    })
}

/// Replaces a list with its conversion, keeping the selection in the same texts.
fn convert_list(tr: &mut Transaction, old: &Node, pos: usize, new: &Node) -> Result<(), Error> {
    let (anchor, head) = tr.selection().anchor_head(tr.doc());
    let find = |p: usize| -> Result<Option<usize>, Error> {
        let at = tr.doc().resolve(p)?;
        if !at.parent().def().inline_content {
            return Ok(None);
        }
        let mut found = None;
        new.nodes_between(0, new.content().size(), |node, start, _, _| {
            if node.is_same(at.parent()) {
                found = Some(pos + start + 2 + at.parent_offset());
            }
            true
        });
        Ok(found)
    };
    let (anchor, head) = (find(anchor)?, find(head)?);
    tr.replace_with(pos, pos + old.size(), new.clone())?;
    if let (Some(anchor), Some(head)) = (anchor, head) {
        tr.set_selection(Selection::Text { anchor, head })?;
    }
    Ok(())
}

/// The items of a list as items of another type, with the inner lists converted too. What an item
/// of the new type cannot hold goes in items of its own. `None` if something has no place.
fn convert_items(
    list: &Node,
    list_def: &'static NodeDef,
    item: &'static NodeDef,
) -> Option<Vec<Node>> {
    let mut items = Vec::new();
    for old in list.content().iter() {
        let mut pending: Vec<Node> = Vec::new();
        for child in old.content().iter() {
            let fits = |pending: &[Node], node: &Node| {
                let mut all = pending.to_vec();
                all.push(node.clone());
                valid_content(item, &Fragment::from_nodes(all))
            };
            if is_list(child) {
                let inner = convert_items(child, list_def, item)?;
                let content = Fragment::from_nodes(inner.clone());
                if !valid_content(list_def, &content) {
                    return None;
                }
                let nested = Node::new(list_def, Some(child.attrs()), content, Vec::new());
                if fits(&pending, &nested) {
                    pending.push(nested);
                } else {
                    flush(&mut items, &mut pending, item)?;
                    items.extend(inner);
                }
            } else if fits(&pending, child) {
                pending.push(child.clone());
            } else {
                flush(&mut items, &mut pending, item)?;
                if !fits(&[], child) {
                    return None;
                }
                pending.push(child.clone());
            }
        }
        flush(&mut items, &mut pending, item)?;
    }
    Some(items)
}

fn flush(items: &mut Vec<Node>, pending: &mut Vec<Node>, item: &'static NodeDef) -> Option<()> {
    if !pending.is_empty() {
        let content = Fragment::from_nodes(std::mem::take(pending));
        if !valid_content(item, &content) {
            return None;
        }
        items.push(Node::new(item, None::<&Attrs>, content, Vec::new()));
    }
    Some(())
}
