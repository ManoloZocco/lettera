//! What the editor corrects by itself after each change.

use std::collections::HashMap;

use lettera_model::{MarkType, NodeType, Value};

use crate::commands::clear_nodes;
use crate::node::{node_def, Node};
use crate::selection::Selection;
use crate::state::{State, Transaction};
use crate::table::{fix_tables, normalized};
use crate::{Error, Fragment};

impl Transaction {
    /// What the editor corrects by itself after each change: the tables that lost their shape,
    /// the selections that cut a table badly, the numbers of the notes, the paragraph that the
    /// document always has at its end. `before` is the state before the change.
    ///
    /// Done in a transaction of its own, it goes in the history with [`Recording::Continue`], or
    /// with [`Recording::Skip`] if the change did. [`Editor`] does all this.
    ///
    /// [`Editor`]: crate::Editor
    /// [`Recording::Continue`]: crate::Recording::Continue
    /// [`Recording::Skip`]: crate::Recording::Skip
    pub fn settle(&mut self, before: &State) -> Result<(), Error> {
        if !self.doc().is_same(before.doc()) {
            fix_tables(self, Some(before.doc()))?;
            number_notes(self)?;
        }
        end_with_paragraph(self)?;
        if !self.doc().is_same(before.doc()) {
            clear_formatting(self, before)?;
        }
        let current = self.selection();
        let selection = normalized(current, self.doc())?;
        if selection != current {
            self.set_selection(selection)?;
        }
        forget_link(self)
    }
}

/// Is there nothing in the node, except other empty ones?
fn is_blank(node: &Node) -> bool {
    !node.is_text()
        && (node.is_textblock() || !node.is_atom() && !node.is_leaf())
        && node.content().iter().all(is_blank)
}

/// Deleting all the document also takes away its headings and its lists.
fn clear_formatting(tr: &mut Transaction, before: &State) -> Result<(), Error> {
    if !is_blank(tr.doc()) || tr.doc() == before.doc() {
        return Ok(());
    }
    let (doc, selection) = (before.doc(), before.selection());
    let (from, to) = selection.range(doc);
    let start = Selection::at_start(doc).range(doc).0;
    let end = Selection::at_end(doc).range(doc).1;
    if from != to && (from, to) == (start, end) {
        clear_nodes(tr)?;
        tr.set_stored_marks(None);
    }
    Ok(())
}

/// A note has the number of its first reference: referring to it again does not count.
fn number_notes(tr: &mut Transaction) -> Result<(), Error> {
    let mut notes = Vec::new();
    tr.doc().descendants(|node, pos| {
        if matches!(
            node.kind(),
            NodeType::FootnoteRef | NodeType::FootnoteContent
        ) {
            notes.push((node.clone(), pos));
        }
        !node.is_text()
    });
    let id = |node: &Node| match node.attrs().get("id") {
        Some(Value::String(id)) => Some(id.clone()),
        _ => None,
    };
    let mut numbers = HashMap::new();
    for (node, _) in &notes {
        if node.kind() == &NodeType::FootnoteRef {
            let next = numbers.len() + 1;
            numbers.entry(id(node)).or_insert(next);
        }
    }
    for (node, pos) in notes {
        let Some(&number) = numbers.get(&id(&node)) else {
            continue;
        };
        let number = Value::Number(number as f64);
        if node.attrs().get("index") != Some(&number) {
            let mut attrs = node.attrs().clone();
            attrs.insert("index", number);
            // Neither changes size: the positions stay good.
            tr.set_node_markup(pos, None, Some(&attrs))?;
        }
    }
    Ok(())
}

fn end_with_paragraph(tr: &mut Transaction) -> Result<(), Error> {
    let last = tr.doc().content().last();
    if last.is_some_and(|n| n.kind() == &NodeType::Paragraph) {
        return Ok(());
    }
    let end = tr.doc().content().size();
    let paragraph = Node::plain(node_def(&NodeType::Paragraph)?, Fragment::empty());
    tr.insert(end, paragraph)
}

/// The next text is not part of a link that is no longer next to the cursor.
fn forget_link(tr: &mut Transaction) -> Result<(), Error> {
    let linked = |marks: &[crate::Mark]| marks.iter().any(|m| m.kind() == &MarkType::Link);
    if !tr.stored_marks().is_some_and(linked) {
        return Ok(());
    }
    let Some(cursor) = tr.cursor()? else {
        return Ok(());
    };
    let near = [cursor.node_before(), cursor.node_after()];
    if near.iter().flatten().any(|n| linked(n.marks())) {
        return Ok(());
    }
    tr.remove_stored_mark(&MarkType::Link)
}
