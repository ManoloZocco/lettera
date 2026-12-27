//! What the keys and the menus of an editor do.
//!
//! A command works on a [`Transaction`] and answers whether it had something to do. If it answers
//! false, the transaction is as before: that is how several commands share a key, one after the
//! other until one answers true. To know if a command is possible, run it on a clone.

mod blocks;
mod format;
mod formulas;
pub mod keys;
mod lists;
mod marks;
mod notes;
mod tables;

use lettera_model::{Attrs, NodeDef, Value};

use crate::node::Node;
use crate::resolve::ResolvedPos;
use crate::state::Transaction;
use crate::Error;

pub use blocks::{
    block_to_leave, clear_nodes, create_paragraph_near, delete_current_node, delete_selection, exit_block,
    exit_code, exit_empty_line, join_backward, join_forward, join_textblock_backward,
    join_textblock_forward, lift, lift_empty_block, move_block, move_text, newline_in_code, select_all,
    select_node_backward, select_node_forward, select_parent_node, select_textblock_end,
    select_textblock_start, set_block_type, set_node, split_block, toggle_node, toggle_wrap,
    update_attributes, wrap_in,
};
pub use format::{
    change_picture, current_block, duplicate_selection, insert_blocks, insert_pictures, insert_plain_text, insert_rule, picture,
    set_callout_type,
    set_text_align, toggle_block, toggle_callout, trigger_before_cursor, turn_into, BlockType,
    CurrentBlock,
};
pub use formulas::{drop_blank_formula, insert_formula, leave_formula, set_formula, turn_into_source};
pub use lists::{lift_list_item, sink_list_item, split_list_item, toggle_list, wrap_in_list};
pub use marks::{
    clear_formatting, extend_mark_range, is_mark_active, link, mark_range, set_link, set_mark,
    toggle_mark, unset_all_marks, unset_mark,
};
pub use notes::add_footnote;
pub use tables::{
    add_column, add_row, delete_cell_selection, delete_column, delete_empty_row, delete_row, delete_selected_table,
    delete_table, duplicate_line, extend_cells, go_to_cell, go_to_next_cell_or_row, in_table,
    insert_table, merge_cells, merge_or_split, paste_cells, select_line, selected_texts, set_cell_attribute, set_selected_texts,
    split_cell, toggle_header, Header, trim_table,
};

pub use crate::paste::paste;

/// What a command answers: whether it did something.
pub type Done = Result<bool, Error>;

/// The first type of block of text that can come at this point.
fn default_block(at: crate::ContentMatch) -> Option<&'static NodeDef> {
    at.types().find(|def| crate::content::is_textblock(def))
}

/// The depth of the innermost ancestor, the root excluded, that satisfies `accept`.
pub(crate) fn find_ancestor(pos: &ResolvedPos, accept: impl Fn(&Node) -> bool) -> Option<usize> {
    (1..=pos.depth()).rev().find(|&d| accept(pos.node(d)))
}

/// Do the attributes contain those wanted?
fn includes(attrs: &Attrs, wanted: &Attrs) -> bool {
    wanted
        .iter()
        .all(|(name, value)| attrs.get(name).unwrap_or(&Value::Null) == value)
}

/// The attributes, with others set over them.
fn with_attrs(base: &Attrs, over: &Attrs) -> Attrs {
    let mut attrs = base.clone();
    for (name, value) in over.iter() {
        attrs.insert(name, value.clone());
    }
    attrs
}

/// The attributes that a node passes to the one that a split creates after it.
fn split_attrs(node: &Node) -> Attrs {
    let mut attrs = Attrs::new();
    for def in node.def().attrs.iter().filter(|a| a.keep_on_split) {
        if let Some(value) = node.attrs().get(def.name) {
            attrs.insert(def.name, value.clone());
        }
    }
    attrs
}

/// Is everything selected inside nodes of this type, with these attributes?
pub fn is_node_active(tr: &Transaction, def: &'static NodeDef, wanted: &Attrs) -> bool {
    let (from, to) = tr.selection().range(tr.doc());
    let (mut found, mut covered) = (false, 0);
    tr.doc().nodes_between(from, to, |node, pos, _, _| {
        if node.kind() == &def.kind && includes(node.attrs(), wanted) {
            found = true;
            covered += (pos + node.size()).min(to) - pos.max(from);
        }
        true
    });
    if from == to {
        found
    } else {
        covered >= to - from
    }
}

/// The marks that continue in the block that Enter starts: those of the text before the cursor,
/// or those chosen for the next text.
fn marks_kept_on_split(tr: &Transaction) -> Result<Option<Vec<crate::Mark>>, Error> {
    let marks = match tr.stored_marks() {
        Some(marks) => Some(marks.to_vec()),
        None => {
            let (from, to) = tr.selection_ends()?;
            (to.parent_offset() > 0).then(|| from.marks())
        }
    };
    Ok(marks.map(|mut marks| {
        marks.retain(|m| m.def().keep_on_split);
        marks
    }))
}
