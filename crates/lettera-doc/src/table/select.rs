//! Selections that would cut a table badly, and those that take their place.

use lettera_model::NodeType;

use super::{is_cell, Table};
use crate::node::Node;
use crate::resolve::ResolvedPos;
use crate::selection::Selection;
use crate::Error;

/// The selection to use in place of the given one; the same, if it is fine.
pub(crate) fn normalized(selection: Selection, doc: &Node) -> Result<Selection, Error> {
    let better = match selection {
        Selection::Node(pos) => doc.node_at(pos).and_then(|node| match node.kind() {
            NodeType::TableCell | NodeType::TableHeader => Some(Selection::Cells {
                anchor: pos,
                head: pos,
            }),
            NodeType::TableRow => {
                let table = Table::of_cell(doc, pos + 1)?;
                let (anchor, head) = table.whole(pos + 1, pos + 1, true)?;
                Some(Selection::Cells { anchor, head })
            }
            NodeType::Table => {
                let table = Table::new(node.clone(), pos + 1);
                Some(Selection::Cells {
                    anchor: pos + 2,
                    head: table.start + *table.map.cells.last()?,
                })
            }
            _ => None,
        }),
        Selection::Text { anchor, head } if anchor != head => {
            let (from, to) = selection.ends(doc)?;
            if only_crosses_edges(&from, &to) {
                Some(Selection::cursor(from.pos()))
            } else if to.parent_offset() == 0 && cell_of(&from) != cell_of(&to) {
                let depth = from.depth();
                Some(Selection::Text {
                    anchor: from.start(depth),
                    head: from.end(depth),
                })
            } else {
                None
            }
        }
        _ => None,
    };
    // In a table that is not in order there may be no such cells.
    Ok(better.filter(|s| s.check(doc).is_ok()).unwrap_or(selection))
}

/// Where the innermost cell around a position starts.
fn cell_of(pos: &ResolvedPos) -> Option<usize> {
    let depth = (1..=pos.depth()).rev().find(|&d| is_cell(pos.node(d)))?;
    Some(pos.before(depth))
}

/// Does the selection go from the end of a cell to the start of the next, with no text inside?
fn only_crosses_edges(from: &ResolvedPos, to: &ResolvedPos) -> bool {
    if to.pos() - from.pos() > 6 {
        return false;
    }
    // How many edges there are after the first position before something else begins.
    let (mut after, mut depth) = (from.pos(), Some(from.depth()));
    while let Some(d) = depth.filter(|&d| from.after(d + 1) >= from.end(d)) {
        depth = d.checked_sub(1);
        after += 1;
    }
    let before_to = (0..=to.depth())
        .rev()
        .take_while(|&d| to.before(d + 1) <= to.start(d))
        .count();
    let kind = depth.map(|d| from.node(d).kind());
    after + before_to == to.pos() && matches!(kind, Some(NodeType::TableRow | NodeType::Table))
}
