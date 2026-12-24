//! The formulas in a line of text, and the blocks that are drawn from a source.

use super::blocks::set_node;
use super::Done;
use crate::selection::Selection;
use crate::state::Transaction;
use crate::{node_def, Error, Fragment, Node};
use lettera_model::{Attrs, NodeType};

fn formula(source: &str) -> Result<Node, Error> {
    let source = Node::new_text(source, Vec::new());
    let content = source.map_or_else(Fragment::empty, Fragment::from);
    Ok(Node::new(
        node_def(&NodeType::MathInline)?,
        None,
        content,
        Vec::new(),
    ))
}

/// Puts a formula in the line: the selected text becomes its source. The formula is selected.
pub fn insert_formula(tr: &mut Transaction) -> Done {
    let (from, to) = tr.selection().range(tr.doc());
    let (start, end) = tr.selection_ends()?;
    let index = start.index(start.depth());
    let fits = start.parent().is_textblock()
        && start.same_parent(&end)
        && start
            .parent()
            .can_replace_with(index, index, &NodeType::MathInline);
    if !fits {
        return Ok(false);
    }
    let source = tr.doc().text_between(from, to, " ");
    tr.replace_with(from, to, formula(&source)?)?;
    tr.set_selection(Selection::Node(from))?;
    Ok(true)
}

/// Gives another source to the formula at a position.
pub fn set_formula(tr: &mut Transaction, pos: usize, source: &str) -> Done {
    let node = tr.doc().node_at(pos);
    let Some(node) = node.filter(|node| node.kind() == &NodeType::MathInline) else {
        return Ok(false);
    };
    if node.text_content() == source {
        return Ok(false);
    }
    let end = pos + node.size();
    tr.replace_with(pos, end, formula(source)?)?;
    Ok(true)
}

/// Takes away the formula at a position, if it has nothing in it.
pub fn drop_blank_formula(tr: &mut Transaction, pos: usize) -> Done {
    let node = tr.doc().node_at(pos);
    let Some(node) = node.filter(|node| {
        node.kind() == &NodeType::MathInline && node.text_content().trim().is_empty()
    }) else {
        return Ok(false);
    };
    let size = node.size();
    tr.delete(pos, pos + size)?;
    Ok(true)
}

/// Puts the cursor after a formula, or where it was if it had nothing in it.
pub fn leave_formula(tr: &mut Transaction, pos: usize) -> Done {
    let node = tr.doc().node_at(pos);
    let Some(node) = node.filter(|node| node.kind() == &NodeType::MathInline) else {
        return Ok(false);
    };
    let end = pos + node.size();
    let was_blank = drop_blank_formula(tr, pos)?;
    tr.set_selection(Selection::cursor(if was_blank { pos } else { end }))?;
    Ok(true)
}

/// Makes the blocks a formula or a diagram: their text is the source.
pub fn turn_into_source(tr: &mut Transaction, kind: &NodeType) -> Done {
    set_node(tr, node_def(kind)?, &Attrs::new())
}
