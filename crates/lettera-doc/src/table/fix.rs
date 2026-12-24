//! Gives back its shape to a table whose rows have not all the same width.

use super::{
    cell_def, colspan, empty_cell, remove_columns, rowspan, widths_value, with_number, Problem,
    TableMap,
};
use crate::fragment::Fragment;
use crate::node::Node;
use crate::state::Transaction;
use crate::Error;
use lettera_model::NodeType;

/// How many times a table is looked at again after fixing it: once is almost always enough.
const ROUNDS: usize = 16;

/// Fixes the tables that are not in `before`, the document of when they were last fine.
pub(crate) fn fix_tables(tr: &mut Transaction, before: Option<&Node>) -> Result<(), Error> {
    let mut before = before.cloned();
    for _ in 0..ROUNDS {
        let doc = tr.doc().clone();
        let mut tables = Vec::new();
        match &before {
            Some(old) => changed_tables(old, &doc, 0, &mut tables),
            None => tables_in(&doc, 0, &mut tables),
        }
        let since = tr.steps().len();
        for (table, pos) in tables {
            fix_table(tr, since, &table, pos)?;
        }
        if tr.steps().len() == since {
            break;
        }
        before = Some(doc);
    }
    Ok(())
}

fn tables_in(node: &Node, start: usize, found: &mut Vec<(Node, usize)>) {
    // Nothing to look for in a text.
    if node.def().inline_content {
        return;
    }
    let mut pos = start;
    for child in node.content().iter() {
        if child.kind() == &NodeType::Table {
            found.push((child.clone(), pos));
        }
        tables_in(child, pos + 1, found);
        pos += child.size();
    }
}

/// The tables of the nodes that are not the same as in the old document.
fn changed_tables(old: &Node, new: &Node, start: usize, found: &mut Vec<(Node, usize)>) {
    if new.def().inline_content || old.is_same(new) {
        return;
    }
    let old = old.content().nodes();
    let (mut pos, mut next) = (start, 0);
    for (i, child) in new.content().iter().enumerate() {
        // A block that was already there, maybe a little further on.
        let near = old.iter().enumerate().take(i + 3).skip(next);
        if let Some((at, _)) = near.into_iter().find(|(_, n)| n.is_same(child)) {
            next = at + 1;
        } else {
            if child.kind() == &NodeType::Table {
                found.push((child.clone(), pos));
            }
            match old.get(next).filter(|n| n.same_markup(child)) {
                Some(before) => changed_tables(before, child, pos + 1, found),
                None => tables_in(child, pos + 1, found),
            }
        }
        pos += child.size();
    }
}

fn fix_table(tr: &mut Transaction, since: usize, table: &Node, pos: usize) -> Result<(), Error> {
    let map = TableMap::new(table);
    if map.problems.is_empty() {
        return Ok(());
    }
    let mut missing = vec![0; map.height];
    for problem in &map.problems {
        let (cell, attrs) = match problem {
            Problem::ZeroSized => {
                let start = tr.mapped(since, pos);
                return tr.delete(start, start + table.size());
            }
            Problem::Missing { row, n } => {
                missing[*row] += n;
                continue;
            }
            Problem::Collision { row, pos, n } => {
                let Some(cell) = table.node_at(*pos) else {
                    continue;
                };
                for row in missing.iter_mut().skip(*row).take(rowspan(cell)) {
                    *row += n;
                }
                (pos, remove_columns(cell.attrs(), colspan(cell) - n, *n))
            }
            Problem::OverlongRowspan { pos, n } => {
                let Some(cell) = table.node_at(*pos) else {
                    continue;
                };
                (pos, with_number(cell.attrs(), "rowspan", rowspan(cell) - n))
            }
            Problem::ColwidthMismatch { pos, colwidth } => {
                let Some(cell) = table.node_at(*pos) else {
                    continue;
                };
                let mut attrs = cell.attrs().clone();
                attrs.insert("colwidth", widths_value(colwidth.clone()));
                (pos, attrs)
            }
        };
        let at = tr.mapped(since, pos_in(pos, *cell));
        tr.set_node_markup(at, None, Some(&attrs))?;
    }
    let first = missing.iter().position(|n| *n > 0);
    let last = missing.iter().rposition(|n| *n > 0);
    let mut start = pos + 1;
    for (i, row) in table.content().iter().enumerate() {
        let end = start + row.size();
        if missing[i] > 0 {
            let def = match row.content().first() {
                Some(cell) => cell.def(),
                None => cell_def()?,
            };
            let cells = vec![empty_cell(def, None)?; missing[i]];
            // A cell deleted from the start of the first rows comes back at their start.
            let at_start = (i == 0 || first.map(|f| f + 1) == Some(i)) && last == Some(i);
            let side = if at_start { start + 1 } else { end - 1 };
            let at = tr.mapped(since, side);
            tr.insert(at, Fragment::from_nodes(cells))?;
        }
        start = end;
    }
    Ok(())
}

fn pos_in(table: usize, cell: usize) -> usize {
    table + 1 + cell
}
