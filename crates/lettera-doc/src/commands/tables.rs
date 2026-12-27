//! Commands on tables.

use std::collections::HashSet;

use lettera_model::{NodeDef, NodeType, Value};

use super::Done;
use crate::fragment::Fragment;
use crate::map::Bias;
use crate::node::{node_def, Node};
use crate::selection::Selection;
use crate::slice::Slice;
use crate::state::Transaction;
use crate::table::{
    add_columns, cell_around, cell_def, colspan, empty_cell, header_def, is_cell, remove_columns,
    rowspan, single_column, with_number, Axis, Rect, Table,
};
use crate::Error;

/// The selected cells, or the one around the cursor.
struct Selected {
    table: Table,
    rect: Rect,
    /// The position of the cell: the last one, if there are several.
    cell: usize,
}

fn selected(tr: &Transaction) -> Result<Option<Selected>, Error> {
    let (anchor, head) = match tr.selection() {
        Selection::Cells { anchor, head } => (anchor, head),
        selection => {
            let (_, head) = selection.anchor_head(tr.doc());
            match cell_around(&tr.doc().resolve(head)?) {
                Some(cell) => (cell, cell),
                None => return Ok(None),
            }
        }
    };
    let found = Table::of_cell(tr.doc(), head).and_then(|table| {
        let rect = table.rect(anchor, head)?;
        let cell = anchor.max(head);
        Some(Selected { table, rect, cell })
    });
    Ok(found)
}

fn def_at(table: &Table, row: usize, col: usize) -> Option<&'static NodeDef> {
    table.node.node_at(table.map.at(row, col)?).map(Node::def)
}

fn is_header(def: Option<&'static NodeDef>) -> bool {
    def.is_some_and(|def| def.kind == NodeType::TableHeader)
}

/// After removing rows or columns the cursor stays in the table, at its end if where it was has
/// gone. `before` is the position of the table.
fn stay_in_table(tr: &mut Transaction, before: usize) -> Result<(), Error> {
    let (from, _) = tr.selection_ends()?;
    let innermost = super::find_ancestor(&from, |n| n.kind() == &NodeType::Table);
    if innermost.map(|depth| from.before(depth)) == Some(before) {
        return Ok(());
    }
    if let Some(table) = tr.doc().node_at(before) {
        let end = tr.doc().resolve(before + table.size() - 1)?;
        tr.set_selection(Selection::near(&end, Bias::Before))?;
    }
    Ok(())
}

/// Puts a table in place of the selection, with the cursor in its first cell.
pub fn insert_table(tr: &mut Transaction, rows: usize, columns: usize, header: bool) -> Done {
    let row = node_def(&NodeType::TableRow)?;
    let line = |def| -> Result<Node, Error> {
        let cells = vec![empty_cell(def, None)?; columns.max(1)];
        Ok(Node::plain(row, Fragment::from_nodes(cells)))
    };
    let mut lines = vec![line(cell_def()?)?; rows.max(1)];
    if header {
        lines[0] = line(header_def()?)?;
    }
    let table = Node::plain(node_def(&NodeType::Table)?, Fragment::from_nodes(lines));
    let (from, _) = tr.selection().range(tr.doc());
    tr.replace_selection_with(table, true)?;
    let end = tr.doc().content().size();
    let near = Selection::near(&tr.doc().resolve((from + 1).min(end))?, Bias::After);
    tr.set_selection(near)?;
    Ok(true)
}

/// Adds a column on a side of the selected ones.
pub fn add_column(tr: &mut Transaction, side: Bias) -> Done {
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    let col = if side == Bias::Before {
        rect.left
    } else {
        rect.right
    };
    let map = &table.map;
    // The cells are like those of the column before, but a column of headers has only one next to
    // it if that is a header too.
    let like = col.saturating_sub(1);
    let header = (0..map.height).all(|row| is_header(def_at(&table, row, like)));
    let like = if !header {
        Some(like)
    } else if col == 0 || col == map.width {
        None
    } else {
        Some(col)
    };
    let since = tr.steps().len();
    let mut row = 0;
    while row < map.height {
        let here = map.at(row, col);
        let crossed = here.filter(|_| col > 0 && map.at(row, col - 1) == here);
        if let Some(pos) = crossed {
            let cell = table.cell(pos)?;
            let left = map.find(pos).map_or(0, |r| r.left);
            let attrs = add_columns(cell.attrs(), col - left, 1);
            let at = tr.mapped(since, table.start + pos);
            tr.set_node_markup(at, None, Some(&attrs))?;
            row += rowspan(cell);
        } else {
            let def = match like.and_then(|like| def_at(&table, row, like)) {
                Some(def) => def,
                None => cell_def()?,
            };
            let pos = map.position_at(row, col, &table.node);
            let at = tr.mapped(since, table.start + pos);
            tr.insert(at, empty_cell(def, None)?)?;
            row += 1;
        }
    }
    Ok(true)
}

fn remove_column(tr: &mut Transaction, table: &Table, col: usize) -> Result<(), Error> {
    let since = tr.steps().len();
    let map = &table.map;
    let mut row = 0;
    while row < map.height {
        let Some(pos) = map.at(row, col) else {
            row += 1;
            continue;
        };
        let cell = table.cell(pos)?;
        let at = tr.mapped(since, table.start + pos);
        let own = map.find(pos).ok_or(Error::NoNode(pos))?;
        if own.right - own.left > 1 {
            let attrs = remove_columns(cell.attrs(), col - own.left, 1);
            tr.set_node_markup(at, None, Some(&attrs))?;
        } else {
            tr.delete(at, at + cell.size())?;
        }
        row += rowspan(cell);
    }
    Ok(())
}

/// Deletes the selected columns, unless they are all.
pub fn delete_column(tr: &mut Transaction) -> Done {
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    if rect.left == 0 && rect.right == table.map.width {
        return Ok(false);
    }
    delete_lines(tr, table, rect.left..rect.right, remove_column)
}

fn delete_lines(
    tr: &mut Transaction,
    mut table: Table,
    lines: std::ops::Range<usize>,
    remove: fn(&mut Transaction, &Table, usize) -> Result<(), Error>,
) -> Done {
    for line in lines.rev() {
        table = table.again(tr.doc())?;
        remove(tr, &table, line)?;
    }
    stay_in_table(tr, table.start - 1)?;
    Ok(true)
}

/// Adds a row on a side of the selected ones.
pub fn add_row(tr: &mut Transaction, side: Bias) -> Done {
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    let row = if side == Bias::Before {
        rect.top
    } else {
        rect.bottom
    };
    let map = &table.map;
    let like = row.saturating_sub(1);
    let header = (0..map.width).all(|col| is_header(def_at(&table, like, col)));
    let like = if !header {
        Some(like)
    } else if row == 0 || row == map.height {
        None
    } else {
        Some(row)
    };
    let mut cells = Vec::new();
    let mut col = 0;
    while col < map.width {
        let here = map.at(row, col);
        let crossed = here.filter(|_| row > 0 && map.at(row - 1, col) == here);
        if let Some(pos) = crossed {
            let cell = table.cell(pos)?;
            let attrs = with_number(cell.attrs(), "rowspan", rowspan(cell) + 1);
            tr.set_node_markup(table.start + pos, None, Some(&attrs))?;
            col += colspan(cell);
        } else {
            let def = match like.and_then(|like| def_at(&table, like, col)) {
                Some(def) => def,
                None => cell_def()?,
            };
            cells.push(empty_cell(def, None)?);
            col += 1;
        }
    }
    let pos = table.start + table.row_start(row);
    let new = Node::plain(node_def(&NodeType::TableRow)?, Fragment::from_nodes(cells));
    tr.insert(pos, new)?;
    Ok(true)
}

fn remove_row(tr: &mut Transaction, table: &Table, row: usize) -> Result<(), Error> {
    let map = &table.map;
    let from = table.start + table.row_start(row);
    let size = table.node.child(row).map_or(0, Node::size);
    let since = tr.steps().len();
    tr.delete(from, from + size)?;
    let mut seen = HashSet::new();
    for col in 0..map.width {
        let Some(pos) = map.at(row, col).filter(|pos| seen.insert(*pos)) else {
            continue;
        };
        let cell = table.cell(pos)?;
        let shorter = || with_number(cell.attrs(), "rowspan", rowspan(cell).max(2) - 1);
        if row > 0 && map.at(row - 1, col) == Some(pos) {
            // It starts above: it only gets shorter.
            let at = tr.mapped(since, table.start + pos);
            tr.set_node_markup(at, None, Some(&shorter()))?;
        } else if map.at(row + 1, col) == Some(pos) {
            // It goes on below: it moves to the next row.
            let moved = cell.with_attrs(&shorter());
            let next = map.position_at(row + 1, col, &table.node);
            let at = tr.mapped(since, table.start + next);
            tr.insert(at, moved)?;
        }
    }
    Ok(())
}

/// Deletes the selected rows, unless they are all.
pub fn delete_row(tr: &mut Transaction) -> Done {
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    if rect.top == 0 && rect.bottom == table.map.height {
        return Ok(false);
    }
    delete_lines(tr, table, rect.top..rect.bottom, remove_row)
}

/// Takes away the last rows of the table, or the last columns, up to `count` of them: it stops at the first
/// that has something in it, and one always stays.
pub fn trim_table(tr: &mut Transaction, axis: Axis, count: usize) -> Done {
    let Some(Selected { table, .. }) = selected(tr)? else {
        return Ok(false);
    };
    let map = &table.map;
    let rows = axis == Axis::Horizontal;
    let (all, across) = if rows { (map.height, map.width) } else { (map.width, map.height) };
    let is_empty = |line: usize| {
        (0..across).all(|other| {
            let (row, col) = if rows { (line, other) } else { (other, line) };
            let cell = map.at(row, col).and_then(|at| tr.doc().node_at(table.start + at));
            cell.is_none_or(|cell| cell.text_content().trim().is_empty())
        })
    };
    let least = all.saturating_sub(count).max(1);
    let first = (least..all).rev().take_while(|line| is_empty(*line)).last();
    match first {
        Some(first) => delete_lines(tr, table, first..all, if rows { remove_row } else { remove_column }),
        None => Ok(false),
    }
}

/// Deletes the table around the selection.
pub fn delete_table(tr: &mut Transaction) -> Done {
    let (anchor, _) = tr.selection().anchor_head(tr.doc());
    let anchor = tr.doc().resolve(anchor)?;
    match super::find_ancestor(&anchor, |n| n.kind() == &NodeType::Table) {
        Some(depth) => {
            tr.delete(anchor.before(depth), anchor.after(depth))?;
            Ok(true)
        }
        None => Ok(false),
    }
}

/// If the cursor, or the selection, is in a table.
pub fn in_table(tr: &Transaction) -> bool {
    let selection = tr.selection();
    let (_, head) = selection.anchor_head(tr.doc());
    matches!(selection, Selection::Cells { .. }) || tr.doc().resolve(head).is_ok_and(|head| cell_around(&head).is_some())
}

/// Selects the whole rows, or the whole columns, that the selection touches.
pub fn select_line(tr: &mut Transaction, axis: Axis) -> Done {
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    let map = &table.map;
    let first = map.at(rect.top, rect.left);
    let last = map.at(rect.bottom - 1, rect.right - 1);
    let whole = first.zip(last).and_then(|(first, last)| {
        let (first, last) = (table.start + first, table.start + last);
        table.whole(first, last, axis == Axis::Horizontal)
    });
    let Some((anchor, head)) = whole else {
        return Ok(false);
    };
    tr.set_selection(Selection::Cells { anchor, head })?;
    Ok(true)
}

/// Puts a copy of the selected rows after them, or of the selected columns. The rows that a merged
/// cell ties together are copied together.
pub fn duplicate_line(tr: &mut Transaction, axis: Axis) -> Done {
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    let map = &table.map;
    let rows = axis == Axis::Horizontal;
    let (mut from, mut to, count, across) = if rows {
        (rect.top, rect.bottom, map.height, map.width)
    } else {
        (rect.left, rect.right, map.width, map.height)
    };
    let at = |line, other| if rows { map.at(line, other) } else { map.at(other, line) };
    // Is there a cell on both sides of this edge?
    let tied = |edge| (0..across).any(|other| at(edge - 1, other) == at(edge, other));
    while from > 0 && tied(from) {
        from -= 1;
    }
    while to < count && tied(to) {
        to += 1;
    }
    if rows {
        let copies = (from..to).filter_map(|row| table.node.child(row).cloned());
        let at = table.start + table.row_start(to);
        tr.insert(at, Fragment::from_nodes(copies.collect()))?;
        return Ok(true);
    }
    let since = tr.steps().len();
    for row in 0..map.height {
        // Those that start in this row: the others are copied with theirs.
        let mut cells: Vec<usize> = (from..to)
            .filter_map(|col| map.at(row, col))
            .filter(|pos| map.find(*pos).is_some_and(|rect| rect.top == row))
            .collect();
        cells.dedup();
        let copies = cells.iter().map(|pos| table.cell(*pos).cloned());
        let copies = copies.collect::<Result<Vec<_>, _>>()?;
        let pos = map.position_at(row, to, &table.node);
        let at = tr.mapped(since, table.start + pos);
        tr.insert(at, Fragment::from_nodes(copies))?;
    }
    Ok(true)
}

/// Does a cell go over an edge of the rectangle?
fn sticks_out(table: &Table, rect: Rect) -> bool {
    // Is the place before `edge` covered by the same cell as the one after?
    let across = |edge: usize, place: &dyn Fn(usize) -> Option<usize>| {
        let before = edge.checked_sub(1).and_then(place);
        before.is_some() && before == place(edge)
    };
    let rows =
        |edge| (rect.left..rect.right).any(|col| across(edge, &|row| table.map.at(row, col)));
    let columns =
        |edge| (rect.top..rect.bottom).any(|row| across(edge, &|col| table.map.at(row, col)));
    rows(rect.top) || rows(rect.bottom) || columns(rect.left) || columns(rect.right)
}

fn is_blank(cell: &Node) -> bool {
    let only = cell.child(0).filter(|_| cell.child_count() == 1);
    only.is_some_and(|block| block.is_textblock() && block.content().is_empty())
}

/// Makes one cell of the selected ones, with the content of all.
pub fn merge_cells(tr: &mut Transaction) -> Done {
    if !matches!(tr.selection(), Selection::Cells { anchor, head } if anchor != head) {
        return Ok(false);
    }
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    let cells = table.map.cells_in(rect);
    let Some((&first, others)) = cells.split_first().filter(|_| !sticks_out(&table, rect)) else {
        return Ok(false);
    };
    let since = tr.steps().len();
    let mut content = Fragment::empty();
    for &pos in others {
        let cell = table.cell(pos)?;
        if !is_blank(cell) {
            content = content.append(cell.content());
        }
        let at = tr.mapped(since, table.start + pos);
        tr.delete(at, at + cell.size())?;
    }
    let cell = table.cell(first)?;
    let span = colspan(cell);
    let attrs = add_columns(
        cell.attrs(),
        span,
        (rect.right - rect.left).saturating_sub(span),
    );
    let attrs = with_number(&attrs, "rowspan", rect.bottom - rect.top);
    let at = table.start + first;
    tr.set_node_markup(at, None, Some(&attrs))?;
    if !content.is_empty() {
        let end = at + 1 + cell.content().size();
        let start = if is_blank(cell) { at + 1 } else { end };
        tr.replace_with(start, end, content)?;
    }
    tr.set_selection(Selection::Cells {
        anchor: at,
        head: at,
    })?;
    Ok(true)
}

/// Divides a merged cell again; the content stays in the first one.
pub fn split_cell(tr: &mut Transaction) -> Done {
    let several = matches!(tr.selection(), Selection::Cells { anchor, head } if anchor != head);
    let Some(Selected { table, rect, cell }) = selected(tr)?.filter(|_| !several) else {
        return Ok(false);
    };
    let node = table.cell(cell - table.start)?.clone();
    if colspan(&node) == 1 && rowspan(&node) == 1 {
        return Ok(false);
    }
    let since = tr.steps().len();
    let mut last = None;
    for row in rect.top..rect.bottom {
        let mut pos = table.map.position_at(row, rect.left, &table.node);
        if row == rect.top {
            pos += node.size();
        }
        for column in 0..rect.right - rect.left {
            if (row, column) == (rect.top, 0) {
                continue;
            }
            let at = tr.mapped(since, table.start + pos);
            let attrs = single_column(node.attrs(), column);
            tr.insert(at, empty_cell(node.def(), Some(&attrs))?)?;
            last = Some(at);
        }
    }
    tr.set_node_markup(cell, None, Some(&single_column(node.attrs(), 0)))?;
    if let Selection::Cells { anchor, .. } = tr.selection() {
        tr.set_selection(Selection::Cells {
            anchor,
            head: last.unwrap_or(anchor),
        })?;
    }
    Ok(true)
}

/// Merges the selected cells, or divides the one that is selected.
pub fn merge_or_split(tr: &mut Transaction) -> Done {
    Ok(merge_cells(tr)? || split_cell(tr)?)
}

/// Sets an attribute of the selected cells. If the last one already has it, there is nothing to
/// do.
pub fn set_cell_attribute(tr: &mut Transaction, name: &str, value: &Value) -> Done {
    let Some(Selected { table, rect, cell }) = selected(tr)? else {
        return Ok(false);
    };
    let has = |node: &Node| node.attrs().get(name).unwrap_or(&Value::Null) == value;
    if has(table.cell(cell - table.start)?) {
        return Ok(false);
    }
    for pos in table.map.cells_in(rect) {
        let node = table.cell(pos)?;
        if !has(node) {
            let mut attrs = node.attrs().clone();
            attrs.insert(name, value.clone());
            tr.set_node_markup(table.start + pos, None, Some(&attrs))?;
        }
    }
    Ok(true)
}

/// Which cells become headers, or stop being so.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Header {
    /// The first row.
    Row,
    /// The first column.
    Column,
    /// The selected cells.
    Cells,
}

/// Turns cells into headers, or headers into cells.
pub fn toggle_header(tr: &mut Transaction, which: Header) -> Done {
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    let map = &table.map;
    let is_header = |pos: &usize| {
        let cell = table.node.node_at(*pos);
        cell.is_some_and(|c| c.kind() == &NodeType::TableHeader)
    };
    let row = |left| Rect {
        left,
        top: 0,
        right: map.width,
        bottom: 1,
    };
    let column = |top| Rect {
        left: 0,
        top,
        right: 1,
        bottom: map.height,
    };
    let row_is_header = map.cells_in(row(0)).iter().all(is_header);
    let column_is_header = map.cells_in(column(0)).iter().all(is_header);
    // The corner belongs to both: it does not change if the other one is of headers.
    let (cells, on) = match which {
        Header::Row => (
            map.cells_in(row(usize::from(column_is_header))),
            row_is_header,
        ),
        Header::Column => (
            map.cells_in(column(usize::from(row_is_header))),
            column_is_header,
        ),
        Header::Cells => {
            let mut cells = map.cells_in(rect);
            let on = cells.iter().any(is_header);
            if on {
                cells.retain(is_header);
            }
            (cells, on)
        }
    };
    let def = if on { cell_def()? } else { header_def()? };
    for pos in cells {
        let attrs = table.cell(pos)?.attrs().clone();
        tr.set_node_markup(table.start + pos, Some(def), Some(&attrs))?;
    }
    Ok(true)
}

/// Selects the content of the next cell, or of the previous one.
pub fn go_to_cell(tr: &mut Transaction, side: Bias) -> Done {
    match selected(tr)? {
        Some(Selected { cell, .. }) => enter_cell_beside(tr, cell, side),
        None => Ok(false),
    }
}

/// Selects the content of the cell after another, in the order of the document, or before it.
fn enter_cell_beside(tr: &mut Transaction, cell: usize, side: Bias) -> Done {
    let Some(table) = Table::of_cell(tr.doc(), cell) else {
        return Ok(false);
    };
    let mut cells = Vec::new();
    table.node.descendants(|node, pos| {
        if is_cell(node) {
            cells.push((table.start + pos, node.size()));
        }
        !is_cell(node)
    });
    let index = cells.iter().position(|(pos, _)| *pos == cell);
    let next = index.and_then(|i| match side {
        Bias::Before => i.checked_sub(1),
        Bias::After => Some(i + 1),
    });
    let Some(&(pos, size)) = next.and_then(|i| cells.get(i)) else {
        return Ok(false);
    };
    let (start, end) = (tr.doc().resolve(pos)?, tr.doc().resolve(pos + size)?);
    tr.set_selection(Selection::between(&start, &end))?;
    Ok(true)
}

/// Tab in a table: the next cell. After the last one, a new row.
pub fn go_to_next_cell_or_row(tr: &mut Transaction) -> Done {
    let Some(Selected { cell, .. }) = selected(tr)? else {
        return Ok(false);
    };
    // The new row is after the cell, which stays where it is.
    Ok(enter_cell_beside(tr, cell, Bias::After)?
        || (add_row(tr, Bias::After)? && enter_cell_beside(tr, cell, Bias::After)?))
}

/// Selects one more row or column of cells, from the ones that are selected or from the cell of
/// the cursor.
pub fn extend_cells(tr: &mut Transaction, axis: Axis, side: Bias) -> Done {
    let (anchor, head) = match tr.selection() {
        Selection::Cells { anchor, head } => (anchor, head),
        _ => match selected(tr)? {
            Some(Selected { cell, .. }) => (cell, cell),
            None => return Ok(false),
        },
    };
    let Some(table) = Table::of_cell(tr.doc(), head) else {
        return Ok(false);
    };
    let next = table
        .map
        .next(head - table.start, axis, side == Bias::After);
    let Some(next) = next else {
        return Ok(false);
    };
    tr.set_selection(Selection::Cells {
        anchor,
        head: table.start + next,
    })?;
    Ok(true)
}

/// Pastes in a table: cells go over those from the cursor on, or over the selected ones, repeated
/// until they fill them. False if there are no cells to paste and none selected, or no table.
pub fn paste_cells(tr: &mut Transaction, slice: &Slice) -> Done {
    match selected(tr)? {
        Some(Selected { cell, .. }) => crate::table::paste(tr, slice, cell),
        None => Ok(false),
    }
}

/// The texts of the selected cells, row by row. A merged cell is written once, in its first place,
/// as spreadsheets do. None if there are no cells selected.
pub fn selected_texts(tr: &Transaction) -> Result<Option<Vec<Vec<String>>>, Error> {
    if !matches!(tr.selection(), Selection::Cells { .. }) {
        return Ok(None);
    }
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(None);
    };
    let mut seen = HashSet::new();
    let rows = (rect.top..rect.bottom).map(|row| {
        let cells = (rect.left..rect.right).map(|col| {
            let pos = table.map.at(row, col).filter(|pos| seen.insert(*pos));
            let cell = pos.and_then(|pos| table.node.node_at(pos));
            cell.map_or(String::new(), Node::text_content)
        });
        cells.collect()
    });
    Ok(Some(rows.collect()))
}

/// Writes texts in the selected cells, repeated until they fill them. The first text of a merged
/// cell wins.
pub fn set_selected_texts(tr: &mut Transaction, texts: &[Vec<String>]) -> Done {
    let width = texts.iter().map(Vec::len).max().unwrap_or(0);
    if width == 0 || !matches!(tr.selection(), Selection::Cells { .. }) {
        return Ok(false);
    }
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    let paragraph = node_def(&NodeType::Paragraph)?;
    let since = tr.steps().len();
    let mut seen = HashSet::new();
    for row in rect.top..rect.bottom {
        for col in rect.left..rect.right {
            let Some(pos) = table.map.at(row, col).filter(|pos| seen.insert(*pos)) else {
                continue;
            };
            let line = &texts[(row - rect.top) % texts.len()];
            let text = line
                .get((col - rect.left) % width)
                .map_or("", String::as_str);
            let text = Node::new_text(text, Vec::new()).map_or(Fragment::empty(), Fragment::from);
            let content = Fragment::from(Node::plain(paragraph, text));
            let cell = table.cell(pos)?;
            if cell.content() != &content {
                let start = tr.mapped(since, table.start + pos + 1);
                tr.replace_with(start, start + cell.content().size(), content)?;
            }
        }
    }
    Ok(true)
}

/// Empties the selected cells.
pub fn delete_cell_selection(tr: &mut Transaction) -> Done {
    let Some((start, cells)) = tr.selection().cells_of_table(tr.doc()) else {
        return Ok(false);
    };
    let blank = empty_cell(cell_def()?, None)?.content().clone();
    let since = tr.steps().len();
    for (pos, cell) in cells {
        if cell.content() == &blank {
            continue;
        }
        let from = start + pos + 1;
        let at = tr.mapped(since, from);
        let end = tr.mapped(since, from + cell.content().size());
        tr.replace_with(at, end, blank.clone())?;
    }
    Ok(true)
}

/// Deletes the row, if all of it is selected, nothing else is, and it is already empty: the first time
/// [`delete_cell_selection`] empties it.
pub fn delete_empty_row(tr: &mut Transaction) -> Done {
    if !matches!(tr.selection(), Selection::Cells { .. }) {
        return Ok(false);
    }
    let Some(Selected { table, rect, .. }) = selected(tr)? else {
        return Ok(false);
    };
    if rect.bottom - rect.top != 1 || rect.right - rect.left != table.map.width {
        return Ok(false);
    }
    for pos in table.map.cells_in(rect) {
        if !is_blank(table.cell(pos)?) {
            return Ok(false);
        }
    }
    delete_row(tr)
}

/// Deletes the table, if all its cells are selected.
pub fn delete_selected_table(tr: &mut Transaction) -> Done {
    let cells = tr.selection().cells(tr.doc());
    let table = cells
        .first()
        .and_then(|&cell| Table::of_cell(tr.doc(), cell));
    match table {
        Some(table)
            if cells.len()
                == table
                    .node
                    .content()
                    .iter()
                    .map(Node::child_count)
                    .sum::<usize>() =>
        {
            delete_table(tr)
        }
        _ => Ok(false),
    }
}
