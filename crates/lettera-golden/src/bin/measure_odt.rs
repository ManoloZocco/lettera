//! `measure_odt [rounds]`: measures `lettera_formats::odt::write` on the novel of the golden corpus and on
//! the shapes that could make it slow, each at two lengths (n and 4n), in release:
//! `cargo run --release -p lettera-golden --bin measure_odt`.
//! A ratio near 4 means linear time. The document is already in memory; the time is that of `write`,
//! compression included.

use std::path::PathBuf;

use lettera_formats::export::ExportOptions;
use lettera_formats::odt::write;
use lettera_golden::measure::median_ms;
use lettera_model::{from_json, Mark, MarkType, Node, NodeType, Value};

/// The time of `write`, and the size of the package.
fn write_ms(doc: &Node, rounds: usize) -> (f64, usize) {
    let options = ExportOptions::default();
    let mut size = 0;
    let ms = median_ms(rounds, || size = write(doc, &options).unwrap_or_else(|e| panic!("{e}")).len());
    (ms, size)
}

fn with(kind: NodeType, content: Vec<Node>) -> Node {
    let mut node = Node::new(kind);
    node.content = content;
    node
}

fn paragraph(text: &str) -> Node {
    with(NodeType::Paragraph, vec![Node::text(text)])
}

fn shapes(n: usize) -> Vec<(&'static str, Node)> {
    let many = |f: &dyn Fn(usize) -> Node| (0..n).map(f).collect::<Vec<_>>();
    let styled = |i: usize| {
        let mut text = Node::text("parola ");
        let mut mark = Mark::new(MarkType::TextStyle);
        mark.attrs.insert("color", Value::String(format!("#{i:06x}")));
        text.marks.push(mark);
        text
    };
    let note = |i: usize, kind: NodeType| {
        let mut node = Node::new(kind);
        node.attrs.insert("id", Value::String(format!("fn-{i}")));
        node
    };
    let notes = many(&|i| with(NodeType::Paragraph, vec![note(i, NodeType::FootnoteRef)]))
        .into_iter()
        .chain(many(&|i| {
            let mut content = note(i, NodeType::FootnoteContent);
            content.content.push(Node::text("testo della nota"));
            content
        }))
        .collect();
    let cell = || with(NodeType::TableCell, vec![paragraph("cella")]);
    let rows = many(&|_| with(NodeType::TableRow, vec![cell(), cell(), cell()]));
    // Header rows, and cells merged over two columns and three rows.
    let merged = many(&|i| {
        let mut first = with(if i < n / 2 { NodeType::TableHeader } else { NodeType::TableCell }, vec![paragraph("a")]);
        first.attrs.insert("colspan", Value::Number(2.0));
        first.attrs.insert("rowspan", Value::Number(if i % 3 == 0 { 3.0 } else { 1.0 }));
        with(NodeType::TableRow, vec![first])
    });
    let items = many(&|_| with(NodeType::ListItem, vec![paragraph("voce")]));
    let tables = many(&|_| with(NodeType::Table, vec![with(NodeType::TableRow, vec![cell()])]));
    let lists = many(&|_| with(NodeType::BulletList, vec![with(NodeType::ListItem, vec![paragraph("voce")])]));
    vec![
        ("paragraphs", with(NodeType::Doc, many(&|_| paragraph("Un paragrafo di testo come tanti.")))),
        ("styles", with(NodeType::Doc, vec![with(NodeType::Paragraph, many(&styled))])),
        ("footnotes", with(NodeType::Doc, notes)),
        ("one table", with(NodeType::Doc, vec![with(NodeType::Table, rows)])),
        ("merged cells", with(NodeType::Doc, vec![with(NodeType::Table, merged)])),
        ("tables", with(NodeType::Doc, tables)),
        ("one list", with(NodeType::Doc, vec![with(NodeType::BulletList, items)])),
        ("lists", with(NodeType::Doc, lists)),
        ("one paragraph", with(NodeType::Doc, vec![paragraph(&"parola  ".repeat(n * 10))])),
    ]
}

fn main() {
    let rounds: usize = std::env::args().nth(1).and_then(|g| g.parse().ok()).unwrap_or(20);
    let expected_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/romanzo-150k/attesi");
    let json = ["doc-assestato.json", "doc.json"]
        .iter()
        .find_map(|f| std::fs::read_to_string(expected_dir.join(f)).ok())
        .unwrap_or_else(|| panic!("no doc.json in {}", expected_dir.display()));
    let novel = from_json(&json).unwrap_or_else(|e| panic!("{e}"));
    let (time, size) = write_ms(&novel, rounds);
    println!("romanzo-150k: {size} bytes of ODT, {rounds} rounds, median {time:.1} ms");
    let mut four = novel.clone();
    (0..3).for_each(|_| four.content.extend(novel.content.iter().cloned()));
    let (time_four, size) = write_ms(&four, rounds);
    println!("four novels:  {size} bytes of ODT, median {time_four:.1} ms, ratio {:.2}", time_four / time);

    for ((name, small), (_, large)) in shapes(2000).into_iter().zip(shapes(8000)) {
        let (a, _) = write_ms(&small, rounds.min(7));
        let (b, _) = write_ms(&large, rounds.min(7));
        println!("{name}: n=2000 {a:.1} ms, n=8000 {b:.1} ms, ratio {:.2}", b / a);
    }
}
