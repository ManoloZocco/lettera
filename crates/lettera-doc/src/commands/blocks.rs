//! Commands on blocks: joining, splitting, lifting, changing type.

use lettera_model::{Attrs, NodeDef, NodeType};

use super::{
    default_block, find_ancestor, includes, is_node_active, marks_kept_on_split, split_attrs,
    with_attrs, Done,
};
use crate::content::{compatible, is_textblock, valid_content, ContentMatch};
use crate::fit::replace_step;
use crate::fragment::Fragment;
use crate::map::Bias;
use crate::node::{node_def, Node};
use crate::resolve::ResolvedPos;
use crate::selection::Selection;
use crate::slice::Slice;
use crate::state::{State, Transaction};
use crate::step::Step;
use crate::structure::{can_join, can_split, find_wrapping, lift_target, Markup};
use crate::Error;

const ANY: &dyn Fn(&Node) -> bool = &|_| true;

/// Moves the selected text to another place, or puts a copy of it there, and leaves it selected.
/// False if the place is inside of it.
pub fn move_text(tr: &mut Transaction, to: usize, copy: bool) -> Done {
    let selection = tr.selection();
    let (from, end) = selection.range(tr.doc());
    if !matches!(selection, Selection::Text { .. }) || (from..=end).contains(&to) {
        return Ok(false);
    }
    let slice = selection.content(tr.doc())?;
    let since = tr.steps().len();
    if !copy {
        tr.delete_selection()?;
    }
    let to = tr.mapped(since, to);
    let place = Selection::near(&tr.doc().resolve(to)?, Bias::After);
    tr.set_selection(place)?;
    let (start, _) = place.range(tr.doc());
    tr.replace_selection(&slice)?;
    let (_, end) = tr.selection().range(tr.doc());
    tr.set_selection(Selection::Text {
        anchor: start,
        head: end,
    })?;
    Ok(true)
}

/// Moves a block of the document before the one that is at `to`, or to the end. What is selected inside of it
/// goes with it. False if it is there already.
pub fn move_block(tr: &mut Transaction, from: usize, to: usize) -> Done {
    let blocks = tr.doc().content();
    let Some(block) = blocks.child(from).cloned() else {
        return Ok(false);
    };
    if to > blocks.len() || to == from || to == from + 1 {
        return Ok(false);
    }
    let start_of = |ix: usize| blocks.iter().take(ix).map(Node::size).sum::<usize>();
    let (start, end) = (start_of(from), start_of(from) + block.size());
    let place = start_of(to) - if to > from { block.size() } else { 0 };
    let selection = tr.selection();
    let (first, last) = selection.range(tr.doc());
    let moved = |pos: usize| pos - start + place;
    let selection = match selection {
        _ if first < start || last > end => None,
        Selection::Text { anchor, head } => Some(Selection::Text {
            anchor: moved(anchor),
            head: moved(head),
        }),
        Selection::Node(pos) => Some(Selection::Node(moved(pos))),
        Selection::Cells { anchor, head } => Some(Selection::Cells {
            anchor: moved(anchor),
            head: moved(head),
        }),
        Selection::All => None,
    };
    tr.delete(start, end)?;
    tr.insert(place, block)?;
    if let Some(selection) = selection {
        tr.set_selection(selection)?;
    }
    Ok(true)
}

/// Deletes what is selected, if something is. An inline node whose text is selected up to its
/// edge (a formula) goes away with it. The next text takes the marks of the one deleted.
pub fn delete_selection(tr: &mut Transaction) -> Done {
    if tr.selection().is_empty(tr.doc()) {
        return Ok(false);
    }
    let (from, to) = tr.selection_ends()?;
    let marks = match tr.selection() {
        Selection::Text { .. } => from.marks_across(&to),
        _ => None,
    };
    let inline = |pos: &ResolvedPos| pos.parent().is_inline() && pos.parent().def().inline_content;
    let since = tr.steps().len();
    for (from, to) in tr.selection().ranges(tr.doc()) {
        let from = tr.doc().resolve(tr.mapped(since, from))?;
        let to = tr.doc().resolve(tr.mapped(since, to))?;
        let start = usize::from(inline(&from) && from.pos() == from.start(from.depth()));
        let end = usize::from(inline(&to) && to.pos() == to.end(to.depth()));
        tr.delete_range(from.pos() - start, to.pos() + end)?;
    }
    let (from, to) = tr.selection_ends()?;
    if from.pos() != to.pos() {
        tr.set_selection(Selection::near(&from, Bias::After))?;
    }
    if let Some(marks) = marks {
        tr.ensure_marks(marks)?;
    }
    Ok(true)
}

/// The place between two blocks right before (or after) the block of the cursor.
fn find_cut(pos: &ResolvedPos, side: Bias) -> Result<Option<ResolvedPos>, Error> {
    if pos.parent().def().isolating {
        return Ok(None);
    }
    for d in (0..pos.depth()).rev() {
        let node = pos.node(d);
        let cut = match side {
            Bias::Before if pos.index(d) > 0 => Some(pos.before(d + 1)),
            Bias::After if pos.index(d) + 1 < node.child_count() => Some(pos.after(d + 1)),
            _ => None,
        };
        if let Some(cut) = cut {
            return pos.doc().resolve(cut).map(Some);
        }
        if node.def().isolating {
            break;
        }
    }
    Ok(None)
}

/// The cursor, if it is at the edge of its block on the given side.
fn cursor_at_edge(tr: &Transaction, side: Bias) -> Result<Option<ResolvedPos>, Error> {
    Ok(tr.cursor()?.filter(|pos| match side {
        Bias::Before => pos.parent_offset() == 0,
        Bias::After => pos.parent_offset() == pos.parent().content().size(),
    }))
}

/// Is there a block of text on the edge of the node? With `only`, the ones around it must not
/// have other children.
fn has_textblock_at(node: &Node, side: Bias, only: bool) -> bool {
    let mut scan = Some(node);
    while let Some(node) = scan {
        if node.is_textblock() {
            return true;
        }
        if only && node.child_count() != 1 {
            return false;
        }
        scan = match side {
            Bias::Before => node.content().first(),
            Bias::After => node.content().last(),
        };
    }
    false
}

/// Backspace at the start of a block: joins it to the one before, or takes it out of the block
/// around it.
pub fn join_backward(tr: &mut Transaction) -> Done {
    let Some(cursor) = cursor_at_edge(tr, Bias::Before)? else {
        return Ok(false);
    };
    let Some(cut) = find_cut(&cursor, Bias::Before)? else {
        return lift_range(tr, &cursor, &cursor);
    };
    let Some(before) = cut.node_before() else {
        return Ok(false);
    };
    if delete_barrier(tr, &cut, Bias::Before)? {
        return Ok(true);
    }
    // An empty block after something that cannot be joined goes away.
    if cursor.parent().content().is_empty()
        && (has_textblock_at(&before, Bias::After, false) || Selection::is_selectable(&before))
    {
        for depth in (1..=cursor.depth()).rev() {
            if delete_whole(tr, cursor.before(depth), cursor.after(depth))? {
                let selection = if has_textblock_at(&before, Bias::After, false) {
                    let since = tr.steps().len() - 1;
                    let at = crate::Mapping::map(&tr.maps()[since..], cut.pos(), Bias::Before);
                    Selection::find_from(&tr.doc().resolve(at)?, Bias::Before, false)
                } else {
                    Some(Selection::Node(cut.pos() - before.size()))
                };
                tr.set_selection(selection.unwrap_or(Selection::All))?;
                return Ok(true);
            }
            if depth == 1 || cursor.node(depth - 1).child_count() > 1 {
                break;
            }
        }
    }
    if before.is_atom() && cut.depth() + 1 == cursor.depth() {
        tr.delete(cut.pos() - before.size(), cut.pos())?;
        return Ok(true);
    }
    Ok(false)
}

/// Delete at the end of a block: joins the next one to it.
pub fn join_forward(tr: &mut Transaction) -> Done {
    let Some(cursor) = cursor_at_edge(tr, Bias::After)? else {
        return Ok(false);
    };
    let Some(cut) = find_cut(&cursor, Bias::After)? else {
        return Ok(false);
    };
    let Some(after) = cut.node_after() else {
        return Ok(false);
    };
    if delete_barrier(tr, &cut, Bias::After)? {
        return Ok(true);
    }
    let depth = cursor.depth();
    if cursor.parent().content().is_empty()
        && (has_textblock_at(&after, Bias::Before, false) || Selection::is_selectable(&after))
        && delete_whole(tr, cursor.before(depth), cursor.after(depth))?
    {
        let at = tr.mapped(tr.steps().len() - 1, cut.pos());
        let selection = if has_textblock_at(&after, Bias::Before, false) {
            Selection::find_from(&tr.doc().resolve(at)?, Bias::After, false)
        } else {
            Some(Selection::Node(at))
        };
        tr.set_selection(selection.unwrap_or(Selection::All))?;
        return Ok(true);
    }
    if after.is_atom() && cut.depth() + 1 == cursor.depth() {
        tr.delete(cut.pos(), cut.pos() + after.size())?;
        return Ok(true);
    }
    Ok(false)
}

/// Deletes a node, only if the deletion makes the document shorter: sometimes what is around it
/// needs a node there, and the deletion would only put another one in its place.
fn delete_whole(tr: &mut Transaction, from: usize, to: usize) -> Done {
    let step = replace_step(tr.doc(), from, to, &Slice::empty())?;
    let shorter = match &step {
        Some(Step::Replace {
            from, to, slice, ..
        })
        | Some(Step::ReplaceAround {
            from, to, slice, ..
        }) => slice.size() < to - from,
        _ => false,
    };
    match step {
        Some(step) if shorter => {
            tr.step(step)?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Joins two adjacent blocks, or deletes the first one if it is empty.
fn join_maybe_clear(tr: &mut Transaction, cut: &ResolvedPos) -> Done {
    let (Some(before), Some(after)) = (cut.node_before(), cut.node_after()) else {
        return Ok(false);
    };
    if !compatible(before.def(), after.def()) {
        return Ok(false);
    }
    let (parent, index) = (cut.parent(), cut.index(cut.depth()));
    let empty = Fragment::empty();
    if before.content().is_empty() && parent.can_replace(index - 1, index, &empty) {
        tr.delete(cut.pos() - before.size(), cut.pos())?;
        return Ok(true);
    }
    if !parent.can_replace(index, index + 1, &empty)
        || !(after.is_textblock() || can_join(tr.doc(), cut.pos())?)
    {
        return Ok(false);
    }
    tr.join(cut.pos(), 1)?;
    Ok(true)
}

/// Removes what separates the two blocks around a cut, in one of several ways.
fn delete_barrier(tr: &mut Transaction, cut: &ResolvedPos, side: Bias) -> Done {
    let (Some(before), Some(after)) = (cut.node_before(), cut.node_after()) else {
        return Ok(false);
    };
    let isolated = before.def().isolating || after.def().isolating;
    if !isolated && join_maybe_clear(tr, cut)? {
        return Ok(true);
    }
    let (parent, index) = (cut.parent(), cut.index(cut.depth()));
    let can_delete_after = !isolated && parent.can_replace(index, index + 1, &Fragment::empty());
    let end = cut.pos() + after.size();

    // The next block goes inside the one before, wrapped if needed.
    if can_delete_after {
        let at = before.content_match_at(before.child_count())?;
        let wrappers = at.find_wrapping(after.kind()).filter(|wrappers| {
            let outer = wrappers.first().map_or(after.kind(), |def| &def.kind);
            at.match_type(outer).is_some_and(ContentMatch::valid_end)
        });
        if let Some(wrappers) = wrappers {
            let mut wrap = Fragment::empty();
            for def in wrappers.iter().rev() {
                wrap = Node::plain(def, wrap).into();
            }
            tr.step(Step::ReplaceAround {
                from: cut.pos() - 1,
                to: end,
                gap_from: cut.pos(),
                gap_to: end,
                slice: Slice {
                    content: before.copy(wrap).into(),
                    open_start: 1,
                    open_end: 0,
                },
                insert: wrappers.len(),
                structure: true,
            })?;
            let join = end + 2 * wrappers.len();
            let next = tr.doc().resolve(join)?.node_after();
            if next.is_some_and(|n| n.kind() == before.kind()) && can_join(tr.doc(), join)? {
                tr.join(join, 1)?;
            }
            return Ok(true);
        }
    }

    // The text of the next block comes out of what is around it.
    if !(after.def().isolating || (side == Bias::After && isolated)) {
        if let Some(selection) = Selection::find_from(cut, Bias::After, false) {
            let (from, to) = selection.ends(tr.doc())?;
            let range = from.block_range(&to, ANY);
            let target = range.as_ref().and_then(lift_target);
            if let (Some(range), Some(target)) = (range, target.filter(|t| *t >= cut.depth())) {
                tr.lift(&range, target)?;
                return Ok(true);
            }
        }
    }

    // The text of the next block goes at the end of the last one before.
    if can_delete_after
        && has_textblock_at(&after, Bias::Before, true)
        && has_textblock_at(&before, Bias::After, false)
    {
        let mut path = vec![before.clone()];
        while let Some(last) = path.last().filter(|n| !n.is_textblock()) {
            match last.content().last().cloned() {
                Some(child) => path.push(child),
                None => return Ok(false),
            }
        }
        let (mut text, mut depth) = (&after, 1);
        while !text.is_textblock() {
            match text.content().first() {
                Some(child) => text = child,
                None => return Ok(false),
            }
            depth += 1;
        }
        let count = path.last().map_or(0, Node::child_count);
        if path
            .last()
            .is_some_and(|last| last.can_replace(count, count, text.content()))
        {
            let mut around = Fragment::empty();
            for node in path.iter().rev() {
                around = node.copy(around).into();
            }
            tr.step(Step::ReplaceAround {
                from: cut.pos() - path.len(),
                to: end,
                gap_from: cut.pos() + depth,
                gap_to: end - depth,
                slice: Slice {
                    content: around,
                    open_start: path.len(),
                    open_end: 0,
                },
                insert: 0,
                structure: true,
            })?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// Joins the text of the cursor to the nearest one before, however deep it is.
pub fn join_textblock_backward(tr: &mut Transaction) -> Done {
    join_textblocks(tr, Bias::Before)
}

/// Joins the nearest text after the cursor to its own, however deep it is.
pub fn join_textblock_forward(tr: &mut Transaction) -> Done {
    join_textblocks(tr, Bias::After)
}

fn join_textblocks(tr: &mut Transaction, side: Bias) -> Done {
    /// How many levels down the text on the edge of a node is.
    fn text_depth(node: Option<Node>, side: fn(&Fragment) -> Option<&Node>) -> Option<usize> {
        let mut node = node?;
        let mut depth = 1;
        while !node.is_textblock() {
            if node.def().isolating {
                return None;
            }
            node = side(node.content())?.clone();
            depth += 1;
        }
        Some(depth)
    }
    let Some(cursor) = cursor_at_edge(tr, side)? else {
        return Ok(false);
    };
    let Some(cut) = find_cut(&cursor, side)? else {
        return Ok(false);
    };
    let (Some(before), Some(after)) = (
        text_depth(cut.node_before(), Fragment::last),
        text_depth(cut.node_after(), Fragment::first),
    ) else {
        return Ok(false);
    };
    let (from, to) = (cut.pos() - before, cut.pos() + after);
    let step = replace_step(tr.doc(), from, to, &Slice::empty())?;
    match step {
        Some(step) => {
            match &step {
                Step::Replace {
                    from: start, slice, ..
                } if *start != from || slice.size() >= to - from => return Ok(false),
                Step::ReplaceAround { from: start, .. } if *start != from => return Ok(false),
                _ => {}
            }
            tr.step(step)?;
            tr.set_selection(Selection::cursor(from))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// Backspace after something that cannot be joined (an image, a table): selects it.
pub fn select_node_backward(tr: &mut Transaction) -> Done {
    select_node(tr, Bias::Before)
}

/// Delete before something that cannot be joined: selects it.
pub fn select_node_forward(tr: &mut Transaction) -> Done {
    select_node(tr, Bias::After)
}

fn select_node(tr: &mut Transaction, side: Bias) -> Done {
    if !tr.selection().is_empty(tr.doc()) {
        return Ok(false);
    }
    let (head, _) = tr.selection_ends()?;
    let cut = if head.parent().is_textblock() {
        match cursor_at_edge(tr, side)? {
            Some(head) => find_cut(&head, side)?,
            None => None,
        }
    } else {
        Some(head)
    };
    let Some(cut) = cut else { return Ok(false) };
    let (node, pos) = match side {
        Bias::Before => {
            let node = cut.node_before();
            let size = node.as_ref().map_or(0, Node::size);
            (node, cut.pos() - size)
        }
        Bias::After => (cut.node_after(), cut.pos()),
    };
    if !node.is_some_and(|n| Selection::is_selectable(&n)) {
        return Ok(false);
    }
    tr.set_selection(Selection::Node(pos))?;
    Ok(true)
}

/// Selects the innermost node that contains the whole selection.
pub fn select_parent_node(tr: &mut Transaction) -> Done {
    let (from, to) = tr.selection_ends()?;
    let depth = from.shared_depth(to.pos());
    if depth == 0 {
        return Ok(false);
    }
    tr.set_selection(Selection::Node(from.before(depth)))?;
    Ok(true)
}

/// Selects the whole document.
pub fn select_all(tr: &mut Transaction) -> Done {
    tr.set_selection(Selection::All)?;
    Ok(true)
}

/// Moves the cursor to the start of its block.
pub fn select_textblock_start(tr: &mut Transaction) -> Done {
    select_textblock_side(tr, Bias::Before)
}

/// Moves the cursor to the end of its block.
pub fn select_textblock_end(tr: &mut Transaction) -> Done {
    select_textblock_side(tr, Bias::After)
}

fn select_textblock_side(tr: &mut Transaction, side: Bias) -> Done {
    let (from, to) = tr.selection_ends()?;
    let pos = if side == Bias::Before { from } else { to };
    let depth = (0..=pos.depth()).rev().find(|&d| pos.node(d).is_block());
    let Some(depth) = depth.filter(|&d| pos.node(d).is_textblock()) else {
        return Ok(false);
    };
    tr.set_selection(Selection::cursor(match side {
        Bias::Before => pos.start(depth),
        Bias::After => pos.end(depth),
    }))?;
    Ok(true)
}

/// Takes the selected blocks out of the block around them.
pub fn lift(tr: &mut Transaction) -> Done {
    let (from, to) = tr.selection_ends()?;
    lift_range(tr, &from, &to)
}

fn lift_range(tr: &mut Transaction, from: &ResolvedPos, to: &ResolvedPos) -> Done {
    let Some(range) = from.block_range(to, ANY) else {
        return Ok(false);
    };
    let Some(target) = lift_target(&range) else {
        return Ok(false);
    };
    tr.lift(&range, target)?;
    Ok(true)
}

/// Is the selection inside one block of code?
fn code_block(tr: &Transaction) -> Result<Option<ResolvedPos>, Error> {
    let (from, to) = tr.selection_ends()?;
    Ok((to.parent().def().code && from.same_parent(&to)).then_some(to))
}

/// Enter in a block of code: a new line in the block.
pub fn newline_in_code(tr: &mut Transaction) -> Done {
    if code_block(tr)?.is_none() {
        return Ok(false);
    }
    tr.insert_text("\n")?;
    Ok(true)
}

/// Leaves a block of code, with a new paragraph after it.
pub fn exit_code(tr: &mut Transaction) -> Done {
    let Some(head) = code_block(tr)?.filter(|p| p.depth() > 0) else {
        return Ok(false);
    };
    let depth = head.depth();
    let (above, after) = (head.node(depth - 1), head.index_after(depth - 1));
    let block = default_block(above.content_match_at(after)?)
        .filter(|def| above.can_replace_with(after, after, &def.kind));
    let Some(node) = block.and_then(|def| Node::create_and_fill(def, None, Fragment::empty()))
    else {
        return Ok(false);
    };
    let pos = head.after(depth);
    tr.replace_with(pos, pos, node)?;
    let near = Selection::near(&tr.doc().resolve(pos)?, Bias::After);
    tr.set_selection(near)?;
    Ok(true)
}

/// Enter with a node selected: a paragraph after it, or before it if it is the first.
pub fn create_paragraph_near(tr: &mut Transaction) -> Done {
    let (from, to) = tr.selection_ends()?;
    if tr.selection() == Selection::All
        || from.parent().def().inline_content
        || to.parent().def().inline_content
    {
        return Ok(false);
    }
    let at = to.parent().content_match_at(to.index_after(to.depth()))?;
    let node =
        default_block(at).and_then(|def| Node::create_and_fill(def, None, Fragment::empty()));
    let Some(node) = node else { return Ok(false) };
    let first = from.parent_offset() == 0 && to.index(to.depth()) < to.parent().child_count();
    let side = if first { from.pos() } else { to.pos() };
    tr.insert(side, node)?;
    tr.set_selection(Selection::cursor(side + 1))?;
    Ok(true)
}

/// Enter in an empty block inside another: takes it out, splitting the outer one if needed.
pub fn lift_empty_block(tr: &mut Transaction) -> Done {
    let Some(cursor) = tr.cursor()?.filter(|c| c.parent().content().is_empty()) else {
        return Ok(false);
    };
    let depth = cursor.depth();
    if depth > 1 && cursor.after(depth) != cursor.end(depth - 1) {
        let before = cursor.before(depth);
        if can_split(tr.doc(), before, 1, &[])? {
            tr.split(before, 1, &[])?;
            return Ok(true);
        }
    }
    lift_range(tr, &cursor, &cursor)
}

/// Enter: splits the block at the cursor. After the end of a heading comes a paragraph.
pub fn split_block(tr: &mut Transaction) -> Done {
    let (from, to) = tr.selection_ends()?;
    let selection = tr.selection();
    let marks = marks_kept_on_split(tr)?;
    if let Selection::Node(pos) = selection {
        if tr.doc().node_at(pos).is_some_and(Node::is_block) {
            if from.parent_offset() == 0 || !can_split(tr.doc(), pos, 1, &[])? {
                return Ok(false);
            }
            tr.split(pos, 1, &[])?;
            return Ok(true);
        }
    }
    let depth = from.depth();
    if !from.parent().is_block() || depth == 0 {
        return Ok(false);
    }
    let above = from.node(depth - 1);
    let default = default_block(above.content_match_at(from.index_after(depth - 1))?);
    let next = default.map(|def| Markup {
        def,
        attrs: Some(split_attrs(from.parent())),
    });
    let at_end = to.parent_offset() == to.parent().content().size();
    tr.attempt(|tr| {
        let since = tr.steps().len();
        if matches!(selection, Selection::Text { .. }) && from.pos() != to.pos() {
            tr.delete_selection()?;
        }
        let pos = tr.mapped(since, from.pos());
        let mut types = vec![next.clone().filter(|_| at_end)];
        if !can_split(tr.doc(), pos, 1, &types)? {
            types = vec![next.clone()];
            if at_end || next.is_none() || !can_split(tr.doc(), pos, 1, &types)? {
                return Ok(false);
            }
        }
        tr.split(pos, 1, &types)?;
        // At the start of a heading, the empty block that stays before it is a paragraph.
        if let Some(default) = default
            .filter(|def| !at_end && from.parent_offset() == 0 && from.parent().kind() != &def.kind)
        {
            let first = tr.mapped(since, from.before(depth));
            let at = tr.doc().resolve(first)?;
            let index = at.index(at.depth());
            if above.can_replace_with(index, index + 1, &default.kind) {
                tr.set_node_markup(first, Some(default), None)?;
            }
        }
        if let Some(marks) = marks {
            tr.ensure_marks(marks)?;
        }
        Ok(true)
    })
}

/// Puts the selected blocks inside a new node.
pub fn wrap_in(tr: &mut Transaction, markup: &Markup) -> Done {
    let (from, to) = tr.selection_ends()?;
    let Some(range) = from.block_range(&to, ANY) else {
        return Ok(false);
    };
    let Some(around) = find_wrapping(&range, markup.clone(), &range) else {
        return Ok(false);
    };
    tr.wrap(&range, &around)?;
    Ok(true)
}

/// Puts the selected blocks inside a node of the given type, or takes them out if they are
/// already in one with these attributes.
pub fn toggle_wrap(tr: &mut Transaction, markup: &Markup) -> Done {
    let wanted = markup.attrs.clone().unwrap_or_default();
    if is_node_active(tr, markup.def, &wanted) {
        lift(tr)
    } else {
        wrap_in(tr, markup)
    }
}

/// Changes the type of the selected blocks of text, where possible.
pub fn set_block_type(tr: &mut Transaction, def: &'static NodeDef, attrs: &Attrs) -> Done {
    let ranges = tr.selection().ranges(tr.doc());
    let doc = tr.doc().clone();
    let wanted = Node::new(def, Some(attrs), Fragment::empty(), Vec::new());
    let mut possible = false;
    for &(from, to) in &ranges {
        doc.nodes_between(from, to, |node, _, parent, index| {
            if possible {
                return false;
            }
            if node.is_textblock() && !node.same_markup(&wanted) {
                possible = node.kind() == &def.kind
                    || parent.can_replace_with(index, index + 1, &def.kind);
            }
            true
        });
    }
    if possible {
        let since = tr.steps().len();
        for (from, to) in ranges {
            let (from, to) = (tr.mapped(since, from), tr.mapped(since, to));
            tr.set_block_type(from, to, def, Some(attrs))?;
        }
    }
    Ok(possible)
}

/// Like [`set_block_type`], but keeps the attributes that the two types share and, where the new
/// type cannot go, first takes the blocks out of what is around them.
pub fn set_node(tr: &mut Transaction, def: &'static NodeDef, attrs: &Attrs) -> Done {
    if !is_textblock(def) {
        return Ok(false);
    }
    let (from, to) = tr.selection_ends()?;
    let attrs = if from.same_parent(&to) {
        with_attrs(from.parent().attrs(), attrs)
    } else {
        attrs.clone()
    };
    if set_block_type(tr, def, &attrs)? {
        return Ok(true);
    }
    tr.attempt(|tr| {
        clear_nodes(tr)?;
        set_block_type(tr, def, &attrs)
    })
}

/// Turns the selected blocks into the given type, or into paragraphs if they already are.
pub fn toggle_node(tr: &mut Transaction, def: &'static NodeDef, attrs: &Attrs) -> Done {
    if is_node_active(tr, def, attrs) {
        set_node(tr, node_def(&NodeType::Paragraph)?, &Attrs::new())
    } else {
        set_node(tr, def, attrs)
    }
}

/// Turns the selected blocks into plain paragraphs, outside of lists and quotes.
pub fn clear_nodes(tr: &mut Transaction) -> Done {
    let since = tr.steps().len();
    for (from, to) in tr.selection().ranges(tr.doc()) {
        clear_range(tr, since, from, to)?;
    }
    Ok(true)
}

/// Does [`clear_nodes`] between two positions of when there were `since` steps.
fn clear_range(tr: &mut Transaction, since: usize, from: usize, to: usize) -> Result<(), Error> {
    let mut sweeps = 1;
    let doc = tr.doc().clone();
    let (start, end) = (tr.mapped(since, from), tr.mapped(since, to));
    doc.nodes_between(start, end, |_, pos, _, _| {
        // The depth of the parent, plus one.
        sweeps = sweeps.max(doc.resolve(pos).map_or(0, |p| p.depth()) + 1);
        true
    });
    for _ in 0..sweeps {
        let before = tr.doc().clone();
        let sweep = tr.steps().len();
        let (from, to) = (tr.mapped(since, from), tr.mapped(since, to));
        let mut nodes = Vec::new();
        before.nodes_between(from, to, |node, pos, _, _| {
            if !node.is_text() {
                nodes.push((pos, node.size(), node.is_textblock()));
            }
            true
        });
        for (pos, size, textblock) in nodes {
            let start = tr.doc().resolve(tr.mapped(sweep, pos))?;
            let end = tr.doc().resolve(tr.mapped(sweep, pos + size))?;
            let Some(range) = start.block_range(&end, ANY) else {
                continue;
            };
            let target = lift_target(&range);
            if textblock {
                let default = start
                    .parent()
                    .content_match_at(start.index(start.depth()))?
                    .default_type();
                let block = tr.doc().node_at(range.start());
                if let (Some(default), Some(block)) = (default, block) {
                    let plain = Node::plain(default, Fragment::empty());
                    if !block.same_markup(&plain) && valid_content(default, block.content()) {
                        tr.set_node_markup(range.start(), Some(default), None)?;
                    }
                }
            }
            if let Some(target) = target {
                tr.lift(&range, target)?;
            }
        }
        if *tr.doc() == before {
            break;
        }
    }
    Ok(())
}

/// Delete in an empty block: deletes it.
pub fn delete_current_node(tr: &mut Transaction) -> Done {
    let (anchor, _) = tr.selection().anchor_head(tr.doc());
    let anchor = tr.doc().resolve(anchor)?;
    let current = anchor.parent();
    if !current.content().is_empty() {
        return Ok(false);
    }
    let Some(depth) = find_ancestor(&anchor, |n| n.kind() == current.kind()) else {
        return Ok(false);
    };
    tr.delete(anchor.before(depth), anchor.after(depth))?;
    Ok(true)
}

/// Sets attributes of the selected nodes of a type; with only a cursor, of the innermost one
/// around it.
pub fn update_attributes(tr: &mut Transaction, def: &'static NodeDef, attrs: &Attrs) -> Done {
    let mut changes = Vec::new();
    let empty = tr.selection().is_empty(tr.doc());
    for (from, to) in tr.selection().ranges(tr.doc()) {
        let mut around = None;
        tr.doc().nodes_between(from, to, |node, pos, _, _| {
            if node.kind() == &def.kind {
                let change = (pos, with_attrs(node.attrs(), attrs), node.attrs().clone());
                if empty || pos < from {
                    around = Some(change);
                } else {
                    changes.push(change);
                }
            }
            true
        });
        changes.extend(around);
    }
    let found = !changes.is_empty();
    // What is around several of the selected cells counts once.
    let mut seen = std::collections::HashSet::new();
    for (pos, new, old) in changes {
        if seen.insert(pos) && !includes(&old, &new) {
            tr.set_node_markup(pos, None, Some(&new))?;
        }
    }
    Ok(found)
}

/// The blocks that the keyboard can leave from inside.
fn can_exit(node: &Node) -> bool {
    matches!(node.kind(), NodeType::Callout | NodeType::Blockquote)
}

/// Moves the cursor to an empty paragraph right below the innermost quote or callout around it.
pub fn exit_block(tr: &mut Transaction) -> Done {
    let (from, _) = tr.selection_ends()?;
    match find_ancestor(&from, can_exit) {
        Some(depth) => exit_below(tr, &from, depth, None),
        None => Ok(false),
    }
}

/// The quote or the callout that Enter leaves, if the cursor is on its empty last line and this is
/// not the only one.
fn left_by_enter(cursor: &ResolvedPos) -> Option<&Node> {
    let depth = cursor.depth().checked_sub(1).filter(|depth| *depth > 0)?;
    let (line, block) = (cursor.parent(), cursor.node(depth));
    let is_last = block.child_count() > 1 && cursor.index(depth) + 1 == block.child_count();
    let is_empty = line.kind() == &NodeType::Paragraph && line.content().is_empty();
    (is_last && is_empty && can_exit(block)).then_some(block)
}

/// What Enter would leave now: a quote or a callout, or nothing.
pub fn block_to_leave(state: &State) -> Option<NodeType> {
    let cursor = state.doc().resolve(state.selection().cursor_pos()?).ok()?;
    left_by_enter(&cursor).map(|block| block.kind().clone())
}

/// Enter on the empty last line of a quote or a callout: drops the line and continues below. If
/// the line is the only one, there is nothing to do here.
pub fn exit_empty_line(tr: &mut Transaction) -> Done {
    let Some(cursor) = tr.cursor()?.filter(|c| left_by_enter(c).is_some()) else {
        return Ok(false);
    };
    let depth = cursor.depth() - 1;
    let line = (cursor.before(depth + 1), cursor.after(depth + 1));
    exit_below(tr, &cursor, depth, Some(line))
}

fn exit_below(
    tr: &mut Transaction,
    inside: &ResolvedPos,
    depth: usize,
    drop: Option<(usize, usize)>,
) -> Done {
    let paragraph = node_def(&NodeType::Paragraph)?;
    let after = tr.doc().resolve(inside.after(depth))?;
    let index = after.index(after.depth());
    let next = after.node_after();
    let reuse = next.is_some_and(|n| n.kind() == &paragraph.kind && n.content().is_empty());
    if !reuse
        && !after
            .parent()
            .can_replace_with(index, index, &paragraph.kind)
    {
        return Ok(false);
    }
    let since = tr.steps().len();
    if let Some((from, to)) = drop {
        tr.delete(from, to)?;
    }
    let pos = tr.mapped(since, after.pos());
    if !reuse {
        let empty = Node::plain(paragraph, Fragment::empty());
        tr.insert(pos, empty)?;
    }
    tr.set_selection(Selection::cursor(pos + 1))?;
    Ok(true)
}
