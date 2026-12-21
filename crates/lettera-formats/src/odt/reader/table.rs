//! Tables: the grid that the cells, their spans and their repetitions make.

use lettera_model::{Node, Value};

use super::styles::TABLE;
use super::Walker;
use crate::import::flow::Flow;
use crate::import::package::Element;
use crate::import::table::{table_node, Cell, Row};

/// The columns that a span or a repetition can reach.
const MAX_COLUMNS: usize = 1000;

/// A cell element of a row.
struct Entry {
    covered: bool,
    repeat: usize,
    columns: usize,
    rows: usize,
    blocks: Vec<Node>,
}

/// An attribute that counts something: at least 1.
fn count(element: Element, name: &str) -> usize {
    element.attr(TABLE, name).and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).max(1)
}

/// The rows, with whether they are headers, and the number of columns that the table declares.
fn rows_of<'x>(table: Element<'x>) -> (Vec<(Element<'x>, bool)>, usize) {
    let mut rows = Vec::new();
    let mut columns = 0usize;
    // Rows and columns can be in groups, one inside the other.
    let mut stack: Vec<(Element, bool)> = table.elements().rev().map(|e| (e, false)).collect();
    while let Some((element, header)) = stack.pop() {
        if element.ns() != TABLE {
            continue;
        }
        match element.local() {
            "table-row" => rows.push((element, header)),
            "table-column" => columns = columns.saturating_add(count(element, "number-columns-repeated")),
            "table-header-rows" => stack.extend(element.elements().rev().map(|e| (e, true))),
            "table-rows" | "table-row-group" | "table-columns" | "table-column-group" | "table-header-columns" => {
                stack.extend(element.elements().rev().map(|e| (e, header)));
            }
            _ => {}
        }
    }
    (rows, columns.min(MAX_COLUMNS))
}

/// How much a copy of these blocks adds to the document.
fn weight(blocks: &[Node]) -> usize {
    let mut total = 1;
    let mut stack: Vec<&Node> = blocks.iter().collect();
    while let Some(node) = stack.pop() {
        let attrs = node.attrs.iter().chain(node.marks.iter().flat_map(|m| m.attrs.iter()));
        let bytes = attrs.map(|(_, v)| if let Value::String(s) = v { s.len() } else { 0 });
        total += 1 + (node.text.as_ref().map_or(0, String::len) + bytes.sum::<usize>()) / 64;
        stack.extend(&node.content);
    }
    total
}

impl<'x> Walker<'x, '_> {
    #[inline(never)]
    pub(super) fn table(&mut self, element: Element<'x>, flow: &mut Flow) {
        let (elements, declared) = rows_of(element);
        let mut rows: Vec<Row> = Vec::new();
        // The row before which each column is free again.
        let mut covered_until: Vec<usize> = Vec::new();
        // The row and its cells are two levels of the document.
        self.depth += 2;
        for (element, header) in elements {
            let entries = self.entries(element);
            let mut repeat = count(element, "number-rows-repeated");
            if repeat > 1 {
                let cost = |e: &Entry| weight(&e.blocks).saturating_mul(e.repeat.min(MAX_COLUMNS));
                let each: usize = entries.iter().map(cost).sum();
                repeat = 1 + self.copies(repeat - 1, each.max(1));
            }
            for _ in 0..repeat {
                let row = self.row(&entries, header, declared, rows.len(), &mut covered_until);
                rows.push(row);
            }
        }
        self.depth -= 2;
        // A span cannot go past the last row.
        let total = rows.len();
        for (index, row) in rows.iter_mut().enumerate() {
            for cell in &mut row.cells {
                cell.rows = cell.rows.min(total - index);
            }
        }
        if let Some(table) = table_node(rows, &mut self.filled) {
            flow.block(table);
        }
    }

    /// The cells of a row, each read once however many times it is repeated.
    fn entries(&mut self, row: Element<'x>) -> Vec<Entry> {
        let mut entries = Vec::new();
        for cell in row.elements() {
            let covered = cell.is(TABLE, "covered-table-cell");
            if !covered && !cell.is(TABLE, "table-cell") {
                continue;
            }
            let mut content = Flow::default();
            // A covered cell has no place of its own: what it may still hold is not shown.
            if !covered {
                self.blocks(cell, &mut content);
            }
            entries.push(Entry {
                covered,
                repeat: count(cell, "number-columns-repeated"),
                columns: count(cell, "number-columns-spanned"),
                rows: count(cell, "number-rows-spanned"),
                blocks: content.into_blocks(),
            });
        }
        entries
    }

    /// How many of `wanted` copies, each of this weight, there is still room for.
    pub(super) fn copies(&mut self, wanted: usize, weight: usize) -> usize {
        let granted = wanted.min(self.copies_left / weight);
        self.copies_left -= granted * weight;
        self.import.losses.damaged |= granted < wanted;
        granted
    }

    fn row(
        &mut self,
        entries: &[Entry],
        header: bool,
        declared: usize,
        index: usize,
        covered_until: &mut Vec<usize>,
    ) -> Row {
        let mut cells = Vec::new();
        let mut column = 0usize;
        // The column after the last that a cell of this row spans.
        let mut span_end = 0usize;
        for (position, entry) in entries.iter().enumerate() {
            let mut repeat = entry.repeat;
            if repeat > 1 {
                repeat = 1 + self.copies((repeat - 1).min(MAX_COLUMNS), weight(&entry.blocks));
            }
            let columns_asked = entry.columns.min(MAX_COLUMNS);
            let mut followers = 0usize;
            if columns_asked > 1 && declared > 0 {
                let covered = entries[position + 1..].iter().take_while(|e| e.covered);
                followers = covered.fold(0usize, |n, e| n.saturating_add(e.repeat));
            }
            for _ in 0..repeat {
                let taken = |column: usize, until: &[usize]| until.get(column).is_some_and(|&u| u > index);
                if entry.covered {
                    // A covered cell that nothing covers is an empty cell.
                    if column >= span_end && !taken(column, covered_until) {
                        cells.push(Cell { blocks: Vec::new(), columns: 1, rows: 1 });
                    }
                    column += 1;
                    continue;
                }
                // Some files leave out the covered cells.
                while column < span_end || taken(column, covered_until) {
                    column += 1;
                }
                let mut columns = columns_asked;
                if columns > 1 && declared > 0 {
                    columns = columns.min(declared.saturating_sub(column).max(followers.saturating_add(1)));
                }
                if entry.rows > 1 {
                    let end = (column + columns).min(MAX_COLUMNS);
                    if covered_until.len() < end {
                        covered_until.resize(end, 0);
                    }
                    for until in covered_until.iter_mut().take(end).skip(column) {
                        *until = index.saturating_add(entry.rows);
                    }
                }
                span_end = column + columns;
                cells.push(Cell { blocks: entry.blocks.clone(), columns, rows: entry.rows });
                column += 1;
            }
        }
        Row { cells, width: column.max(span_end), header }
    }
}
