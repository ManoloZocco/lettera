//! Tables: the grid that the cells and their spans (`w:gridSpan`, `w:vMerge`) make.

use std::collections::HashMap;

use super::names::{attr, branch, child, child_val, is_on, ns, Ns};
use super::{Sink, Walker};
use crate::import::package::Element;
use crate::import::table::{table_node, Cell, Row};

/// The columns that a span can reach.
const MAX_COLUMNS: usize = 1000;

/// A cell that the rows below can go on with: its place, and the last row that it takes.
struct Merge {
    row: usize,
    cell: usize,
    last: usize,
}

/// The rows of a table or the cells of a row, out of the containers that wrap them.
fn unwrapped<'x>(parent: Element<'x>, local: &str) -> Vec<Element<'x>> {
    let mut found = Vec::new();
    let mut stack: Vec<Element> = parent.elements().rev().collect();
    while let Some(element) = stack.pop() {
        match (ns(element), element.local()) {
            (Ns::Word, name) if name == local => found.push(element),
            (Ns::Word, "sdt") => {
                stack.extend(child(element, "sdtContent").into_iter().flat_map(|c| c.elements().rev()));
            }
            (Ns::Word, "customXml" | "ins" | "moveTo" | "smartTag") => stack.extend(element.elements().rev()),
            (Ns::Compat, "AlternateContent") => {
                stack.extend(branch(element).into_iter().flat_map(|c| c.elements().rev()));
            }
            _ => {}
        }
    }
    found
}

fn count(properties: Option<Element>, local: &str) -> Option<usize> {
    properties.and_then(|p| child_val(p, local)).and_then(|v| v.parse().ok())
}

/// `w:vMerge` and `w:hMerge`: true for a cell that goes on from the one before, false for one that starts.
fn goes_on(properties: Option<Element>, local: &str) -> Option<bool> {
    properties.and_then(|p| child(p, local)).map(|m| attr(m, "val") != Some("restart"))
}

impl<'x> Walker<'x, '_> {
    #[inline(never)]
    pub(super) fn table(&mut self, element: Element<'x>, sink: &mut Sink<'x>) {
        self.flush(sink);
        let mut rows: Vec<Row> = Vec::new();
        // The cells that go on downwards, by the column where they start.
        let mut merges: HashMap<usize, Merge> = HashMap::new();
        // The row and its cells are two levels of the document.
        self.depth += 2;
        for element in unwrapped(element, "tr") {
            let properties = child(element, "trPr");
            // A row that a tracked change has deleted.
            if properties.is_some_and(|p| child(p, "del").is_some()) {
                continue;
            }
            let row = self.row(element, properties, &mut rows, &mut merges);
            rows.push(row);
        }
        self.depth -= 2;
        if let Some(table) = table_node(rows, &mut self.filled) {
            sink.flow.block(table);
        }
    }

    fn row(
        &mut self,
        element: Element<'x>,
        properties: Option<Element<'x>>,
        rows: &mut [Row],
        merges: &mut HashMap<usize, Merge>,
    ) -> Row {
        let index = rows.len();
        let mut cells: Vec<Cell> = Vec::new();
        // Columns that the row leaves empty at its start: one cell, however many they are.
        let before = count(properties, "gridBefore").unwrap_or(0).min(MAX_COLUMNS);
        if before > 0 {
            cells.push(Cell { blocks: Vec::new(), columns: before, rows: 1 });
        }
        let mut column = before;
        for element in unwrapped(element, "tc") {
            let properties = child(element, "tcPr");
            if properties.is_some_and(|p| child(p, "cellDel").is_some()) {
                continue;
            }
            let span = count(properties, "gridSpan").unwrap_or(1).max(1);
            let span = span.min(MAX_COLUMNS.saturating_sub(column)).max(1);
            if goes_on(properties, "hMerge") == Some(true) {
                if let Some(origin) = cells.last_mut() {
                    origin.columns += span;
                    column += span;
                    origin.blocks.extend(self.cell(element));
                    continue;
                }
            }
            let merge = goes_on(properties, "vMerge");
            if merge == Some(true) {
                let origin = merges.get_mut(&column).filter(|m| m.last + 1 == index);
                if let Some(origin) = origin {
                    // What the cell holds is not shown.
                    if let Some(cell) = rows.get_mut(origin.row).and_then(|r| r.cells.get_mut(origin.cell)) {
                        cell.rows += 1;
                        origin.last = index;
                        column += span;
                        continue;
                    }
                }
            }
            if merge.is_some() {
                merges.insert(column, Merge { row: index, cell: cells.len(), last: index });
            } else {
                merges.remove(&column);
            }
            let blocks = self.cell(element);
            cells.push(Cell { blocks, columns: span, rows: 1 });
            column += span;
        }
        let header = properties.and_then(|p| child(p, "tblHeader")).is_some_and(is_on);
        Row { cells, width: column, header }
    }

    fn cell(&mut self, element: Element<'x>) -> Vec<lettera_model::Node> {
        let mut content = Sink::default();
        self.blocks(element, &mut content);
        self.flush(&mut content);
        content.flow.into_blocks()
    }
}
