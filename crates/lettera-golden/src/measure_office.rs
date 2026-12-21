//! Measures a writer of office files on the novel of the golden corpus and on the shapes that could make it slow,
//! each at two lengths (n and 4n). A ratio near 4 means linear time. The document is already in memory; the time
//! is that of the writer, compression included.

use std::path::PathBuf;

use lettera_formats::export::{ExportImage, ExportOptions, ImageType};
use lettera_model::{from_json, Mark, MarkType, Node, NodeType, Value};

use crate::generate_odt::with;
use crate::measure::median_ms;

pub type Write = fn(&Node, &ExportOptions) -> Vec<u8>;

/// The time of `write`, and the size of the package.
fn write_ms(write: Write, doc: &Node, rounds: usize) -> (f64, usize) {
    // The pictures of the `pictures` shape: the two of each pair have the same bytes.
    let mut options = ExportOptions::default();
    for (i, block) in doc.content.iter().enumerate() {
        if block.kind == NodeType::Image {
            let data = (i / 2).to_le_bytes().repeat(128);
            let image = ExportImage { data, kind: ImageType::Png, width: 40, height: 20 };
            options.images.insert(format!("{i}"), image);
        }
    }
    let mut size = 0;
    let ms = median_ms(rounds, || size = write(doc, &options).len());
    (ms, size)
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
    let pictures = many(&|i| {
        let mut image = Node::new(NodeType::Image);
        image.attrs.insert("src", Value::String(format!("{i}")));
        image
    });
    let links = many(&|i| {
        let mut text = Node::text("link ");
        let mut mark = Mark::new(MarkType::Link);
        mark.attrs.insert("href", Value::String(format!("https://a.it/{i}")));
        text.marks.push(mark);
        text
    });
    let ordered = many(&|_| with(NodeType::OrderedList, vec![with(NodeType::ListItem, vec![paragraph("voce")])]));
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
        ("pictures", with(NodeType::Doc, pictures)),
        ("links", with(NodeType::Doc, vec![with(NodeType::Paragraph, links)])),
        ("ordered lists", with(NodeType::Doc, ordered)),
        ("one paragraph", with(NodeType::Doc, vec![paragraph(&"parola  ".repeat(n * 10))])),
    ]
}

/// Measures a writer and prints the times; `format` is its name.
pub fn run(format: &str, write: Write) {
    let rounds: usize = std::env::args().nth(1).and_then(|g| g.parse().ok()).unwrap_or(20);
    let expected_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/romanzo-150k/attesi");
    let json = ["doc-assestato.json", "doc.json"]
        .iter()
        .find_map(|f| std::fs::read_to_string(expected_dir.join(f)).ok())
        .unwrap_or_else(|| panic!("no doc.json in {}", expected_dir.display()));
    let novel = from_json(&json).unwrap_or_else(|e| panic!("{e}"));
    let (time, size) = write_ms(write, &novel, rounds);
    println!("romanzo-150k: {size} bytes of {format}, {rounds} rounds, median {time:.1} ms");
    let mut four = novel.clone();
    (0..3).for_each(|_| four.content.extend(novel.content.iter().cloned()));
    let (time_four, size) = write_ms(write, &four, rounds);
    println!("four novels:  {size} bytes of {format}, median {time_four:.1} ms, ratio {:.2}", time_four / time);

    for ((name, small), (_, large)) in shapes(2000).into_iter().zip(shapes(8000)) {
        let (a, _) = write_ms(write, &small, rounds.min(7));
        let (b, _) = write_ms(write, &large, rounds.min(7));
        println!("{name}: n=2000 {a:.1} ms, n=8000 {b:.1} ms, ratio {:.2}", b / a);
    }
}
