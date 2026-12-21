//! `measure_odt_read`: times `lettera_formats::odt::read` on files of n and 4n units of each form, in release:
//! `cargo run --release -p lettera-golden --bin measure_odt_read`. The time grows with the size of the file
//! if the ratio is about 4. With the path of an ODT file as argument it times that file.

use std::io::{Cursor, Write};

use lettera_golden::measure::median_ms;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

const NAMESPACES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink""#;
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR";
const LIST_STYLE: &str = r#"<text:list-style style:name="L"><text:list-level-style-number text:level="1" style:num-format="1"/><text:list-level-style-number text:level="2" style:num-format="a"/></text:list-style>"#;

/// The body of `content.xml`, its automatic styles, and the other parts of the package.
#[derive(Default)]
struct Source {
    body: String,
    styles: String,
    root_attributes: String,
    parts: Vec<(String, Vec<u8>)>,
}

impl Source {
    fn of(body: String) -> Source {
        Source { body, ..Source::default() }
    }

    fn package(&self) -> Vec<u8> {
        let content = format!(
            "<office:document-content {NAMESPACES} {}><office:automatic-styles>{LIST_STYLE}{}</office:automatic-styles>\
             <office:body><office:text>{}</office:text></office:body></office:document-content>",
            self.root_attributes, self.styles, self.body
        );
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        let options = SimpleFileOptions::default();
        let parts = self.parts.iter().map(|(n, d)| (n.as_str(), d.as_slice()));
        for (name, data) in std::iter::once(("content.xml", content.as_bytes())).chain(parts) {
            zip.start_file(name, options).unwrap_or_else(|e| panic!("{e}"));
            zip.write_all(data).unwrap_or_else(|e| panic!("{e}"));
        }
        zip.finish().unwrap_or_else(|e| panic!("{e}")).into_inner()
    }
}

fn each(n: usize, mut one: impl FnMut(usize) -> String) -> String {
    (0..n).map(&mut one).collect()
}

fn paragraphs(n: usize) -> Source {
    Source {
        styles: r#"<style:style style:name="B" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>"#.into(),
        ..Source::of(each(n, |i| {
            format!(r#"<text:p>Paragraph {i} with <text:span text:style-name="B">bold</text:span> text.</text:p>"#)
        }))
    }
}

fn headings(n: usize) -> Source {
    Source::of(each(n, |i| format!(r#"<text:h text:outline-level="{}">Heading {i}</text:h><text:p>text</text:p>"#, 1 + i % 6)))
}

fn cell(t: &str) -> String {
    format!("<table:table-cell><text:p>{t}</text:p></table:table-cell>")
}

fn table(rows: String) -> Source {
    Source::of(format!("<table:table>{rows}</table:table>"))
}

fn table_rows(n: usize) -> Source {
    table(each(n, |i| format!("<table:table-row>{}{}{}</table:table-row>", cell(&i.to_string()), cell("b"), cell("c"))))
}

fn table_columns(n: usize) -> Source {
    table(each(4, |_| format!("<table:table-row>{}</table:table-row>", each(n, |i| cell(&i.to_string())))))
}

fn table_merged(n: usize) -> Source {
    let first = format!(
        r#"<table:table-row><table:table-cell table:number-rows-spanned="{n}"><text:p>x</text:p></table:table-cell>{}</table:table-row>"#,
        cell("y")
    );
    table(first + &each(n, |_| format!("<table:table-row><table:covered-table-cell/>{}</table:table-row>", cell("y"))))
}

/// One row of n cells and n rows of one.
fn table_uneven(n: usize) -> Source {
    let long = format!("<table:table-row>{}</table:table-row>", each(n, |_| cell("a")));
    table(long + &each(n, |_| format!("<table:table-row>{}</table:table-row>", cell("a"))))
}

fn table_repeated(n: usize) -> Source {
    let row = r#"<table:table-row table:number-rows-repeated="1000000"><table:table-cell table:number-columns-repeated="1000000"/></table:table-row>"#;
    table(row.repeat(n))
}

fn list_items(n: usize) -> Source {
    Source::of(format!(
        r#"<text:list text:style-name="L">{}</text:list>"#,
        each(n, |i| format!("<text:list-item><text:p>item {i}</text:p><text:list><text:list-item><text:p>sub</text:p></text:list-item></text:list></text:list-item>"))
    ))
}

fn continued_lists(n: usize) -> Source {
    Source::of(each(n, |i| {
        format!(r#"<text:list text:style-name="L" xml:id="l{i}" text:continue-numbering="true"><text:list-item><text:p>a</text:p></text:list-item></text:list><text:p>x</text:p>"#)
    }))
}

fn long_paragraph(n: usize) -> Source {
    Source::of(format!("<text:p>{}</text:p>", each(n, |i| format!("word{i} <text:span>b</text:span> "))))
}

fn text_pieces(n: usize) -> Source {
    Source::of(format!("<text:p>{}</text:p>", "a &amp; &#233; <!--c--><![CDATA[d]]>".repeat(n)))
}

fn many_spaces(n: usize) -> Source {
    Source::of(format!(r#"<text:p>{}</text:p>"#, r#"x<text:s text:c="1000"/>"#.repeat(n)))
}

fn nesting(n: usize, open: &str, close: &str) -> Source {
    Source::of(format!("{}<text:p>deep</text:p>{}", open.repeat(n), close.repeat(n)))
}

fn nested_sections(n: usize) -> Source {
    nesting(n, "<text:section>", "</text:section>")
}

fn nested_lists(n: usize) -> Source {
    nesting(n, "<text:list><text:list-item><text:p>a</text:p>", "</text:list-item></text:list>")
}

fn nested_tables(n: usize) -> Source {
    nesting(n, "<table:table><table:table-row><table:table-cell>", "</table:table-cell></table:table-row></table:table>")
}

fn nested_spans(n: usize) -> Source {
    Source::of(format!("<text:p>{}deep{}</text:p>", "<text:span>a".repeat(n), "</text:span>".repeat(n)))
}

/// Each level declares a prefix of its own, and uses one declared at the top.
fn nested_namespaces(n: usize) -> Source {
    let open = each(n, |i| format!(r#"<text:section xmlns:a{i}="u">"#));
    Source::of(format!("{open}{}{}", "<text:p>x</text:p>".repeat(100), "</text:section>".repeat(n)))
}

fn many_attributes(n: usize) -> Source {
    Source::of(format!("<text:p {}>x</text:p>", each(n, |i| format!(r#"a{i}="v" "#))))
}

fn root_attributes(n: usize) -> Source {
    Source { root_attributes: each(n, |i| format!(r#"xmlns:p{i}="u" "#)), ..Source::of("<text:p>x</text:p>".repeat(100)) }
}

fn images(n: usize) -> Source {
    let mut source = Source::of(each(n, |i| {
        format!(r#"<text:p><draw:frame><draw:image xlink:href="Pictures/{i}.png"/></draw:frame></text:p>"#)
    }));
    source.parts = (0..n).map(|i| (format!("Pictures/{i}.png"), PNG.to_vec())).collect();
    source
}

fn one_picture_many_times(n: usize) -> Source {
    let frame = r#"<text:p><draw:frame><draw:image xlink:href="Pictures/a.png"/></draw:frame></text:p>"#;
    let mut source = Source::of(frame.repeat(n));
    let mut picture = PNG.to_vec();
    picture.resize(1 << 20, 7);
    source.parts = vec![("Pictures/a.png".into(), picture)];
    source
}

fn inline_picture(n: usize) -> Source {
    Source::of(format!(
        "<text:p><draw:frame><draw:image><office:binary-data>iVBORw0K{}</office:binary-data></draw:image></draw:frame></text:p>",
        "QUFBQUFBQUFBQUFB\n".repeat(n)
    ))
}

fn footnotes(n: usize) -> Source {
    Source::of(format!(
        "<text:p>{}</text:p>",
        each(n, |i| format!("t{i}<text:note><text:note-body><text:p>note {i}</text:p></text:note-body></text:note> "))
    ))
}

fn links(n: usize) -> Source {
    Source::of(format!(
        "<text:p>{}</text:p>",
        each(n, |i| format!(r#"<text:a xlink:href="https://e.org/{i}">link</text:a> "#))
    ))
}

/// Styles each based on the one before, and a paragraph for each.
fn style_chain(n: usize) -> Source {
    Source {
        styles: each(n, |i| {
            format!(r#"<style:style style:name="S{i}" style:family="paragraph" style:parent-style-name="S{}"/>"#, i.saturating_sub(1))
        }),
        ..Source::of(each(n, |i| format!(r#"<text:p text:style-name="S{}">x</text:p>"#, n - 1 - i)))
    }
}

/// Objects that the package does not have, among as many other entries.
fn missing_parts(n: usize) -> Source {
    Source {
        parts: (0..n).map(|i| (format!("other {i}"), Vec::new())).collect(),
        ..Source::of(each(n, |i| format!(r#"<text:p><draw:frame><draw:object xlink:href="./Object {i}"/></draw:frame></text:p>"#)))
    }
}

fn one_formula(n: usize) -> Source {
    let math = format!(r#"<math xmlns="http://www.w3.org/1998/Math/MathML">{}</math>"#, "<mi>x</mi>".repeat(1_000));
    Source {
        parts: vec![("Object/content.xml".into(), math.into_bytes())],
        ..Source::of(each(n, |_| r#"<text:p><draw:frame><draw:object xlink:href="./Object"/></draw:frame></text:p>"#.into()))
    }
}

fn covered_cells(n: usize) -> Source {
    table(format!(
        "<table:table-column/><table:table-row><table:table-cell table:number-columns-spanned=\"2\" \
         table:number-columns-repeated=\"1000\"><text:p>a</text:p></table:table-cell>{}</table:table-row>",
        "<table:covered-table-cell/>".repeat(n)
    ))
}

fn read_ms(bytes: &[u8]) -> f64 {
    median_ms(5, || {
        let imported = lettera_formats::odt::read(bytes, "a").unwrap_or_else(|e| panic!("{e}"));
        std::hint::black_box(&imported);
    })
}

fn main() {
    if let Some(path) = std::env::args().nth(1) {
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
        println!("{path}: {} KB, {:.1} ms", bytes.len() / 1024, read_ms(&bytes));
        return;
    }
    type Form = (&'static str, fn(usize) -> Source, usize);
    let forms: &[Form] = &[
        ("paragraphs", paragraphs, 5_000),
        ("headings", headings, 5_000),
        ("table rows", table_rows, 5_000),
        ("table columns (x4 rows)", table_columns, 1_000),
        ("table merged in a column", table_merged, 5_000),
        ("table with uneven rows", table_uneven, 2_000),
        ("repeated rows and cells", table_repeated, 500),
        ("list items", list_items, 5_000),
        ("continued lists", continued_lists, 5_000),
        ("one long paragraph", long_paragraph, 20_000),
        ("many pieces of one text", text_pieces, 20_000),
        ("text:s", many_spaces, 5_000),
        ("nested sections", nested_sections, 5_000),
        ("nested lists", nested_lists, 5_000),
        ("nested tables", nested_tables, 5_000),
        ("nested spans", nested_spans, 5_000),
        ("nested namespaces", nested_namespaces, 5_000),
        ("attributes of one element", many_attributes, 20_000),
        ("namespaces of the root", root_attributes, 20_000),
        ("pictures", images, 2_000),
        ("one picture many times", one_picture_many_times, 5_000),
        ("one inline picture", inline_picture, 20_000),
        ("footnotes", footnotes, 5_000),
        ("links", links, 5_000),
        ("styles based on one another", style_chain, 5_000),
        ("parts that are not there", missing_parts, 5_000),
        ("one formula many times", one_formula, 5_000),
        ("covered cells after a span", covered_cells, 20_000),
        ("unclosed elements", |n| Source::of("<text:span>".repeat(n)), 20_000),
        ("unknown entities", |n| Source::of(format!("<text:p>{}</text:p>", "&x;".repeat(n))), 20_000),
    ];
    println!("{:<28} {:>8} {:>10} {:>10} {:>7}", "form", "n", "n (ms)", "4n (ms)", "ratio");
    for &(name, make, n) in forms {
        let a = read_ms(&make(n).package());
        let b = read_ms(&make(4 * n).package());
        println!("{name:<28} {n:>8} {a:>10.2} {b:>10.2} {:>7.2}", b / a.max(0.001));
    }
}
