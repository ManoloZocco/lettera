//! What Enter, Backspace, Delete and Tab do: which commands they try, in which order.
//!
//! The keys of tables (moving between cells, deleting selected cells) are not here.

use lettera_model::NodeType;

use super::{
    clear_nodes, create_paragraph_near, delete_current_node, delete_selection, exit_block,
    exit_code, exit_empty_line, find_ancestor, is_node_active, join_backward, join_forward,
    join_textblock_backward, join_textblock_forward, lift, lift_empty_block, lift_list_item,
    marks_kept_on_split, newline_in_code, select_node_backward, select_node_forward,
    sink_list_item, split_block, split_list_item, Done,
};
use crate::fragment::Fragment;
use crate::map::Bias;
use crate::node::{node_def, Node};
use crate::selection::Selection;
use crate::slice::Slice;
use crate::state::Transaction;
use crate::structure::{can_join, join_point};
use crate::Error;

/// The spaces that Tab writes in a block of code.
const TAB: &str = "    ";

/// The items of lists, each with the lists that hold it.
const ITEMS: [(NodeType, &[NodeType]); 2] = [
    (
        NodeType::ListItem,
        &[NodeType::BulletList, NodeType::OrderedList],
    ),
    (NodeType::TaskItem, &[NodeType::TaskList]),
];

type Command = fn(&mut Transaction) -> Done;

/// Runs the first command that has something to do.
fn first(tr: &mut Transaction, commands: &[Command]) -> Done {
    for command in commands {
        if tr.attempt(command)? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn for_items(tr: &mut Transaction, command: fn(&mut Transaction, &NodeType) -> Done) -> Done {
    // The items of a task list come first, as in the editor of the app.
    for (item, _) in ITEMS.iter().rev() {
        if tr.attempt(|tr| command(tr, item))? {
            return Ok(true);
        }
    }
    Ok(false)
}

fn active(tr: &Transaction, kind: &NodeType) -> Result<bool, Error> {
    Ok(is_node_active(tr, node_def(kind)?, &Default::default()))
}

/// Enter.
pub fn enter(tr: &mut Transaction) -> Done {
    first(
        tr,
        &[
            exit_empty_line,
            exit_code_after_empty_lines,
            |tr| for_items(tr, |tr, item| split_list_item(tr, node_def(item)?)),
            newline_in_code,
            create_paragraph_near,
            lift_empty_block,
            split_block,
        ],
    )
}

/// Enter with the command key: leaves a quote, a callout or a block of code; elsewhere, a line
/// break.
pub fn mod_enter(tr: &mut Transaction) -> Done {
    first(tr, &[exit_block, exit_code, insert_hard_break])
}

/// Writes a line break in place of the selection.
pub fn insert_hard_break(tr: &mut Transaction) -> Done {
    let (from, to) = tr.selection_ends()?;
    if from.parent().def().isolating {
        return Ok(false);
    }
    let marks = marks_kept_on_split(tr)?;
    let since = tr.steps().len();
    let line_break = Node::new(
        node_def(&NodeType::HardBreak)?,
        None,
        Fragment::empty(),
        Vec::new(),
    );
    tr.replace_with(from.pos(), to.pos(), line_break)?;
    tr.select_insertion_end(since, Bias::Before)?;
    if let Some(marks) = marks {
        tr.ensure_marks(marks)?;
    }
    Ok(true)
}

/// Backspace.
pub fn backspace(tr: &mut Transaction) -> Done {
    first(
        tr,
        &[
            clear_code_block,
            |tr| {
                for (item, lists) in &ITEMS {
                    if tr.attempt(|tr| backspace_in_list(tr, item, lists))? {
                        return Ok(true);
                    }
                }
                Ok(false)
            },
            backspace_in_quote,
            clear_first_block,
            delete_selection,
            join_backward,
            select_node_backward,
        ],
    )
}

/// Delete.
pub fn delete(tr: &mut Transaction) -> Done {
    first(
        tr,
        &[
            |tr| {
                for (item, lists) in ITEMS.iter().rev() {
                    if hoist_nested_list(tr, item, lists)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            },
            |tr| {
                for (item, _) in &ITEMS {
                    if tr.attempt(|tr| delete_in_list(tr, item))? {
                        return Ok(true);
                    }
                }
                Ok(false)
            },
            delete_selection,
            delete_current_node,
            join_forward,
            select_node_forward,
        ],
    )
}

/// Tab. It always answers yes: where it has nothing to do, it must not move the focus.
pub fn tab(tr: &mut Transaction) -> Done {
    first(
        tr,
        &[
            indent_code,
            |tr| tr.attempt(|tr| sink_list_item(tr, &NodeType::TaskItem)),
            |tr| {
                for (item, lists) in &ITEMS {
                    if tr.attempt(|tr| move_into_list(tr, item, lists))? {
                        return Ok(true);
                    }
                }
                Ok(false)
            },
            |tr| sink_list_item(tr, &NodeType::ListItem),
            |tr| {
                if can_write_tab(tr)? {
                    tr.insert_text("\t")?;
                }
                Ok(true)
            },
        ],
    )
}

/// Tab with shift. Like [`tab`], it always answers yes.
pub fn shift_tab(tr: &mut Transaction) -> Done {
    first(
        tr,
        &[
            unindent_code,
            |tr| for_items(tr, lift_list_item),
            |tr| {
                remove_tab(tr)?;
                Ok(true)
            },
        ],
    )
}

/// Enter after two empty lines at the end of a block of code: leaves it.
fn exit_code_after_empty_lines(tr: &mut Transaction) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    let block = cursor.parent();
    let at_end = cursor.parent_offset() == block.content().size();
    if block.kind() != &NodeType::CodeBlock || !at_end || !text_of(block).ends_with("\n\n") {
        return Ok(false);
    }
    tr.delete(cursor.pos() - 2, cursor.pos())?;
    exit_code(tr)
}

/// Backspace in an empty block of code, or at the start of the document: back to a paragraph.
fn clear_code_block(tr: &mut Transaction) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    if cursor.parent().kind() == &NodeType::CodeBlock
        && (cursor.pos() == 1 || cursor.parent().content().is_empty())
    {
        return clear_nodes(tr);
    }
    Ok(false)
}

/// Backspace in an empty first block that is not a paragraph (a heading): turns it into one.
fn clear_first_block(tr: &mut Transaction) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    let block = cursor.parent();
    let depth = cursor.depth();
    if !block.is_textblock()
        || !text_of(block).is_empty()
        || block.kind() == &NodeType::Paragraph
        || depth == 0
    {
        return Ok(false);
    }
    let above = cursor.node(depth - 1);
    let at_start = if above.def().isolating && above.child_count() == 1 {
        cursor.parent_offset() == 0
    } else {
        Selection::at_start(tr.doc()).range(tr.doc()).0 == cursor.pos()
    };
    if at_start {
        clear_nodes(tr)
    } else {
        Ok(false)
    }
}

/// Backspace at the start of an item lifts it; right after a list, the block goes at the end of
/// the last item.
fn backspace_in_list(tr: &mut Transaction, item: &NodeType, lists: &[NodeType]) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    let depth = cursor.depth();
    if active(tr, item)? {
        let first = cursor.parent_offset() == 0
            && depth > 0
            && cursor.node(depth - 1).kind() == item
            && cursor.index(depth - 1) == 0;
        return if first {
            lift_list_item(tr, item)
        } else {
            Ok(false)
        };
    }
    if depth == 0 || cursor.parent_offset() > 0 || !cursor.parent().is_textblock() {
        return Ok(false);
    }
    let inside = tr.doc().resolve(cursor.pos().saturating_sub(2))?;
    if !lists.contains(inside.parent().kind()) {
        return Ok(false);
    }
    let start = cursor.before(depth);
    let list = tr.doc().resolve(start - 1)?;
    let mut last = None;
    list.parent()
        .nodes_between(0, list.parent().content().size(), |node, pos, _, _| {
            if node.kind() == item {
                last = Some(pos + node.size() - 1);
            }
            true
        });
    let Some(last) = last else { return Ok(false) };
    let target = list.start(list.depth()) + last;
    let block = cursor.parent().clone();
    tr.delete(start, cursor.after(depth))?;
    tr.insert(target, block)?;
    tr.set_selection(Selection::cursor(target + 1))?;
    tr.attempt(join_textblock_backward)?;
    Ok(true)
}

/// Backspace at the start of a block of a quote, except the first, takes it out. Right after a
/// quote, the text goes at the end of its last block.
fn backspace_in_quote(tr: &mut Transaction) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    let Some(depth) = cursor.depth().checked_sub(1) else {
        return Ok(false);
    };
    let (parent, index) = (cursor.node(depth), cursor.index(depth));
    if cursor.parent_offset() != 0 || index == 0 {
        return Ok(false);
    }
    if parent.kind() == &NodeType::Blockquote {
        return lift(tr);
    }
    let last = parent
        .child(index - 1)
        .filter(|n| n.kind() == &NodeType::Blockquote)
        .and_then(|quote| quote.content().last());
    if !last.is_some_and(Node::is_textblock) {
        return Ok(false);
    }
    let target = cursor.before(depth + 1) - 2;
    let text = Slice::closed(cursor.parent().content().clone());
    tr.replace(target, cursor.after(depth + 1), &text)?;
    tr.set_selection(Selection::cursor(target))?;
    Ok(true)
}

/// Delete at the end of an item: joins what comes next.
fn delete_in_list(tr: &mut Transaction, item: &NodeType) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    let Some(depth) = find_ancestor(&cursor, |n| n.kind() == item) else {
        return Ok(false);
    };
    if cursor.pos() + 1 != cursor.end(depth) {
        return Ok(false);
    }
    // The start of the text of the next item, if there is one there.
    let next = cursor.pos() + 4 - (cursor.depth() - depth);
    let next = match tr.doc().resolve(next) {
        Ok(next) => find_ancestor(&next, |n| n.kind() == item),
        Err(_) => None,
    };
    match next {
        Some(next) if next > depth => {
            let start = cursor.pos() + 4;
            tr.set_selection(Selection::cursor(start))?;
            Ok(active(tr, item)? && lift(tr)? && join_backward(tr)?)
        }
        Some(next) if next < depth => join_textblock_forward(tr),
        _ => {
            let Some(point) = join_point(tr.doc(), cursor.pos(), Bias::After)? else {
                return Ok(false);
            };
            let at = tr.doc().resolve(point)?;
            let isolated = |n: Option<Node>| n.is_none_or(|n| n.def().isolating);
            if isolated(at.node_before())
                || isolated(at.node_after())
                || !can_join(tr.doc(), point)?
            {
                return Ok(false);
            }
            Ok(tr.join(point, 2).is_ok())
        }
    }
}

/// Delete at the end of the text of an item, before an inner list with lists of its own: the
/// inner items come out one level, so that none is lost.
fn hoist_nested_list(tr: &mut Transaction, item: &NodeType, lists: &[NodeType]) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    let block = cursor.parent();
    if !block.is_textblock() || cursor.parent_offset() != block.content().size() {
        return Ok(false);
    }
    let Some(depth) = find_ancestor(&cursor, |n| n.kind() == item) else {
        return Ok(false);
    };
    let nested = cursor.node(depth).child(cursor.index(depth) + 1);
    let branching = |list: &&Node| {
        lists.contains(list.kind())
            && list
                .content()
                .iter()
                .any(|child| child.kind() == item && child.child_count() > 1)
    };
    if nested.filter(branching).is_none() {
        return Ok(false);
    }
    let start = cursor.after(cursor.depth());
    let Some(list) = tr.doc().resolve(start)?.node_after() else {
        return Ok(false);
    };
    if !lists.contains(list.kind()) {
        return Ok(false);
    }
    let selection = tr.selection();
    tr.delete(start, start + list.size())?;
    tr.insert(cursor.after(depth) - list.size(), list.content().clone())?;
    tr.set_selection(selection)?;
    Ok(true)
}

/// Tab at the start of a block right after a list: the block goes in the last item.
fn move_into_list(tr: &mut Transaction, item: &NodeType, lists: &[NodeType]) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    let depth = cursor.depth();
    let block = cursor.parent().clone();
    if cursor.parent_offset() != 0 || !block.is_textblock() || depth == 0 || active(tr, item)? {
        return Ok(false);
    }
    let before = cursor.index(depth - 1).checked_sub(1);
    let list = before.and_then(|i| cursor.node(depth - 1).child(i));
    let last = list
        .filter(|list| lists.contains(list.kind()))
        .and_then(|list| list.content().last());
    let Some(last) = last.filter(|last| last.kind() == item) else {
        return Ok(false);
    };
    let count = last.child_count();
    if !last.can_replace(count, count, &block.clone().into()) {
        return Ok(false);
    }
    let start = cursor.before(depth);
    tr.delete(start, cursor.after(depth))?;
    tr.insert(start - 2, block)?;
    tr.set_selection(Selection::cursor(start - 1))?;
    Ok(true)
}

/// If the selection starts in a block of code: where the block starts, the two ends of the
/// selection, and whether it all is in the block. If it is not, Tab does nothing.
fn code_selection(tr: &Transaction) -> Result<Option<(usize, usize, usize, bool)>, Error> {
    let (from, to) = tr.selection_ends()?;
    if from.parent().kind() != &NodeType::CodeBlock {
        return Ok(None);
    }
    let start = from.start(from.depth());
    Ok(Some((start, from.pos(), to.pos(), from.same_parent(&to))))
}

/// Tab in a block of code: spaces at the cursor, or before each of the selected lines.
fn indent_code(tr: &mut Transaction) -> Done {
    let Some((_, from, to, inside)) = code_selection(tr)? else {
        return Ok(false);
    };
    if inside && from == to {
        tr.insert_text(TAB)?;
    } else if inside {
        let text = tr.doc().text_between(from, to, "\n");
        let lines: Vec<_> = text.split('\n').map(|l| format!("{TAB}{l}")).collect();
        replace_code(tr, from, to, &lines.join("\n"))?;
    }
    Ok(true)
}

/// Tab with shift in a block of code: takes the spaces away.
fn unindent_code(tr: &mut Transaction) -> Done {
    let Some((start, from, to, inside)) = code_selection(tr)? else {
        return Ok(false);
    };
    let spaces = |line: &str| {
        let spaces = line.bytes().take_while(|b| *b == b' ').count();
        spaces.min(TAB.len())
    };
    if inside && from == to {
        let before = tr.doc().text_between(start, from, "\n");
        let line_start = match before.rfind('\n') {
            Some(i) => start + before[..=i].encode_utf16().count(),
            None => start,
        };
        let end = tr.doc().resolve(from)?;
        let line = tr
            .doc()
            .text_between(line_start, end.end(end.depth()), "\n");
        let count = spaces(&line);
        if count > 0 {
            tr.delete(line_start, line_start + count)?;
        }
    } else if inside {
        let text = tr.doc().text_between(from, to, "\n");
        let lines: Vec<_> = text.split('\n').map(|l| &l[spaces(l)..]).collect();
        replace_code(tr, from, to, &lines.join("\n"))?;
    }
    Ok(true)
}

fn replace_code(tr: &mut Transaction, from: usize, to: usize, text: &str) -> Result<(), Error> {
    let content = Node::new_text(text, Vec::new());
    tr.replace_with(from, to, content.map_or(Fragment::empty(), Fragment::from))
}

/// Can the selection hold a tab character? In lists and tables Tab has another meaning.
fn can_write_tab(tr: &Transaction) -> Result<bool, Error> {
    let (from, to) = tr.selection_ends()?;
    let own_tab = |n: &Node| {
        matches!(
            n.kind(),
            NodeType::ListItem | NodeType::TaskItem | NodeType::TableCell | NodeType::TableHeader
        )
    };
    Ok(matches!(tr.selection(), Selection::Text { .. })
        && from.same_parent(&to)
        && matches!(
            from.parent().kind(),
            NodeType::Paragraph | NodeType::Heading
        )
        && find_ancestor(&from, own_tab).is_none())
}

/// Removes the tab right before the cursor or, failing that, the one the line starts with.
fn remove_tab(tr: &mut Transaction) -> Result<(), Error> {
    if !can_write_tab(tr)? {
        return Ok(());
    }
    let (from, _) = tr.selection_ends()?;
    let is_tab = |node: Option<Node>, end: bool| {
        node.and_then(|n| {
            n.text().map(|t| {
                if end {
                    t.ends_with('\t')
                } else {
                    t.starts_with('\t')
                }
            })
        })
        .unwrap_or(false)
    };
    let start = from.start(from.depth());
    let at = if tr.selection().cursor_pos().is_some() && is_tab(from.node_before(), true) {
        from.pos() - 1
    } else if is_tab(from.parent().content().first().cloned(), false) {
        start
    } else {
        return Ok(());
    };
    tr.delete(at, at + 1)
}

fn text_of(node: &Node) -> String {
    node.text_between(0, node.content().size(), "")
}
