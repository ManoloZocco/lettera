//! Pasting cells into a table: they go one over the other, from the cell of the cursor on.

use std::collections::HashSet;

use lettera_model::NodeDef;

use super::{
    cell_def, colspan, empty_cell, header_def, is_cell, is_row, remove_columns, rowspan,
    with_number, Rect, Table, MAX_PLACES,
};
use crate::fragment::Fragment;
use crate::node::{node_def, Node};
use crate::selection::Selection;
use crate::slice::Slice;
use crate::state::Transaction;
use crate::transform::Transform;
use crate::Error;
use lettera_model::NodeType;

/// Rows of cells that make a full rectangle.
struct Cells {
    width: usize,
    rows: Vec<Vec<Node>>,
}

/// Pastes a slice on the selected cells, or cells from `cell` on. False if the slice has no cells
/// and there are none selected: then it is pasted like any other.
pub(crate) fn paste(tr: &mut Transaction, slice: &Slice, cell: usize) -> Result<bool, Error> {
    let copied = pasted_cells(slice)?;
    let (cells, table, rect) = match (tr.selection(), copied) {
        (Selection::Cells { anchor, head }, copied) => {
            let table = Table::of_cell(tr.doc(), head).ok_or(Error::NoNode(head))?;
            let rect = table.rect(anchor, head).ok_or(Error::NoNode(anchor))?;
            let cells = match copied {
                Some(cells) => cells,
                None => Cells {
                    width: 1,
                    rows: vec![vec![fit(cell_def()?, slice)?]],
                },
            };
            let cells = cells.clip(rect.right - rect.left, rect.bottom - rect.top)?;
            (cells, table, rect)
        }
        (_, Some(cells)) => {
            let table = Table::of_cell(tr.doc(), cell).ok_or(Error::NoNode(cell))?;
            let rect = table.rect(cell, cell).ok_or(Error::NoNode(cell))?;
            (cells, table, rect)
        }
        _ => return Ok(false),
    };
    let width = table.map.width.max(rect.left + cells.width);
    let height = table.map.height.max(rect.top + cells.rows.len());
    if width.saturating_mul(height) > MAX_PLACES {
        return Ok(false);
    }
    insert_cells(tr, table, rect, cells)?;
    Ok(true)
}

/// The slice as the content of a node of the given type, completed where it is cut.
fn fit(def: &'static NodeDef, slice: &Slice) -> Result<Node, Error> {
    let node = Node::create_and_fill(def, None, Fragment::empty())
        .ok_or(Error::InvalidContent(def.name))?;
    let size = node.content().size();
    let mut tr = Transform::new(node);
    tr.replace(0, size, slice)?;
    Ok(tr.doc().clone())
}

fn pasted_cells(slice: &Slice) -> Result<Option<Cells>, Error> {
    let (mut open_start, mut open_end) = (slice.open_start, slice.open_end);
    let mut content = slice.content.clone();
    while content.len() == 1 {
        let Some(only) = content.first() else { break };
        if (open_start == 0 || open_end == 0) && only.kind() != &NodeType::Table {
            break;
        }
        open_start = open_start.saturating_sub(1);
        open_end = open_end.saturating_sub(1);
        content = only.content().clone();
    }
    let row = node_def(&NodeType::TableRow)?;
    let cells = |content: Fragment, open_start, open_end| -> Result<Vec<Node>, Error> {
        if open_start == 0 && open_end == 0 {
            return Ok(content.nodes().to_vec());
        }
        let slice = Slice {
            content,
            open_start,
            open_end,
        };
        Ok(fit(row, &slice)?.content().nodes().to_vec())
    };
    let rows = match content.first() {
        Some(first) if is_row(first) => {
            let last = content.len() - 1;
            let mut rows = Vec::new();
            for (i, row) in content.iter().enumerate() {
                let left = if i == 0 {
                    open_start.saturating_sub(1)
                } else {
                    0
                };
                let right = if i == last {
                    open_end.saturating_sub(1)
                } else {
                    0
                };
                rows.push(cells(row.content().clone(), left, right)?);
            }
            rows
        }
        Some(first) if is_cell(first) => vec![cells(content, open_start, open_end)?],
        _ => return Ok(None),
    };
    Ok(Cells::rectangle(rows)?.filter(|cells| cells.width > 0))
}

impl Cells {
    /// Completes the rows with empty cells. None if they would be too many.
    fn rectangle(mut rows: Vec<Vec<Node>>) -> Result<Option<Self>, Error> {
        let mut widths = vec![0; rows.len()];
        for (i, row) in rows.iter().enumerate() {
            for cell in row {
                let end = i + rowspan(cell);
                widths.resize(end.max(widths.len()), 0);
                for width in &mut widths[i..end] {
                    *width += colspan(cell);
                }
            }
        }
        let width = widths.iter().copied().max().unwrap_or(0);
        if width.saturating_mul(widths.len()) > MAX_PLACES {
            return Ok(None);
        }
        rows.resize(widths.len(), Vec::new());
        let empty = empty_cell(cell_def()?, None)?;
        for (row, own) in rows.iter_mut().zip(widths) {
            row.extend(std::iter::repeat_n(empty.clone(), width - own));
        }
        Ok(Some(Cells { width, rows }))
    }

    /// Cuts the cells to a size, or repeats them until they fill it.
    fn clip(mut self, width: usize, height: usize) -> Result<Self, Error> {
        if self.width != width {
            let empty = empty_cell(cell_def()?, None)?;
            // For each row, the columns taken by the cells of the rows above.
            let mut above = vec![0; self.rows.len()];
            for (i, row) in self.rows.iter_mut().enumerate() {
                let mut cells = Vec::new();
                let mut col = above[i];
                let mut source = row.iter().cycle();
                while col < width {
                    let mut cell = source.next().unwrap_or(&empty).clone();
                    let span = colspan(&cell);
                    if col + span > width {
                        let attrs = remove_columns(cell.attrs(), width - col, col + span - width);
                        cell = cell.with_attrs(&attrs);
                    }
                    col += colspan(&cell);
                    for taken in above.iter_mut().take(i + rowspan(&cell)).skip(i + 1) {
                        *taken += colspan(&cell);
                    }
                    cells.push(cell);
                }
                *row = cells;
            }
            self.width = width;
        }
        if self.rows.len() != height {
            let source = std::mem::take(&mut self.rows);
            for (i, row) in source.iter().cycle().take(height).enumerate() {
                let cells = row.iter().map(|cell| {
                    if i + rowspan(cell) > height {
                        cell.with_attrs(&with_number(cell.attrs(), "rowspan", height - i))
                    } else {
                        cell.clone()
                    }
                });
                self.rows.push(cells.collect());
            }
        }
        Ok(self)
    }
}

/// Puts the cells in the table, which grows if they do not fit. The cells across the edges of the
/// place where they go are divided.
fn insert_cells(
    tr: &mut Transaction,
    mut table: Table,
    at: Rect,
    cells: Cells,
) -> Result<(), Error> {
    let (top, left) = (at.top, at.left);
    let (bottom, right) = (top + cells.rows.len(), left + cells.width);
    grow(tr, &table, right, bottom)?;
    for row in [top, bottom] {
        table = table.again(tr.doc())?;
        divide_rows(tr, &table, left..right, row)?;
    }
    for col in [left, right] {
        table = table.again(tr.doc())?;
        divide_columns(tr, &table, top..bottom, col)?;
    }
    table = table.again(tr.doc())?;
    let since = tr.steps().len();
    for (row, cells) in (top..bottom).zip(cells.rows) {
        let from = table.start + table.map.position_at(row, left, &table.node);
        let to = table.start + table.map.position_at(row, right, &table.node);
        let slice = Slice::closed(Fragment::from_nodes(cells));
        let (from, to) = (tr.mapped(since, from), tr.mapped(since, to));
        tr.replace(from, to, &slice)?;
    }
    table = table.again(tr.doc())?;
    let corner = |row, col| table.map.at(row, col).map(|pos| table.start + pos);
    if let (Some(anchor), Some(head)) = (corner(top, left), corner(bottom - 1, right - 1)) {
        tr.set_selection(Selection::Cells { anchor, head })?;
    }
    Ok(())
}

/// Adds empty cells at the end of the rows, and empty rows, up to the given size.
fn grow(tr: &mut Transaction, table: &Table, width: usize, height: usize) -> Result<(), Error> {
    let map = &table.map;
    let since = tr.steps().len();
    let blank = |like: Option<&Node>| match like {
        Some(cell) if cell.kind() == &NodeType::TableHeader => empty_cell(header_def()?, None),
        _ => empty_cell(cell_def()?, None),
    };
    if width > map.width {
        let mut end = table.start;
        for row in table.node.content().iter() {
            end += row.size();
            let cells = vec![blank(row.content().last())?; width - map.width];
            let at = tr.mapped(since, end - 1);
            tr.insert(at, Fragment::from_nodes(cells))?;
        }
    }
    if height > map.height {
        let last = map.height.saturating_sub(1);
        let cells = (0..map.width.max(width)).map(|col| {
            let above = map.at(last, col).and_then(|pos| table.node.node_at(pos));
            blank(above)
        });
        let cells = cells.collect::<Result<Vec<_>, _>>()?;
        let row = Node::plain(node_def(&NodeType::TableRow)?, Fragment::from_nodes(cells));
        let at = tr.mapped(since, table.start + table.node.content().size());
        let rows = vec![row; height - map.height];
        tr.insert(at, Fragment::from_nodes(rows))?;
    }
    Ok(())
}

/// Divides the cells that go from the row above `row` into it.
fn divide_rows(
    tr: &mut Transaction,
    table: &Table,
    columns: std::ops::Range<usize>,
    row: usize,
) -> Result<(), Error> {
    let (map, since) = (&table.map, tr.steps().len());
    let mut seen = HashSet::new();
    for col in columns {
        let above = row.checked_sub(1).and_then(|above| map.at(above, col));
        let Some(pos) = map.at(row, col).filter(|pos| above == Some(*pos)) else {
            continue;
        };
        let Some(own) = map.find(pos).filter(|_| seen.insert(pos)) else {
            continue;
        };
        let cell = table.cell(pos)?;
        let upper = with_number(cell.attrs(), "rowspan", row.saturating_sub(own.top).max(1));
        let lower = with_number(
            cell.attrs(),
            "rowspan",
            own.bottom.saturating_sub(row).max(1),
        );
        let at = tr.mapped(since, table.start + pos);
        tr.set_node_markup(at, None, Some(&upper))?;
        let below = table.start + map.position_at(row, own.left, &table.node);
        let at = tr.mapped(since, below);
        tr.insert(at, empty_cell(cell.def(), Some(&lower))?)?;
    }
    Ok(())
}

/// Divides the cells that go from the column before `col` into it.
fn divide_columns(
    tr: &mut Transaction,
    table: &Table,
    rows: std::ops::Range<usize>,
    col: usize,
) -> Result<(), Error> {
    let (map, since) = (&table.map, tr.steps().len());
    let mut seen = HashSet::new();
    for row in rows {
        let before = col.checked_sub(1).and_then(|before| map.at(row, before));
        let Some(pos) = map.at(row, col).filter(|pos| before == Some(*pos)) else {
            continue;
        };
        let Some(own) = map.find(pos).filter(|_| seen.insert(pos)) else {
            continue;
        };
        let cell = table.cell(pos)?;
        let first = remove_columns(
            cell.attrs(),
            col.saturating_sub(own.left),
            own.right.saturating_sub(col),
        );
        let second = remove_columns(cell.attrs(), 0, col.saturating_sub(own.left));
        let at = tr.mapped(since, table.start + pos);
        tr.set_node_markup(at, None, Some(&first))?;
        tr.insert(at + cell.size(), empty_cell(cell.def(), Some(&second))?)?;
    }
    Ok(())
}
