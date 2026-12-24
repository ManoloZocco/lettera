//! Footnotes.

use lettera_model::{Attrs, NodeType, Value};

use super::Done;
use crate::fragment::Fragment;
use crate::node::{node_def, Node};
use crate::selection::Selection;
use crate::state::Transaction;

/// Puts the reference to a new note in place of the selection, and the note at the end of the
/// document, with a text to write over. `id` must be new. The number comes from
/// [`Transaction::settle`].
pub fn add_footnote(tr: &mut Transaction, id: &str, text: &str) -> Done {
    let (from, to) = tr.selection_ends()?;
    let (index, after) = (from.index(from.depth()), to.index_after(to.depth()));
    if !from.same_parent(&to)
        || !from
            .parent()
            .can_replace_with(index, after, &NodeType::FootnoteRef)
    {
        return Ok(false);
    }
    let mut attrs = Attrs::new();
    attrs.insert("id", Value::String(id.to_owned()));
    let node = |kind, content| -> Result<Node, crate::Error> {
        Ok(Node::new(
            node_def(&kind)?,
            Some(&attrs),
            content,
            Vec::new(),
        ))
    };
    let reference = node(NodeType::FootnoteRef, Fragment::empty())?;
    tr.replace_selection_with(reference, true)?;
    let text = Node::new_text(text, Vec::new()).map_or(Fragment::empty(), Fragment::from);
    let note = node(NodeType::FootnoteContent, text)?;
    let end = tr.doc().content().size();
    // The empty paragraph at the end goes after the note, not before.
    let last = tr.doc().content().last();
    let last = last.filter(|n| tr.doc().child_count() > 1 && n.content().is_empty());
    let empty = last.filter(|n| n.kind() == &NodeType::Paragraph);
    let start = end - empty.map_or(0, Node::size);
    let size = note.content().size();
    tr.insert(start, note)?;
    tr.set_selection(Selection::Text {
        anchor: start + 1,
        head: start + 1 + size,
    })?;
    Ok(true)
}
