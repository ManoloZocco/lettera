//! Tables. The properties of a cell are taken when its `\cellx` is read, the rows are gathered for each
//! nesting depth (a nested table is at `\itap` 2 or more), and the grid is built from the right edges
//! of the cells.

use std::collections::HashMap;

use lettera_model::Node;

use crate::import::flow::{Flow, Paragraph};
use crate::import::table::{table_node, Cell, Row};

/// What the cell says about how it joins the others.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct CellProp {
    /// The first cell of cells merged in a row (`\clmgf`).
    pub(super) merge_first: bool,
    /// Another cell of those (`\clmrg`): it joins the first.
    pub(super) merge_cont: bool,
    /// The first cell of cells merged in a column (`\clvmgf`).
    pub(super) vmerge_first: bool,
    /// Another one of those (`\clvmrg`): the cell above covers it.
    pub(super) vmerge_cont: bool,
    /// Its right edge in twips: cells merged in a column are matched by their edges, not by their order.
    pub(super) right: i64,
}

struct GridCell {
    blocks: Vec<Node>,
    prop: CellProp,
}

#[derive(Default)]
struct GridRow {
    cells: Vec<GridCell>,
    header: bool,
}

#[derive(Default)]
struct TableBuild {
    rows: Vec<GridRow>,
    /// The properties declared since `\trowd`, one for each `\cellx` seen.
    row_props: Vec<CellProp>,
    prop_cursor: usize,
    pending_prop: CellProp,
    row: GridRow,
    row_header: bool,
}

/// The tables being read, one for each depth (from 1), with the cell that is open at each.
#[derive(Default)]
pub(super) struct TableState {
    tables: Vec<TableBuild>,
    cells: Vec<Flow>,
    /// The empty cells added to the tables so far.
    filled: usize,
}

/// The entry of a depth, making room for it.
fn at<T: Default>(levels: &mut Vec<T>, depth: usize) -> &mut T {
    if levels.len() < depth {
        levels.resize_with(depth, T::default);
    }
    &mut levels[depth - 1]
}

impl TableState {
    /// The deepest depth that has a table.
    pub(super) fn depth(&self) -> usize {
        self.tables.len()
    }

    fn table_at(&mut self, depth: usize) -> &mut TableBuild {
        at(&mut self.tables, depth)
    }

    /// `\trowd`: a new row starts, and the properties of the last are forgotten.
    pub(super) fn begin_row(&mut self, depth: usize) {
        let t = self.table_at(depth);
        t.row_props.clear();
        t.prop_cursor = 0;
        t.pending_prop = CellProp::default();
        t.row_header = false;
    }

    /// `\trhdr`: the row is a header.
    pub(super) fn mark_header_row(&mut self, depth: usize) {
        self.table_at(depth).row_header = true;
    }

    /// The properties of the cell whose `\cellx` has not been read yet.
    pub(super) fn pending_prop(&mut self, depth: usize) -> &mut CellProp {
        &mut self.table_at(depth).pending_prop
    }

    /// `\cellxN`: the cell ends at `right`.
    pub(super) fn declare_cell(&mut self, depth: usize, right: i64) {
        let t = self.table_at(depth);
        let mut prop = std::mem::take(&mut t.pending_prop);
        prop.right = right;
        t.row_props.push(prop);
    }

    /// A paragraph ends in the cell.
    pub(super) fn paragraph(&mut self, depth: usize, paragraph: Paragraph) {
        // A table nested in the cell that has ended is before this paragraph.
        self.flush_into_cell(depth + 1);
        at(&mut self.cells, depth).paragraph(paragraph);
    }

    /// True if there is content in the open cell.
    pub(super) fn has_pending_cell(&mut self, depth: usize) -> bool {
        !at(&mut self.cells, depth).is_empty()
    }

    /// True if a row at `depth` has begun: there is content in its open cell, or cells that wait for the `\row`.
    pub(super) fn has_partial_row(&mut self, depth: usize) -> bool {
        self.has_pending_cell(depth) || !self.table_at(depth).row.cells.is_empty()
    }

    /// `\cell` and `\nestcell`: the cell is closed.
    pub(super) fn end_cell(&mut self, depth: usize, last: Paragraph) {
        self.paragraph(depth, last);
        let blocks = std::mem::take(at(&mut self.cells, depth)).into_blocks();
        let t = self.table_at(depth);
        let prop = t.row_props.get(t.prop_cursor).copied().unwrap_or_default();
        t.prop_cursor += 1;
        t.row.cells.push(GridCell { blocks, prop });
    }

    /// `\row` and `\nestrow`: the row is closed (the caller closed the last cell).
    pub(super) fn end_row(&mut self, depth: usize) {
        let t = self.table_at(depth);
        let mut row = std::mem::take(&mut t.row);
        row.header = t.row_header;
        t.prop_cursor = 0;
        if !row.cells.is_empty() {
            t.rows.push(row);
        }
    }

    /// The table at `depth` as a node, if it has rows.
    pub(super) fn take_table(&mut self, depth: usize) -> Option<Node> {
        let table = self.tables.get_mut(depth - 1).filter(|t| !t.rows.is_empty())?;
        build_table(std::mem::take(table).rows, &mut self.filled)
    }

    /// The table that ended at `depth` goes into the open cell one level up.
    fn flush_into_cell(&mut self, depth: usize) {
        if let Some(table) = self.take_table(depth) {
            at(&mut self.cells, depth - 1).block(table);
        }
    }

    /// Nested tables that were not closed go into the cells that hold them.
    pub(super) fn collapse_nested(&mut self) {
        for depth in (2..=self.tables.len()).rev() {
            self.flush_into_cell(depth);
        }
    }
}

/// One cell of the grid: where it starts and ends in columns, and how many rows it takes.
struct Origin {
    blocks: Vec<Node>,
    /// The first column, and the one after the last.
    col_l: usize,
    col_r: usize,
    row_span: usize,
    vmerge_first: bool,
    covered: bool,
}

/// The table node. The columns are the right edges of all the cells of all the rows, those that are close
/// together being one; the cells joined in a row become one that spans columns, and the cells joined in a
/// column one that spans rows.
fn build_table(rows: Vec<GridRow>, filled: &mut usize) -> Option<Node> {
    // Edges that are this close, in twips, are one: producers round differently.
    const EDGE_TOLERANCE: i64 = 10;
    let headers: Vec<bool> = rows.iter().map(|r| r.header).collect();

    // The right edges of a row grow from cell to cell: a cell with an edge that does not is moved just past
    // the one before.
    let rows: Vec<Vec<GridCell>> = rows
        .into_iter()
        .map(|row| {
            let mut last = i64::MIN;
            row.cells
                .into_iter()
                .map(|mut cell| {
                    if cell.prop.right <= last {
                        cell.prop.right = last.saturating_add(1);
                    }
                    last = cell.prop.right;
                    cell
                })
                .collect()
        })
        .collect();
    let mut edges: Vec<i64> = rows.iter().flatten().map(|c| c.prop.right).collect();
    edges.sort_unstable();
    let mut clusters: Vec<i64> = Vec::new();
    for e in edges {
        if clusters.last().is_none_or(|&c| e.saturating_sub(c) > EDGE_TOLERANCE) {
            clusters.push(e);
        }
    }
    let column_of = |x: i64| clusters.partition_point(|&c| c < x.saturating_sub(EDGE_TOLERANCE));

    let mut grid: Vec<Vec<Origin>> = Vec::with_capacity(rows.len());
    for row in rows {
        let mut out: Vec<Origin> = Vec::new();
        let mut col = 0usize;
        let mut cells = row.into_iter().peekable();
        while let Some(cell) = cells.next() {
            let mut blocks = cell.blocks;
            let mut right = cell.prop.right;
            if cell.prop.merge_first {
                while cells.peek().is_some_and(|c| c.prop.merge_cont) {
                    if let Some(next) = cells.next() {
                        blocks.extend(next.blocks);
                        right = next.prop.right;
                    }
                }
            }
            let col_r = (column_of(right) + 1).max(col + 1);
            out.push(Origin {
                blocks,
                col_l: col,
                col_r,
                row_span: 1,
                vmerge_first: cell.prop.vmerge_first,
                covered: cell.prop.vmerge_cont,
            });
            col = col_r;
        }
        grid.push(out);
    }

    // The chains of cells joined in a column, by the columns that the first cell takes.
    let mut active: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
    for r in 0..grid.len() {
        let mut next_active: HashMap<(usize, usize), (usize, usize)> = HashMap::new();
        for i in 0..grid[r].len() {
            let range = (grid[r][i].col_l, grid[r][i].col_r);
            if grid[r][i].covered {
                if let Some(&(origin_row, origin_index)) = active.get(&range) {
                    grid[origin_row][origin_index].row_span += 1;
                    next_active.insert(range, (origin_row, origin_index));
                    continue;
                }
                // A continuation with no chain above it is a cell like the others.
                grid[r][i].covered = false;
            }
            if grid[r][i].vmerge_first {
                next_active.insert(range, (r, i));
            }
        }
        active = next_active;
    }

    let rows = grid.into_iter().zip(headers).map(|(row, header)| Row {
        width: row.last().map_or(0, |o| o.col_r),
        header,
        cells: row
            .into_iter()
            .filter(|o| !o.covered)
            .map(|o| Cell { blocks: o.blocks, columns: o.col_r - o.col_l, rows: o.row_span })
            .collect(),
    });
    table_node(rows.collect(), filled)
}
