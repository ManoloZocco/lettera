//! Plain text as a document: a paragraph for each line, and nothing else. A file of code or the field
//! of a dialog is edited with the same editor, without what makes sense only in a rich text.

use lettera_model::NodeType;

use crate::fragment::Fragment;
use crate::node::{node_def, Node};
use crate::slice::Slice;
use crate::state::Transaction;
use crate::Error;

fn lines(text: &str) -> Result<Fragment, Error> {
    let def = node_def(&NodeType::Paragraph)?;
    let line = |line: &str| {
        let text = Node::new_text(line, Vec::new());
        Node::new(def, None, text.map_or(Fragment::empty(), Fragment::from), Vec::new())
    };
    Ok(Fragment::from_nodes(text.split('\n').map(line).collect()))
}

/// The document of a text, whose lines end in `\n`.
pub fn document(text: &str) -> Result<Node, Error> {
    Ok(Node::new(node_def(&NodeType::Doc)?, None, lines(text)?, Vec::new()))
}

/// The text of a document made by [`document`], or of a piece of it.
pub fn text(content: &Fragment) -> String {
    let mut out = String::new();
    for (ix, node) in content.iter().enumerate() {
        if ix > 0 && node.is_block() {
            out.push('\n');
        }
        match node.text() {
            Some(text) => out.push_str(text),
            None => node.content().iter().filter_map(Node::text).for_each(|text| out.push_str(text)),
        }
    }
    out
}

/// Puts a text, that can have more lines, in place of the selection.
pub fn insert(tr: &mut Transaction, text: &str) -> Result<bool, Error> {
    if text.contains('\n') {
        tr.replace_selection(&Slice { content: lines(text)?, open_start: 1, open_end: 1 })?;
    } else {
        tr.insert_text(text)?;
    }
    Ok(true)
}

/// The spaces and the tabs at the start of a line.
fn indent(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// A new line, that starts where this one does.
pub(crate) fn enter(tr: &mut Transaction) -> Result<bool, Error> {
    let (from, _) = tr.selection_ends()?;
    let line = from.parent().text_content();
    let before = from.parent_offset();
    let indent = indent(&line).encode_utf16().count().min(before);
    let start: String = line.chars().take(indent).collect();
    insert(tr, &format!("\n{start}"))
}

/// Moves the selected lines one step in or out; with nothing selected, Tab writes a tab.
pub(crate) fn tab(tr: &mut Transaction, back: bool, step: &str) -> Result<bool, Error> {
    let (from, to) = tr.selection().range(tr.doc());
    if from == to && !back {
        return insert(tr, step);
    }
    let mut starts = Vec::new();
    let mut pos = 0;
    for line in tr.doc().content().iter() {
        let end = pos + line.size();
        // A line where the selection only ends is not selected.
        if end > from && (pos + 1 < to || from == to && pos < to) {
            starts.push((pos + 1, line.text_content()));
        }
        pos = end;
    }
    for (start, line) in starts.into_iter().rev() {
        if !back {
            if !line.is_empty() {
                tr.insert_text_at(step, start, start)?;
            }
            continue;
        }
        let extra = match line.strip_prefix(step) {
            Some(_) => step.len(),
            None if line.starts_with('\t') => 1,
            None => line.bytes().take_while(|b| *b == b' ').count().min(step.len()),
        };
        if extra > 0 {
            tr.delete(start, start + extra)?;
        }
    }
    Ok(tr.doc_changed())
}
