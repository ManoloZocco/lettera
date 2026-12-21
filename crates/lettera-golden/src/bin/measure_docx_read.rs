//! `measure_docx_read`: times `lettera_formats::docx::read` on files of n and 4n units of each form, in release:
//! `cargo run --release -p lettera-golden --bin measure_docx_read`. The time grows with the size of the file
//! if the ratio is about 4. With the path of a DOCX file as argument it times that file; with `--form
//! NAME FILE` it writes to FILE the form of that name at 4n, and with `--once FILE` it reads it once, to
//! measure its memory.

use lettera_golden::measure::{each, median_ms, package, print_ratios};

const NAMESPACES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;
const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR";

/// The body of `document.xml`, the inside of the other parts and the pictures.
#[derive(Default)]
struct Source {
    body: String,
    styles: String,
    numbering: String,
    footnotes: String,
    relationships: String,
    root_attributes: String,
    parts: Vec<(String, Vec<u8>)>,
}

impl Source {
    fn of(body: String) -> Source {
        Source { body, ..Source::default() }
    }

    fn package(&self) -> Vec<u8> {
        let part = |root: &str, inside: &str| format!("<w:{root} {NAMESPACES}>{inside}</w:{root}>");
        let document = format!(
            "<w:document {NAMESPACES} {}><w:body>{}</w:body></w:document>",
            self.root_attributes, self.body
        );
        let lists = "<w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:numFmt w:val=\"decimal\"/></w:lvl>\
                     <w:lvl w:ilvl=\"1\"><w:numFmt w:val=\"lowerLetter\"/></w:lvl></w:abstractNum>\
                     <w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num>";
        let relationships = format!(
            "<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}</Relationships>",
            self.relationships
        );
        let parts = [
            ("word/document.xml", document),
            ("word/styles.xml", part("styles", &self.styles)),
            ("word/numbering.xml", part("numbering", &format!("{lists}{}", self.numbering))),
            ("word/footnotes.xml", part("footnotes", &self.footnotes)),
            ("word/_rels/document.xml.rels", relationships),
        ];
        let parts = parts.iter().map(|(n, d)| (*n, d.as_bytes()));
        package(parts.chain(self.parts.iter().map(|(n, d)| (n.as_str(), d.as_slice()))))
    }
}

fn p(properties: &str, inside: &str) -> String {
    format!("<w:p><w:pPr>{properties}</w:pPr>{inside}</w:p>")
}

fn t(text: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>")
}

fn relationship(id: &str, kind: &str, target: &str) -> String {
    let mode = if target.starts_with("http") { " TargetMode=\"External\"" } else { "" };
    format!("<Relationship Id=\"{id}\" Type=\"{RELATIONSHIPS}{kind}\" Target=\"{target}\"{mode}/>")
}

fn paragraphs(n: usize) -> Source {
    let bold = "<w:r><w:rPr><w:b/></w:rPr><w:t>bold</w:t></w:r>";
    Source::of(each(n, |i| p("", &(t(&format!("Paragraph {i} ")) + bold))))
}

fn headings(n: usize) -> Source {
    Source::of(each(n, |i| p(&format!("<w:outlineLvl w:val=\"{}\"/>", i % 6), &t("Heading")) + &p("", &t("text"))))
}

fn cell(properties: &str, text: &str) -> String {
    format!("<w:tc><w:tcPr>{properties}</w:tcPr>{}</w:tc>", p("", &t(text)))
}

fn table(rows: String) -> Source {
    Source::of(format!("<w:tbl>{rows}</w:tbl>"))
}

fn table_rows(n: usize) -> Source {
    table(each(n, |i| format!("<w:tr>{}{}{}</w:tr>", cell("", &i.to_string()), cell("", "b"), cell("", "c"))))
}

fn table_columns(n: usize) -> Source {
    table(each(4, |_| format!("<w:tr>{}</w:tr>", each(n, |i| cell("", &i.to_string())))))
}

fn table_merged(n: usize) -> Source {
    let first = format!("<w:tr>{}</w:tr>", cell("<w:vMerge w:val=\"restart\"/>", "x"));
    table(first + &each(n, |_| format!("<w:tr>{}</w:tr>", cell("<w:vMerge/>", "y"))))
}

/// One row of n cells and n rows of one.
fn table_uneven(n: usize) -> Source {
    let long = format!("<w:tr>{}</w:tr>", each(n, |_| cell("", "a")));
    table(long + &each(n, |_| format!("<w:tr>{}</w:tr>", cell("", "a"))))
}

fn huge_spans(n: usize) -> Source {
    table(each(n, |_| {
        let properties = "<w:gridSpan w:val=\"4000000000\"/><w:vMerge/>";
        format!("<w:tr><w:trPr><w:gridBefore w:val=\"4000000000\"/></w:trPr>{}</w:tr>", cell(properties, "a"))
    }))
}

/// Tables with one wide row and 99 short ones.
fn wide_tables(n: usize) -> Source {
    let table = format!(
        "<w:tbl><w:tr>{}</w:tr>{}</w:tbl>",
        cell("<w:gridSpan w:val=\"1000\"/>", "a"),
        format!("<w:tr>{}</w:tr>", cell("", "a")).repeat(99)
    );
    Source::of(table.repeat(n))
}

fn item(list: usize, level: usize) -> String {
    p(&format!("<w:numPr><w:ilvl w:val=\"{level}\"/><w:numId w:val=\"{list}\"/></w:numPr>"), &t("item"))
}

fn list_items(n: usize) -> Source {
    Source::of(each(n, |_| item(1, 0) + &item(1, 1)))
}

fn many_lists(n: usize) -> Source {
    Source {
        numbering: each(n, |i| {
            format!(
                "<w:num w:numId=\"{}\"><w:abstractNumId w:val=\"0\"/><w:lvlOverride w:ilvl=\"0\">\
                 <w:startOverride w:val=\"3\"/></w:lvlOverride></w:num>",
                i + 2
            )
        }),
        ..Source::of(each(n, |i| item(i + 2, 0)))
    }
}

/// Definitions that each point to the next through a list style.
fn linked_lists(n: usize) -> Source {
    Source {
        styles: each(n, |i| {
            format!(
                "<w:style w:type=\"numbering\" w:styleId=\"L{i}\"><w:pPr><w:numPr><w:numId w:val=\"{}\"/></w:numPr>\
                 </w:pPr></w:style>",
                (i + 1) % n + 2
            )
        }),
        numbering: each(n, |i| {
            format!(
                "<w:abstractNum w:abstractNumId=\"a{i}\"><w:numStyleLink w:val=\"L{i}\"/></w:abstractNum>\
                 <w:num w:numId=\"{}\"><w:abstractNumId w:val=\"a{i}\"/></w:num>",
                i + 2
            )
        }),
        ..Source::of(each(n, |i| item(i + 2, 0)))
    }
}

/// Styles each based on the one before, and a paragraph for each.
fn style_chain(n: usize) -> Source {
    Source {
        styles: each(n, |i| {
            format!(
                "<w:style w:type=\"paragraph\" w:styleId=\"S{i}\"><w:basedOn w:val=\"S{}\"/></w:style>",
                (i + n - 1) % n
            )
        }),
        ..Source::of(each(n, |i| p(&format!("<w:pStyle w:val=\"S{}\"/>", n - 1 - i), &t("x"))))
    }
}

/// A default style with a long name, which every paragraph has.
fn long_default_style(n: usize) -> Source {
    let name = "s".repeat(n * 20);
    Source {
        styles: format!("<w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"{name}\"/>"),
        ..Source::of(item(1, 0).repeat(n))
    }
}

fn long_paragraph(n: usize) -> Source {
    Source::of(p("", &each(n, |i| format!("{}<w:r><w:rPr><w:i/></w:rPr><w:t>b</w:t></w:r>", t(&format!("word{i} "))))))
}

fn text_pieces(n: usize) -> Source {
    Source::of(p("", &format!("<w:r><w:t>{}</w:t></w:r>", "a &amp; &#233; <!--c--><![CDATA[d]]>".repeat(n))))
}

fn deleted_marks(n: usize) -> Source {
    Source::of(p("<w:rPr><w:del/></w:rPr>", &t("x ")).repeat(n))
}

const FIELD_START: &str = "<w:r><w:fldChar w:fldCharType=\"begin\"/></w:r>\
                           <w:r><w:instrText>HYPERLINK \"https://e.org\"</w:instrText></w:r>\
                           <w:r><w:fldChar w:fldCharType=\"separate\"/></w:r>";
const FIELD_END: &str = "<w:r><w:fldChar w:fldCharType=\"end\"/></w:r>";

fn fields(n: usize, inside: &str) -> String {
    format!("{FIELD_START}{inside}{FIELD_END}").repeat(n)
}

fn complex_fields(n: usize) -> Source {
    Source::of(p("", &fields(n, &t("link "))))
}

fn unclosed_fields(n: usize) -> Source {
    Source::of(p("", &"<w:r><w:fldChar w:fldCharType=\"begin\"/><w:t>a</w:t></w:r>".repeat(n)))
}

fn stray_ends(n: usize) -> Source {
    let run = "<w:r><w:fldChar w:fldCharType=\"end\"/><w:fldChar w:fldCharType=\"separate\"/><w:t>a</w:t></w:r>";
    Source::of(p("", &run.repeat(n)))
}

fn nested_fields(n: usize) -> Source {
    Source::of(p("", &(FIELD_START.repeat(n) + &t("deep") + &FIELD_END.repeat(n))))
}

fn nesting(n: usize, open: &str, close: &str) -> Source {
    Source::of(format!("{}{}{}", open.repeat(n), p("", &t("deep")), close.repeat(n)))
}

fn nested_controls(n: usize) -> Source {
    nesting(n, "<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>")
}

fn nested_tables(n: usize) -> Source {
    nesting(n, "<w:tbl><w:tr><w:tc>", "</w:tc></w:tr></w:tbl>")
}

fn nested_boxes(n: usize) -> Source {
    nesting(n, "<w:p><w:r><w:drawing><w:txbxContent>", "</w:txbxContent></w:drawing></w:r></w:p>")
}

fn nested_links(n: usize) -> Source {
    let open = "<w:hyperlink w:anchor=\"a\">".repeat(n);
    Source::of(p("", &format!("{open}{}{}", t("deep"), "</w:hyperlink>".repeat(n))))
}

fn nested_alternates(n: usize) -> Source {
    nesting(n, "<mc:AlternateContent><mc:Choice Requires=\"w\">", "</mc:Choice></mc:AlternateContent>")
}

fn many_attributes(n: usize) -> Source {
    Source::of(format!("<w:p {}>{}</w:p>", each(n, |i| format!("a{i}=\"v\" ")), t("x")))
}

fn root_attributes(n: usize) -> Source {
    Source { root_attributes: each(n, |i| format!("xmlns:p{i}=\"u\" ")), ..Source::of(p("", &t("x")).repeat(100)) }
}

fn drawing(id: &str, description: &str) -> String {
    format!(
        "<w:r><w:drawing><wp:inline><wp:docPr id=\"1\" name=\"x\" descr=\"{description}\"/><a:blip r:embed=\"{id}\"/>\
         </wp:inline></w:drawing></w:r>"
    )
}

fn pictures(n: usize) -> Source {
    Source {
        relationships: each(n, |i| relationship(&format!("p{i}"), "image", &format!("media/{i}.png"))),
        parts: (0..n).map(|i| (format!("word/media/{i}.png"), PNG.to_vec())).collect(),
        ..Source::of(each(n, |i| p("", &drawing(&format!("p{i}"), "d"))))
    }
}

fn one_picture_many_times(n: usize) -> Source {
    let mut picture = PNG.to_vec();
    picture.resize(1 << 20, 7);
    Source {
        relationships: relationship("p", "image", "media/a.png"),
        parts: vec![("word/media/a.png".into(), picture)],
        ..Source::of(p("", &drawing("p", "d")).repeat(n))
    }
}

fn missing_pictures(n: usize) -> Source {
    Source {
        relationships: each(n, |i| relationship(&format!("p{i}"), "image", &format!("media/{i}.png"))),
        ..Source::of(each(n, |i| p("", &(drawing(&format!("p{i}"), "d") + &drawing(&format!("q{i}"), "d")))))
    }
}

/// A group of pictures with one long description.
fn long_description(n: usize) -> Source {
    let blips = "<a:blip r:embed=\"p\"/>".repeat(n);
    Source {
        relationships: relationship("p", "image", "media/a.png"),
        parts: vec![("word/media/a.png".into(), PNG.to_vec())],
        ..Source::of(p(
            "",
            &format!(
                "<w:r><w:drawing><wp:docPr descr=\"{}\"/>{blips}</w:drawing></w:r>",
                "a".repeat(n * 100)
            ),
        ))
    }
}

fn note(id: &str, inside: &str) -> String {
    format!("<w:footnote w:id=\"{id}\">{}</w:footnote>", p("", inside))
}

fn cite(id: &str) -> String {
    format!("<w:r><w:footnoteReference w:id=\"{id}\"/></w:r>")
}

fn footnotes(n: usize) -> Source {
    Source {
        footnotes: each(n, |i| note(&i.to_string(), &t("note"))),
        ..Source::of(p("", &each(n, |i| t("x") + &cite(&i.to_string()))))
    }
}

fn one_note_many_times(n: usize) -> Source {
    Source { footnotes: note("1", &t(&"long ".repeat(n * 4))), ..Source::of(p("", &cite("1").repeat(n))) }
}

fn notes_citing_notes(n: usize) -> Source {
    Source {
        footnotes: each(n, |i| note(&i.to_string(), &(t("note") + &cite(&((i + 1) % n).to_string())))),
        ..Source::of(p("", &cite("0").repeat(n)))
    }
}

fn missing_notes(n: usize) -> Source {
    Source::of(p("", &each(n, |i| t("x") + &cite(&i.to_string()))))
}

fn links(n: usize) -> Source {
    Source {
        relationships: each(n, |i| relationship(&format!("l{i}"), "hyperlink", &format!("https://e.org/{i}"))),
        ..Source::of(p("", &each(n, |i| format!("<w:hyperlink r:id=\"l{i}\">{}</w:hyperlink>{}", t("link"), t(" ")))))
    }
}

fn missing_links(n: usize) -> Source {
    Source::of(p("", &each(n, |i| format!("<w:hyperlink r:id=\"l{i}\">{}</w:hyperlink>", t("x")))))
}

/// A long address on a link with n pieces that cannot be joined.
fn long_address(n: usize) -> Source {
    let runs = format!("<w:r><w:rPr><w:b/></w:rPr><w:t>b</w:t></w:r>{}", t("t")).repeat(n);
    Source {
        relationships: relationship("l", "hyperlink", &format!("https://e.org/{}", "a".repeat(15_000))),
        ..Source::of(p("", &format!("<w:hyperlink r:id=\"l\">{runs}</w:hyperlink>")))
    }
}

/// n links with an anchor each on a long address.
fn long_anchored_address(n: usize) -> Source {
    let link = format!("<w:hyperlink r:id=\"l\" w:anchor=\"a\">{}</w:hyperlink>", t("x"));
    Source {
        relationships: relationship("l", "hyperlink", &format!("https://e.org/{}", "a".repeat(15_000))),
        ..Source::of(p("", &link.repeat(n)))
    }
}

fn read_ms(bytes: &[u8]) -> f64 {
    median_ms(5, || {
        let imported = lettera_formats::docx::read(bytes, "a").unwrap_or_else(|e| panic!("{e}"));
        std::hint::black_box(&imported);
    })
}

fn main() {
    type Form = (&'static str, fn(usize) -> Source, usize);
    let forms: &[Form] = &[
        ("paragraphs", paragraphs, 5_000),
        ("headings", headings, 5_000),
        ("table rows", table_rows, 5_000),
        ("table columns (x4 rows)", table_columns, 1_000),
        ("table merged in a column", table_merged, 5_000),
        ("table with uneven rows", table_uneven, 2_000),
        ("huge gridSpan and vMerge", huge_spans, 5_000),
        ("wide tables", wide_tables, 100),
        ("list items", list_items, 5_000),
        ("lists with overrides", many_lists, 5_000),
        ("lists linked in a circle", linked_lists, 2_500),
        ("styles based on one another", style_chain, 5_000),
        ("a long default style", long_default_style, 5_000),
        ("one long paragraph", long_paragraph, 20_000),
        ("many pieces of one text", text_pieces, 20_000),
        ("deleted paragraph marks", deleted_marks, 10_000),
        ("complex fields", complex_fields, 5_000),
        ("fields never closed", unclosed_fields, 20_000),
        ("fields never opened", stray_ends, 20_000),
        ("nested fields", nested_fields, 5_000),
        ("nested content controls", nested_controls, 5_000),
        ("nested tables", nested_tables, 5_000),
        ("nested text boxes", nested_boxes, 5_000),
        ("nested links", nested_links, 5_000),
        ("nested alternate content", nested_alternates, 5_000),
        ("attributes of one element", many_attributes, 20_000),
        ("namespaces of the root", root_attributes, 20_000),
        ("pictures", pictures, 2_500),
        ("one picture many times", one_picture_many_times, 5_000),
        ("pictures that are not there", missing_pictures, 2_500),
        ("a group with a long alt", long_description, 2_500),
        ("footnotes", footnotes, 5_000),
        ("one note many times", one_note_many_times, 5_000),
        ("notes that cite notes", notes_citing_notes, 2_500),
        ("notes that are not there", missing_notes, 5_000),
        ("links", links, 5_000),
        ("links that are not there", missing_links, 5_000),
        ("a long address", long_address, 2_500),
        ("a long address with anchors", long_anchored_address, 2_500),
        ("unclosed elements", |n| Source::of("<w:sdt>".repeat(n)), 20_000),
        ("unknown entities", |n| Source::of(p("", &t(&"&x;".repeat(n)))), 20_000),
    ];
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match arguments.as_slice() {
        [flag, name, path] if flag == "--form" => {
            let form = forms.iter().find(|f| f.0 == name).unwrap_or_else(|| panic!("no form {name}"));
            std::fs::write(path, (form.1)(4 * form.2).package()).unwrap_or_else(|e| panic!("{path}: {e}"));
        }
        // One read, whose memory `/usr/bin/time -l` can tell.
        [flag, path] if flag == "--once" => {
            let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
            let start = std::time::Instant::now();
            let outcome = lettera_formats::docx::read(&bytes, "a").map(|i| i.warnings);
            println!("{:.1} ms {outcome:?}", start.elapsed().as_secs_f64() * 1000.0);
        }
        [flag] if flag == "--names" => forms.iter().for_each(|f| println!("{}", f.0)),
        [path] => {
            let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
            println!("{path}: {} KB, {:.1} ms", bytes.len() / 1024, read_ms(&bytes));
        }
        _ => print_ratios(forms, |make, n| read_ms(&make(n).package())),
    }
}
