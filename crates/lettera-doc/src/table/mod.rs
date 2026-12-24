//! Tables: which cell is where, and how a table that lost its shape gets it back.

mod fix;
mod paste;
mod select;

use std::collections::HashSet;

use lettera_model::{Attrs, NodeDef, NodeType, Value};

use crate::fragment::Fragment;
use crate::node::{node_def, Node};
use crate::resolve::ResolvedPos;
use crate::Error;

pub(crate) use fix::fix_tables;
pub(crate) use paste::paste;
pub(crate) use select::normalized;

/// The most columns or rows that a cell can take, as in HTML: a file with a huge number must not
/// fill the memory.
const MAX_SPAN: usize = 1000;
/// The most places in the grid of a table. A bigger one can be read, but its cells cannot be
/// selected or moved.
const MAX_PLACES: usize = 1_000_000;

/// A rectangle of cells: the end sides are excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    /// The first column.
    pub left: usize,
    /// The first row.
    pub top: usize,
    /// The column after the last one.
    pub right: usize,
    /// The row after the last one.
    pub bottom: usize,
}

/// The two directions in a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axis {
    /// From one column to another.
    Horizontal,
    /// From one row to another.
    Vertical,
}

/// What is wrong in a table. The positions are those of the cells, from the start of the table.
#[derive(Debug, Clone, PartialEq)]
enum Problem {
    /// The cell goes over others, for `n` columns.
    Collision { row: usize, pos: usize, n: usize },
    /// The cell goes `n` rows past the last one.
    OverlongRowspan { pos: usize, n: usize },
    /// The row misses `n` cells.
    Missing { row: usize, n: usize },
    /// The cell has not the widths of its columns.
    ColwidthMismatch { pos: usize, colwidth: Vec<f64> },
    /// The table has no cells.
    ZeroSized,
}

/// Which cell covers each place of the grid of a table.
#[derive(Debug, Clone, PartialEq)]
pub struct TableMap {
    /// How many columns there are.
    pub width: usize,
    /// How many rows there are.
    pub height: usize,
    /// For each place, row by row, the position of its cell from the start of the table. 0 where
    /// there is none: only in a table that has to be fixed.
    pub cells: Vec<usize>,
    problems: Vec<Problem>,
}

fn is_row(node: &Node) -> bool {
    node.kind() == &NodeType::TableRow
}

pub(crate) fn is_cell(node: &Node) -> bool {
    matches!(node.kind(), NodeType::TableCell | NodeType::TableHeader)
}

fn number(attrs: &Attrs, name: &str) -> usize {
    match attrs.get(name) {
        // The cast of a negative or invalid number gives 0.
        Some(Value::Number(n)) => (*n as usize).clamp(1, MAX_SPAN),
        _ => 1,
    }
}

/// How many columns the cell takes.
pub(crate) fn colspan(cell: &Node) -> usize {
    number(cell.attrs(), "colspan")
}

/// How many rows the cell takes.
pub(crate) fn rowspan(cell: &Node) -> usize {
    number(cell.attrs(), "rowspan")
}

/// The widths of the columns of a cell, if it has them. 0 is a column without one.
fn colwidth(attrs: &Attrs) -> Option<Vec<f64>> {
    match attrs.get("colwidth") {
        Some(Value::Array(widths)) => Some(
            widths
                .iter()
                .map(|w| match w {
                    Value::Number(n) => *n,
                    _ => 0.0,
                })
                .collect(),
        ),
        _ => None,
    }
}

fn widths_value(widths: Vec<f64>) -> Value {
    Value::Array(widths.into_iter().map(Value::Number).collect())
}

pub(crate) fn with_number(attrs: &Attrs, name: &str, value: usize) -> Attrs {
    let mut attrs = attrs.clone();
    attrs.insert(name, Value::Number(value as f64));
    attrs
}

/// The attributes of a cell that loses `n` columns from `at`.
pub(crate) fn remove_columns(attrs: &Attrs, at: usize, n: usize) -> Attrs {
    let span = number(attrs, "colspan").saturating_sub(n).max(1);
    let mut result = with_number(attrs, "colspan", span);
    if let Some(mut widths) = colwidth(attrs) {
        let at = at.min(widths.len());
        widths.drain(at..at.saturating_add(n).min(widths.len()));
        let any = widths.iter().any(|w| *w > 0.0);
        let value = if any {
            widths_value(widths)
        } else {
            Value::Null
        };
        result.insert("colwidth", value);
    }
    result
}

/// The attributes of a cell that gets `n` columns more at `at`.
pub(crate) fn add_columns(attrs: &Attrs, at: usize, n: usize) -> Attrs {
    let mut result = with_number(attrs, "colspan", number(attrs, "colspan") + n);
    if let Some(mut widths) = colwidth(attrs) {
        let at = at.min(widths.len());
        widths.splice(at..at, std::iter::repeat_n(0.0, n));
        result.insert("colwidth", widths_value(widths));
    }
    result
}

/// The attributes of the first cell that takes the place of a wide one: each keeps the width of
/// its column.
pub(crate) fn single_column(attrs: &Attrs, column: usize) -> Attrs {
    let mut result = with_number(&with_number(attrs, "rowspan", 1), "colspan", 1);
    if let Some(widths) = colwidth(attrs) {
        let width = widths.get(column).filter(|w| **w != 0.0);
        let value = width.map_or(Value::Null, |w| widths_value(vec![*w]));
        result.insert("colwidth", value);
    }
    result
}

/// An empty cell, of the given type.
pub(crate) fn empty_cell(def: &'static NodeDef, attrs: Option<&Attrs>) -> Result<Node, Error> {
    Node::create_and_fill(def, attrs, Fragment::empty()).ok_or(Error::InvalidContent(def.name))
}

fn row_start(table: &Node, row: usize) -> usize {
    table.content().iter().take(row).map(Node::size).sum()
}

fn width_of(table: &Node) -> usize {
    let height = table.child_count();
    // For each row, the columns taken by the cells of the rows above.
    let mut above = vec![0; height];
    let mut width = 0;
    for (row, node) in table.content().iter().enumerate() {
        let mut own = 0;
        for cell in node.content().iter() {
            let span = colspan(cell);
            own += span;
            for taken in above.iter_mut().take(row + rowspan(cell)).skip(row + 1) {
                *taken += span;
            }
        }
        width = width.max(own + above[row]);
    }
    width
}

impl TableMap {
    /// Looks at a table.
    pub fn new(table: &Node) -> Self {
        let (width, height) = (width_of(table), table.child_count());
        if width.saturating_mul(height) > MAX_PLACES {
            return TableMap {
                width: 0,
                height: 0,
                cells: Vec::new(),
                problems: Vec::new(),
            };
        }
        let mut cells = vec![0; width * height];
        let mut problems = Vec::new();
        // For each column, a width and how many rows have it.
        let mut widths: Vec<Option<(f64, usize)>> = vec![None; width];
        let (mut place, mut pos) = (0, 0);
        for (row, node) in table.content().iter().enumerate() {
            pos += 1;
            for cell in node.content().iter() {
                while cells.get(place).is_some_and(|c| *c != 0) {
                    place += 1;
                }
                let (columns, rows) = (colspan(cell), rowspan(cell));
                let own_widths = colwidth(cell.attrs());
                for down in 0..rows {
                    if row + down >= height {
                        let n = rows - down;
                        problems.push(Problem::OverlongRowspan { pos, n });
                        break;
                    }
                    for right in 0..columns {
                        let at = place + down * width + right;
                        match cells.get_mut(at) {
                            Some(taken) if *taken == 0 => *taken = pos,
                            _ => {
                                let n = columns - right;
                                problems.push(Problem::Collision { row, pos, n });
                            }
                        }
                        let own = own_widths.as_ref().and_then(|w| w.get(right));
                        if let Some(own) = own.copied().filter(|w| *w != 0.0) {
                            match &mut widths[at % width] {
                                Some((w, count)) if *w == own => *count += 1,
                                Some((_, count)) if *count > 1 => {}
                                other => *other = Some((own, 1)),
                            }
                        }
                    }
                }
                place += columns;
                pos += cell.size();
            }
            let end = (row + 1) * width;
            let rest = cells.get(place..end).unwrap_or_default();
            let n = rest.iter().filter(|c| **c == 0).count();
            place = place.max(end);
            if n > 0 {
                problems.push(Problem::Missing { row, n });
            }
            pos += 1;
        }
        if cells.is_empty() {
            problems.push(Problem::ZeroSized);
        }
        let mut map = TableMap {
            width,
            height,
            cells,
            problems,
        };
        if widths.iter().flatten().any(|(_, count)| *count < height) {
            map.check_widths(&widths, table);
        }
        map
    }

    fn check_widths(&mut self, widths: &[Option<(f64, usize)>], table: &Node) {
        let mut seen = HashSet::new();
        let mut found = Vec::new();
        for (i, &pos) in self.cells.iter().enumerate() {
            if pos == 0 || !seen.insert(pos) {
                continue;
            }
            let Some(cell) = table.node_at(pos) else {
                continue;
            };
            let old = colwidth(cell.attrs());
            let mut new = old.clone().unwrap_or_else(|| vec![0.0; colspan(cell)]);
            let mut changed = false;
            for j in 0..colspan(cell) {
                let Some((width, _)) = widths[(i + j) % self.width] else {
                    continue;
                };
                if old.as_ref().and_then(|w| w.get(j)) != Some(&width) {
                    if new.len() <= j {
                        new.resize(j + 1, 0.0);
                    }
                    new[j] = width;
                    changed = true;
                }
            }
            if changed {
                found.push(Problem::ColwidthMismatch { pos, colwidth: new });
            }
        }
        // These come first, from the last cell.
        found.reverse();
        found.append(&mut self.problems);
        self.problems = found;
    }

    /// The cell at a row and a column.
    pub fn at(&self, row: usize, col: usize) -> Option<usize> {
        if col >= self.width {
            return None;
        }
        let cell = self.cells.get(row * self.width + col);
        cell.copied().filter(|pos| *pos != 0)
    }

    /// The rectangle that a cell covers.
    pub fn find(&self, pos: usize) -> Option<Rect> {
        let first = self.cells.iter().position(|c| *c == pos)?;
        let (left, top) = (first % self.width, first / self.width);
        let same = |row, col| self.at(row, col) == Some(pos);
        let right = (left + 1..self.width).find(|&col| !same(top, col));
        let bottom = (top + 1..self.height).find(|&row| !same(row, left));
        Some(Rect {
            left,
            top,
            right: right.unwrap_or(self.width),
            bottom: bottom.unwrap_or(self.height),
        })
    }

    /// The smallest rectangle that contains two cells.
    pub fn rect_between(&self, a: usize, b: usize) -> Option<Rect> {
        let (a, b) = (self.find(a)?, self.find(b)?);
        Some(Rect {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        })
    }

    /// The cells whose top left corner is in the rectangle, row by row.
    pub fn cells_in(&self, rect: Rect) -> Vec<usize> {
        let mut seen = HashSet::new();
        let mut cells = Vec::new();
        for row in rect.top..rect.bottom {
            for col in rect.left..rect.right {
                let Some(pos) = self.at(row, col) else {
                    continue;
                };
                let from_left = col == rect.left && col > 0 && self.at(row, col - 1) == Some(pos);
                let from_above = row == rect.top && row > 0 && self.at(row - 1, col) == Some(pos);
                if seen.insert(pos) && !from_left && !from_above {
                    cells.push(pos);
                }
            }
        }
        cells
    }

    /// Where a cell at a row and a column would go: the first cell of that row from the column
    /// on, or the end of the row.
    pub(crate) fn position_at(&self, row: usize, col: usize, table: &Node) -> usize {
        let start = row_start(table, row);
        let end = start + table.child(row).map_or(0, Node::size);
        (col..self.width)
            .find_map(|col| self.at(row, col).filter(|pos| *pos >= start))
            .unwrap_or(end.saturating_sub(1))
    }

    /// The cell next to another. `None` at the edge of the table.
    pub fn next(&self, pos: usize, axis: Axis, forward: bool) -> Option<usize> {
        let rect = self.find(pos)?;
        match (axis, forward) {
            (Axis::Horizontal, false) => self.at(rect.top, rect.left.checked_sub(1)?),
            (Axis::Horizontal, true) => self.at(rect.top, rect.right),
            (Axis::Vertical, false) => self.at(rect.top.checked_sub(1)?, rect.left),
            (Axis::Vertical, true) => self.at(rect.bottom, rect.left),
        }
    }
}

/// A table in a document.
#[derive(Debug, Clone)]
pub(crate) struct Table {
    pub(crate) node: Node,
    /// Where its content starts: the positions of the map count from here.
    pub(crate) start: usize,
    pub(crate) map: TableMap,
}

impl Table {
    pub(crate) fn new(node: Node, start: usize) -> Self {
        let map = TableMap::new(&node);
        Table { node, start, map }
    }

    /// The table of a cell, given the position before the cell.
    pub(crate) fn of_cell(doc: &Node, cell: usize) -> Option<Self> {
        let pos = doc.resolve(cell).ok()?;
        let depth = pos.depth().checked_sub(1)?;
        let points = is_row(pos.parent()) && pos.node_after().is_some();
        points.then(|| Table::new(pos.node(depth).clone(), pos.start(depth)))
    }

    /// The same table in a document where it changed inside.
    pub(crate) fn again(&self, doc: &Node) -> Result<Self, Error> {
        let before = self.start - 1;
        let node = doc.node_at(before).ok_or(Error::NoNode(before))?;
        Ok(Table::new(node.clone(), self.start))
    }

    /// The rectangle between two cells, given their positions in the document.
    pub(crate) fn rect(&self, a: usize, b: usize) -> Option<Rect> {
        let inside = |pos: usize| pos.checked_sub(self.start);
        self.map.rect_between(inside(a)?, inside(b)?)
    }

    /// Where a row starts, from the start of the table.
    pub(crate) fn row_start(&self, row: usize) -> usize {
        row_start(&self.node, row)
    }

    pub(crate) fn cell(&self, pos: usize) -> Result<&Node, Error> {
        self.node.node_at(pos).ok_or(Error::NoNode(pos))
    }

    /// Two opposite corners of the whole rows (or columns) of the two cells.
    pub(crate) fn whole(&self, anchor: usize, head: usize, rows: bool) -> Option<(usize, usize)> {
        let (map, start) = (&self.map, self.start);
        let a = map.find(anchor.checked_sub(start)?)?;
        let h = map.find(head.checked_sub(start)?)?;
        let first = |r: Rect| {
            if rows {
                map.at(r.top, 0)
            } else {
                map.at(0, r.left)
            }
        };
        let last = |r: Rect| {
            if rows {
                map.at(r.top, map.width - 1)
            } else {
                map.at(map.height - 1, r.right - 1)
            }
        };
        let forward = if rows {
            a.left <= h.left
        } else {
            a.top <= h.top
        };
        let (a, h) = if forward {
            (first(a)?, last(h)?)
        } else {
            (last(a)?, first(h)?)
        };
        Some((a + start, h + start))
    }
}

/// The position before the cell around a position.
pub(crate) fn cell_around(pos: &ResolvedPos) -> Option<usize> {
    (1..pos.depth())
        .rev()
        .find(|&d| is_row(pos.node(d)))
        .map(|d| pos.before(d + 1))
}

pub(crate) fn cell_def() -> Result<&'static NodeDef, Error> {
    node_def(&NodeType::TableCell)
}

pub(crate) fn header_def() -> Result<&'static NodeDef, Error> {
    node_def(&NodeType::TableHeader)
}
