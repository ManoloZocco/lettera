//! Tables, with what the library adds to them: the cells below a cell merged down rows.

use lettera_model::{Node, NodeType};

use crate::export::{cells_of, column_pixels, is_header_row, shared_widths, span_of, MAX_TABLE_CELLS};
use crate::js::{self, math_max, math_round};

use super::body::{Env, Last, Writer};
use super::xml::{close, decimal, shading, unsigned, ParaProps};
use super::Error;

/// What a `w:tc` says of its cell.
#[derive(Debug, Clone, Copy)]
struct Cell {
    span: f64,
    /// Rows that the cell still takes, itself included.
    rowspan: f64,
    /// Width in twips.
    width: f64,
    header: bool,
}

/// A cell to add to the next row, below one merged down rows.
struct Below {
    cell: Cell,
    /// The grid column where it goes.
    column: f64,
    /// Alignment of the last paragraph of the cell above, which the empty paragraph takes.
    align: Option<&'static str>,
}

/// Where each column starts, and the last one ends. The widths are whole numbers and their sum is finite (it has
/// been written by then), so a difference of two edges is exactly the sum of the widths between them.
fn column_edges(widths: &[f64]) -> Vec<f64> {
    let mut edges = Vec::with_capacity(widths.len() + 1);
    let mut edge = 0.0;
    edges.push(edge);
    edges.extend(widths.iter().map(|width| {
        edge += width;
        edge
    }));
    edges
}

/// `widths.slice(from, to).reduce((a, b) => a + b, 0)`, without going over the columns at every cell.
fn slice_sum(edges: &[f64], from: f64, to: f64) -> f64 {
    let edge = |x: f64| edges.get(x as usize).or(edges.last()).copied().unwrap_or(0.0);
    edge(to) - edge(from)
}

/// The widths of the columns, from the first row only: TipTap pixel widths scaled to the text column, the rest
/// shared evenly where none is set.
fn column_widths(first_row: &Node, table_width: f64) -> Result<Vec<f64>, Error> {
    let pixels = column_pixels(first_row).ok_or(Error::TableTooLarge)?;
    let columns = math_max(1.0, pixels.len() as f64);
    let (raw, total) = shared_widths(&pixels);
    let total = if total == 0.0 || total.is_nan() { columns } else { total };
    Ok(raw.iter().map(|w| math_round((w / total) * table_width)).collect())
}

impl<'a> Writer<'a> {
    #[inline(never)]
    pub(super) fn table(&mut self, node: &'a Node, env: &Env) -> Result<(), Error> {
        let rows: Vec<&'a Node> = node.content.iter().filter(|r| r.kind == NodeType::TableRow).collect();
        let Some(first_row) = rows.first() else { return Ok(()) };
        let widths = column_widths(first_row, math_max(1440.0, env.width))?;
        let start = self.out.len();
        let outer = self.first_is_table.take();
        self.table_start(&widths, env)?;
        self.table_rows(&rows, &widths)?;
        self.out.push_str("</w:tbl>");
        // A page break that no paragraph of the cells has taken goes in a paragraph before the table.
        let mut starts_with_table = true;
        if self.pending_break {
            let table = self.out.split_off(start);
            let empty = self.open_para(ParaProps::default())?;
            self.close_para(empty);
            self.out.push_str(&table);
            starts_with_table = false;
        }
        self.first_is_table = outer.or(Some(starts_with_table));
        self.last = Some(Last::Table);
        Ok(())
    }

    #[inline(never)]
    fn table_start(&mut self, widths: &[f64], env: &Env) -> Result<(), Error> {
        let total = decimal(js::sum(widths), "colwidth")?;
        self.out.extend(["<w:tbl><w:tblPr><w:tblW w:type=\"dxa\" w:w=\"", &total, "\"/>"]);
        if env.indent != 0.0 {
            let indent = decimal(env.indent, "indent")?;
            self.out.extend(["<w:tblInd w:type=\"dxa\" w:w=\"", &indent, "\"/>"]);
        }
        self.out.push_str("<w:tblBorders>");
        for side in ["top", "left", "bottom", "right", "insideH", "insideV"] {
            self.out.extend(["<w:", side, " w:val=\"single\" w:color=\"auto\" w:sz=\"4\"/>"]);
        }
        self.out.push_str("</w:tblBorders></w:tblPr>");
        self.out.push_str("<w:tblGrid>");
        let empty = self.out.len();
        for width in widths {
            let width = unsigned(*width, "colwidth")?;
            self.out.extend(["<w:gridCol w:w=\"", &width, "\"/>"]);
        }
        close(&mut self.out, empty, "w:tblGrid");
        Ok(())
    }

    /// The rows. The cells below a merged cell go where its column is, counted over the spans of the row.
    fn table_rows(&mut self, rows: &[&'a Node], widths: &[f64]) -> Result<(), Error> {
        let edges = column_edges(widths);
        let mut pending: Vec<Below> = Vec::new();
        let mut cells = 0.0;
        for (r, row) in rows.iter().enumerate() {
            let last_row = r + 1 == rows.len();
            let start = self.out.len();
            self.out.push_str("<w:tr><w:trPr><w:cantSplit/>");
            if is_header_row(row) {
                self.out.push_str("<w:tblHeader/>");
            }
            self.out.push_str("</w:trPr>");
            let empty = self.out.len();

            let mut below = std::mem::take(&mut pending).into_iter().peekable();
            let mut own = cells_of(row).peekable();
            // The column of the next cell in the row as written, and among the cells of the row alone, which is
            // what gives them their width.
            let (mut column, mut own_column) = (0.0, 0.0);
            loop {
                cells += 1.0;
                if cells > MAX_TABLE_CELLS {
                    return Err(Error::TableTooLarge);
                }
                let span = own.peek().map(|c| span_of(c.attrs.get("colspan")));
                let (cell, align) = match below.next_if(|b| span.is_none_or(|span| column + span > b.column)) {
                    Some(b) => {
                        self.continued_cell(&b)?;
                        (b.cell, b.align)
                    }
                    None => {
                        let (Some(node), Some(span)) = (own.next(), span) else { break };
                        let rowspan = js::to_number(node.attrs.get("rowspan"));
                        let cell = Cell {
                            span,
                            rowspan: if rowspan > 1.0 { rowspan } else { 1.0 },
                            width: slice_sum(&edges, own_column, own_column + span),
                            header: node.kind == NodeType::TableHeader,
                        };
                        own_column += span;
                        (cell, self.cell(node, cell)?)
                    }
                };
                if cell.rowspan > 1.0 && !last_row {
                    let cell = Cell { rowspan: cell.rowspan - 1.0, ..cell };
                    pending.push(Below { cell, column, align });
                }
                column += cell.span;
            }
            // A row without cells is not written.
            if self.out.len() == empty {
                self.out.truncate(start);
            } else {
                self.out.push_str("</w:tr>");
            }
        }
        Ok(())
    }

    fn cell_start(&mut self, cell: &Cell, merge: Option<&str>) -> Result<(), Error> {
        let width = decimal(cell.width, "colwidth")?;
        self.out.extend(["<w:tc><w:tcPr><w:tcW w:type=\"dxa\" w:w=\"", &width, "\"/>"]);
        if cell.span > 1.0 {
            let span = decimal(cell.span, "colspan")?;
            self.out.extend(["<w:gridSpan w:val=\"", &span, "\"/>"]);
        }
        if let Some(merge) = merge {
            self.out.extend(["<w:vMerge w:val=\"", merge, "\"/>"]);
        }
        if cell.header {
            shading(&mut self.out, "F2F2F2");
        }
        self.out.push_str("</w:tcPr>");
        Ok(())
    }

    #[inline(never)]
    fn continued_cell(&mut self, below: &Below) -> Result<(), Error> {
        self.cell_start(&below.cell, Some("continue"))?;
        match below.align {
            Some(align) => self.out.extend(["<w:p><w:pPr><w:jc w:val=\"", align, "\"/></w:pPr></w:p>"]),
            None => self.out.push_str("<w:p/>"),
        }
        self.out.push_str("</w:tc>");
        Ok(())
    }

    /// A cell of the document. Returns the alignment of its last paragraph.
    #[inline(never)]
    fn cell(&mut self, node: &'a Node, cell: Cell) -> Result<Option<&'static str>, Error> {
        self.cell_start(&cell, (cell.rowspan > 1.0).then_some("restart"))?;
        let env = Env {
            indent: 0.0,
            list_level: None,
            border: None,
            fill: None,
            bold: cell.header,
            width: math_max(720.0, cell.width - 216.0),
        };
        self.last = None;
        self.blocks(&node.content, &env)?;
        // A Word cell must end with a paragraph.
        let align = match self.last {
            Some(Last::Paragraph(align)) => align,
            _ => {
                self.out.push_str("<w:p/>");
                None
            }
        };
        self.out.push_str("</w:tc>");
        Ok(align)
    }
}
