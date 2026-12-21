//! The table node, from rows whose cells know how many columns and rows they take.

use lettera_model::{MarkType, Node, NodeType, Value};

use super::flow::{empty_paragraph, node};

pub(crate) struct Cell {
    pub(crate) blocks: Vec<Node>,
    pub(crate) columns: usize,
    pub(crate) rows: usize,
}

pub(crate) struct Row {
    /// The cells that start in this row.
    pub(crate) cells: Vec<Cell>,
    /// The columns that it takes, with those of the cells that come down from the rows above.
    pub(crate) width: usize,
    /// The file says that it is a header.
    pub(crate) header: bool,
}

/// Past this many places in the grid a short row is left short: a file with one very long row and many
/// short ones would grow with the square of its size.
const MAX_FILLED: usize = 100_000;

/// The table. A row that is shorter than the others gets empty cells at the end. The rows at the top that
/// the file marks are the header, or else the first: a Markdown table always has one, and without it the
/// first row would be under an empty header once the document is saved. A header cell that is all bold loses
/// the bold, which a header has by itself.
pub(crate) fn table_node(rows: Vec<Row>) -> Option<Node> {
    let width = rows.iter().map(|r| r.width).max().filter(|&w| w > 0)?;
    let header_rows = rows.iter().take_while(|r| r.header).count().max(1);
    let fill = rows.len().saturating_mul(width) <= MAX_FILLED;
    let rows = rows.into_iter().enumerate().map(|(index, row)| {
        let header = index < header_rows;
        let cell_node = |blocks: Vec<Node>| {
            let kind = if header { NodeType::TableHeader } else { NodeType::TableCell };
            node(kind, if blocks.is_empty() { vec![empty_paragraph()] } else { blocks })
        };
        let missing = if fill { width - row.width } else { 0 };
        let cells = row.cells.into_iter().map(|cell| {
            let mut n = cell_node(cell.blocks);
            for (name, span) in [("colspan", cell.columns), ("rowspan", cell.rows)] {
                if span > 1 {
                    n.attrs.insert(name, Value::Number(span as f64));
                }
            }
            if header && all_bold(&n) {
                drop_bold(&mut n);
            }
            n
        });
        node(NodeType::TableRow, cells.chain((0..missing).map(|_| cell_node(Vec::new()))).collect())
    });
    Some(node(NodeType::Table, rows.collect()))
}

/// True if there is no text that is not bold.
fn all_bold(node: &Node) -> bool {
    if node.text.is_some() {
        node.marks.iter().any(|m| m.kind == MarkType::Bold)
    } else {
        node.content.iter().all(all_bold)
    }
}

fn drop_bold(node: &mut Node) {
    node.marks.retain(|m| m.kind != MarkType::Bold);
    node.content.iter_mut().for_each(drop_bold);
}
