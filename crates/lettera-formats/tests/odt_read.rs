//! Reading ODT files. The expected documents are written from what the XML says (and what the application
//! that wrote the file shows), as outlines: one line for a node, indented under its parent, with the
//! attributes that are not the schema's defaults and, for text, its marks.
//!
//! The file of the golden corpus (`da-odt`) and one written by TextEdit (`tests/data/odt/textedit.odt`, from
//! `textutil -convert odt scripts/golden/office/lettera-di-prova.html`) have their expected outline in
//! `tests/data/odt/`.

#![allow(clippy::unwrap_used)]

mod common;
mod package;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use common::{body, outline, root};
use lettera_formats::export::{ExportImage, ExportOptions, ImageType};
use lettera_formats::import::{Error, Imported, Warning};
use lettera_formats::odt;
use lettera_model::{from_json, to_json, validate, Node, Value};
use package::{package, PNG};

const PNG_BASE64: &str = "iVBORw0KGgoAAAANSUhEUg==";

fn data(name: &str) -> Vec<u8> {
    fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/odt").join(name)).unwrap()
}

fn expected(name: &str) -> String {
    String::from_utf8(data(name)).unwrap().trim_end().to_owned()
}

fn read_bytes(bytes: &[u8]) -> Imported {
    let imported = odt::read(bytes, "assets").unwrap();
    validate(&imported.document).unwrap();
    imported
}

const NAMESPACES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0" xmlns:math="http://www.w3.org/1998/Math/MathML""#;

/// The styles that the tests use: named ones as in `styles.xml`, automatic ones as in `content.xml`.
const STYLES: &str = r#"<office:styles>
<style:default-style style:family="paragraph"><style:text-properties fo:font-size="12pt"/></style:default-style>
<style:style style:name="Standard" style:family="paragraph"/>
<style:style style:name="Heading" style:family="paragraph" style:parent-style-name="Standard"><style:text-properties fo:font-weight="bold"/></style:style>
<style:style style:name="Heading_20_2" style:display-name="Heading 2" style:family="paragraph" style:parent-style-name="Heading" style:default-outline-level="2"/>
<style:style style:name="Title" style:family="paragraph" style:parent-style-name="Heading"/>
<style:style style:name="Quotations" style:family="paragraph" style:parent-style-name="Standard"/>
<style:style style:name="Preformatted_20_Text" style:display-name="Preformatted Text" style:family="paragraph" style:parent-style-name="Standard"/>
<style:style style:name="Strong" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style>
<text:list-style style:name="Num"><text:list-level-style-number text:level="1" style:num-format="1" style:num-suffix="."/><text:list-level-style-number text:level="2" style:num-format="a" style:num-suffix=")"/></text:list-style>
<text:list-style style:name="Bul"><text:list-level-style-bullet text:level="1" text:bullet-char="•"/></text:list-style>
</office:styles>"#;

const AUTOMATIC: &str = r##"<office:automatic-styles>
<style:style style:name="B" style:family="text"><style:text-properties fo:font-weight="700"/></style:style>
<style:style style:name="I" style:family="text"><style:text-properties fo:font-style="italic"/></style:style>
<style:style style:name="U" style:family="text"><style:text-properties style:text-underline-style="solid"/></style:style>
<style:style style:name="S" style:family="text"><style:text-properties style:text-line-through-style="solid"/></style:style>
<style:style style:name="Sup" style:family="text"><style:text-properties style:text-position="super 58%"/></style:style>
<style:style style:name="Sub" style:family="text"><style:text-properties style:text-position="-8% 80%"/></style:style>
<style:style style:name="Hl" style:family="text"><style:text-properties fo:background-color="#ffff00"/></style:style>
<style:style style:name="NoBold" style:family="text"><style:text-properties fo:font-weight="normal"/></style:style>
<style:style style:name="Hidden" style:family="text"><style:text-properties text:display="none"/></style:style>
<style:style style:name="PBold" style:family="paragraph" style:parent-style-name="Standard"><style:text-properties fo:font-weight="bold"/></style:style>
<style:style style:name="PHead" style:family="paragraph" style:parent-style-name="Heading_20_2"><style:paragraph-properties fo:text-align="center"/><style:text-properties fo:font-style="italic"/></style:style>
<style:style style:name="PQuote" style:family="paragraph" style:parent-style-name="Quotations"/>
<style:style style:name="PCode" style:family="paragraph" style:parent-style-name="Preformatted_20_Text"/>
<style:style style:name="PEnd" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:text-align="end"/></style:style>
<style:style style:name="Loop1" style:family="paragraph" style:parent-style-name="Loop2"><style:text-properties fo:font-weight="bold"/></style:style>
<style:style style:name="Loop2" style:family="paragraph" style:parent-style-name="Loop1"><style:text-properties fo:font-style="italic"/></style:style>
</office:automatic-styles>"##;

fn content(body: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content {NAMESPACES}>{AUTOMATIC}\
         <office:body><office:text>{body}</office:text></office:body></office:document-content>"
    )
}

fn styles() -> String {
    format!("<office:document-styles {NAMESPACES}>{STYLES}</office:document-styles>")
}

/// A file with the styles of the tests, this body and these other parts.
fn file(body: &str, more: &[(&str, &[u8])]) -> Vec<u8> {
    let (content, styles) = (content(body), styles());
    let mut parts: Vec<(&str, &[u8])> = vec![("content.xml", content.as_bytes()), ("styles.xml", styles.as_bytes())];
    parts.extend_from_slice(more);
    package(&parts)
}

fn read(xml: &str) -> Imported {
    read_bytes(&file(xml, &[]))
}

fn check(xml: &str, expected_outline: &str) {
    let got = body(&read(xml));
    assert_eq!(got, expected_outline.trim_matches('\n'), "\nsource: {xml}");
}

/// All the text of a document, a space between a node and the next.
fn all_text(node: &Node) -> String {
    let mut out = String::new();
    let mut stack = vec![node];
    while let Some(node) = stack.pop() {
        if let Some(text) = &node.text {
            out.push_str(text);
            out.push(' ');
        }
        stack.extend(node.content.iter().rev());
    }
    out
}

// The files that applications write.

#[test]
fn libreoffice_file_of_the_golden_corpus() {
    let imported = read_bytes(&fs::read(root().join("tests/golden/da-odt/sorgente.odt")).unwrap());
    assert_eq!(outline(&imported.document), expected("libreoffice.expected.txt"));
    assert_eq!(imported.images.len(), 1);
    assert_eq!(imported.images[0].name, "img001.png");
    assert!(imported.images[0].data.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn textedit_file_has_marks_nested_lists_table_and_a_line_break() {
    let imported = read_bytes(&data("textedit.odt"));
    assert_eq!(outline(&imported.document), expected("textedit.expected.txt"));
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

/// Files made in Writer through its programming interface: numbered headings and an index; lists from a style, by
/// hand, continued and restarted; merged, split and nested tables; tracked changes, a comment, hidden text, notes,
/// a hidden section, a text box and a picture.
#[test]
fn writer_files() {
    for name in ["writer-headings", "writer-lists", "writer-tables", "writer-changes"] {
        let imported = read_bytes(&data(&format!("{name}.odt")));
        assert_eq!(outline(&imported.document), expected(&format!("{name}.expected.txt")), "{name}");
        assert!(imported.warnings.is_empty(), "{name}: {:?}", imported.warnings);
    }
}

// What is read.

#[test]
fn headings_from_the_element_from_the_outline_level_of_the_style_and_from_the_title() {
    check(
        r#"<text:h text:outline-level="1">One</text:h><text:p text:style-name="Heading_20_2">Two</text:p>
           <text:p text:style-name="Title">Three</text:p><text:h text:style-name="PHead" text:outline-level="3">Four
           <text:span text:style-name="B">bold</text:span></text:h><text:h text:outline-level="9">Deep</text:h>
           <text:p>plain</text:p>"#,
        r#"
heading level=1
  "One"
heading level=2
  "Two"
heading level=1
  "Three"
heading textAlign="center" level=3
  "Four bold" {italic}
heading level=6
  "Deep"
paragraph
  "plain"
"#,
    );
}

#[test]
fn the_character_formatting_and_the_alignment() {
    check(
        r#"<text:p><text:span text:style-name="B">b</text:span><text:span text:style-name="I">i</text:span><text:span text:style-name="U">u</text:span><text:span text:style-name="S">s</text:span><text:span text:style-name="Sup">p</text:span><text:span text:style-name="Sub">q</text:span><text:span text:style-name="Hl">h</text:span><text:span text:style-name="Strong">g</text:span></text:p>
           <text:p text:style-name="PBold">all <text:span text:style-name="NoBold">but this</text:span></text:p>
           <text:p text:style-name="PEnd">right</text:p>"#,
        r#"
paragraph
  "b" {bold}
  "i" {italic}
  "u" {underline}
  "s" {strike}
  "p" {superscript}
  "q" {subscript}
  "h" {highlight}
  "g" {bold}
paragraph
  "all" {bold}
  " but this"
paragraph textAlign="right"
  "right"
"#,
    );
}

#[test]
fn styles_that_go_in_a_circle_do_not_hang() {
    check(r#"<text:p text:style-name="Loop1">x</text:p>"#, "paragraph\n  \"x\" {bold,italic}");
}

#[test]
fn white_space_follows_odf() {
    check(
        "<text:p>  a \n\t  b <text:span> c</text:span><text:s text:c=\"3\"/>d<text:tab/>e<text:line-break/> f </text:p>",
        "paragraph\n  \"a b c d e\"\n  hardBreak\n  \"f\"",
    );
    // In code the spaces count.
    check(
        r#"<text:p text:style-name="PCode">if x:<text:line-break/><text:s text:c="4"/>y  =  1</text:p><text:p text:style-name="PCode"/><text:p text:style-name="PCode">z<text:s/></text:p>"#,
        "codeBlock\n  \"if x:\\n    y = 1\\n\\nz \"",
    );
}

#[test]
fn quotations_and_code_come_from_the_style_names() {
    check(
        r#"<text:p text:style-name="PQuote">one</text:p><text:p text:style-name="Quotations">two</text:p>
           <text:p text:style-name="PCode">code</text:p>"#,
        "blockquote\n  paragraph\n    \"one\"\n  paragraph\n    \"two\"\ncodeBlock\n  \"code\"",
    );
}

#[test]
fn links_and_bookmarks() {
    let imported = read(
        r##"<text:p><text:a xlink:href="https://e.org/?a&amp;b"><text:span text:style-name="U">web</text:span></text:a>
           <text:a xlink:href="#part|outline">inside</text:a> <text:a xlink:href="javascript:alert(1)">bad</text:a>
           <text:bookmark-start text:name="x"/>mark<text:bookmark-end text:name="x"/></text:p>"##,
    );
    assert_eq!(body(&imported), "paragraph\n  \"web\" {link(https://e.org/?a&b)}\n  \" inside bad mark\"");
    assert_eq!(imported.warnings, [Warning::LinksRemoved(1)]);
}

#[test]
fn bulleted_numbered_and_nested_lists() {
    check(
        r#"<text:list text:style-name="Bul"><text:list-item><text:p>a</text:p><text:list><text:list-item><text:p>a1</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>b</text:p></text:list-item></text:list>
           <text:list text:style-name="Num"><text:list-item><text:p>one</text:p><text:p>still one</text:p><text:list><text:list-item><text:p>letter</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>two</text:p><text:list><text:list-item><text:p>again a</text:p></text:list-item></text:list></text:list-item></text:list>"#,
        r#"
bulletList
  listItem
    paragraph
      "a"
    bulletList
      listItem
        paragraph
          "a1"
  listItem
    paragraph
      "b"
orderedList
  listItem
    paragraph
      "one"
    paragraph
      "still one"
    orderedList type="a"
      listItem
        paragraph
          "letter"
  listItem
    paragraph
      "two"
    orderedList type="a"
      listItem
        paragraph
          "again a"
"#,
    );
}

#[test]
fn a_list_goes_on_from_another_and_can_start_from_a_number() {
    let item = |t: &str| format!("<text:list-item><text:p>{t}</text:p></text:list-item>");
    let list = |attrs: &str, items: &str| format!(r#"<text:list text:style-name="Num" {attrs}>{items}</text:list>"#);
    let xml = [
        list(r#"xml:id="l1""#, &(item("a") + &item("b"))),
        "<text:p>x</text:p>".to_owned(),
        list(r#"text:continue-numbering="true""#, &item("c")),
        list("", &item("new")),
        list(r#"text:continue-list="l1""#, &item("d")),
        list("", r#"<text:list-item text:start-value="7"><text:p>seven</text:p></text:list-item>"#),
    ]
    .concat();
    let imported = read(&xml);
    let lists: Vec<(Option<&Value>, String)> = imported
        .document
        .content
        .iter()
        .filter(|n| n.kind.name() == "orderedList")
        .map(|n| (n.attrs.get("start"), all_text(n)))
        .collect();
    let starts: Vec<(f64, &str)> = lists
        .iter()
        .map(|(start, text)| match start {
            Some(Value::Number(n)) => (*n, text.trim()),
            _ => (0.0, text.trim()),
        })
        .collect();
    // `c` goes on from the list before it of the same style, `d` from the list that it names, which is the
    // same one.
    assert_eq!(starts, [(1.0, "a b"), (3.0, "c"), (1.0, "new"), (4.0, "d"), (7.0, "seven")]);
}

#[test]
fn a_list_that_starts_deep_and_one_that_only_holds_a_deeper_one() {
    check(
        r#"<text:list text:style-name="Bul"><text:list-item><text:list><text:list-item><text:p>deep</text:p></text:list-item></text:list></text:list-item></text:list>"#,
        "bulletList\n  listItem\n    paragraph\n    bulletList\n      listItem\n        paragraph\n          \"deep\"",
    );
    check(
        r#"<text:list text:style-name="Bul"><text:list-item><text:p>a</text:p></text:list-item><text:list-item><text:list><text:list-item><text:p>under a</text:p></text:list-item></text:list></text:list-item></text:list>"#,
        "bulletList\n  listItem\n    paragraph\n      \"a\"\n    bulletList\n      listItem\n        paragraph\n          \"under a\"",
    );
}

#[test]
fn an_empty_item_ends_the_list_and_a_list_header_is_not_an_item() {
    check(
        r#"<text:list text:style-name="Num"><text:list-header><text:p>head</text:p></text:list-header><text:list-item><text:p>a</text:p></text:list-item><text:list-item><text:p/></text:list-item><text:list-item><text:p>b</text:p></text:list-item></text:list>"#,
        "paragraph\n  \"head\"\norderedList\n  listItem\n    paragraph\n      \"a\"\norderedList start=2\n  listItem\n    paragraph\n      \"b\"",
    );
}

#[test]
fn numbered_headings_keep_their_number_in_the_text() {
    let outline_style = r#"<office:styles><text:outline-style style:name="Outline"><text:outline-level-style text:level="1" style:num-format="1"/><text:outline-level-style text:level="2" style:num-format="1" text:display-levels="2" style:num-suffix="."/></text:outline-style></office:styles>"#;
    let styles = format!("<office:document-styles {NAMESPACES}>{outline_style}</office:document-styles>");
    let xml = content(
        r#"<text:h text:outline-level="1">A</text:h><text:h text:outline-level="2">B</text:h><text:h text:outline-level="2" text:is-list-header="true">C</text:h><text:h text:outline-level="2">D</text:h><text:h text:outline-level="1">E</text:h><text:h text:outline-level="2" text:start-value="5">F</text:h>"#,
    );
    let imported = read_bytes(&package(&[("content.xml", xml.as_bytes()), ("styles.xml", styles.as_bytes())]));
    let headings: Vec<String> = imported.document.content.iter().map(|n| all_text(n).trim().to_owned()).collect();
    assert_eq!(headings, ["1 A", "1.1. B", "C", "1.2. D", "2 E", "2.5. F"]);
    // A heading in a list takes the number of the list.
    check(
        r#"<text:list text:style-name="Num"><text:list-item><text:h text:outline-level="1">In a list</text:h></text:list-item><text:list-item><text:p>item</text:p></text:list-item></text:list>"#,
        "heading level=1\n  \"1. In a list\"\norderedList start=2\n  listItem\n    paragraph\n      \"item\"",
    );
}

#[test]
fn tables_with_merged_and_repeated_cells_and_a_header() {
    let cell = |attrs: &str, t: &str| format!("<table:table-cell {attrs}><text:p>{t}</text:p></table:table-cell>");
    let row = |cells: String| format!("<table:table-row>{cells}</table:table-row>");
    let covered = "<table:covered-table-cell/>";
    let xml = format!(
        r#"<table:table><table:table-column table:number-columns-repeated="3"/><table:table-header-rows>{}</table:table-header-rows>{}{}<table:table-row table:number-rows-repeated="2">{}</table:table-row></table:table>"#,
        row(cell("", "a") + &cell(r#"table:number-columns-spanned="2""#, "wide") + covered),
        row(cell(r#"table:number-rows-spanned="2""#, "tall") + &cell("", "b") + &cell("", "c")),
        row(covered.to_owned() + &cell("", "d") + &cell("", "e")),
        r#"<table:table-cell table:number-columns-repeated="3"><text:p>r</text:p></table:table-cell>"#,
    );
    let repeated = "  tableRow\n    tableCell\n      paragraph\n        \"r\"\n    tableCell\n      paragraph\n        \"r\"\n    tableCell\n      paragraph\n        \"r\"";
    check(
        &xml,
        &format!(
            r#"
table
  tableRow
    tableHeader
      paragraph
        "a"
    tableHeader colspan=2
      paragraph
        "wide"
  tableRow
    tableCell rowspan=2
      paragraph
        "tall"
    tableCell
      paragraph
        "b"
    tableCell
      paragraph
        "c"
  tableRow
    tableCell
      paragraph
        "d"
    tableCell
      paragraph
        "e"
{repeated}
{repeated}
"#
        ),
    );
}

#[test]
fn a_table_without_a_header_takes_the_first_row_and_cells_hold_blocks() {
    check(
        r#"<table:table><table:table-row><table:table-cell><text:p text:style-name="PBold">H</text:p></table:table-cell></table:table-row><table:table-row><table:table-cell><text:list text:style-name="Bul"><text:list-item><text:p>in a cell</text:p></text:list-item></text:list><table:table><table:table-row><table:table-cell><text:p>nested</text:p></table:table-cell></table:table-row></table:table></table:table-cell></table:table-row></table:table>"#,
        r#"
table
  tableRow
    tableHeader
      paragraph
        "H"
  tableRow
    tableCell
      bulletList
        listItem
          paragraph
            "in a cell"
      table
        tableRow
          tableHeader
            paragraph
              "nested"
"#,
    );
}

#[test]
fn footnotes_and_endnotes() {
    check(
        r#"<text:p>One<text:note text:note-class="footnote"><text:note-citation>1</text:note-citation><text:note-body><text:p>First <text:span text:style-name="I">note</text:span>.</text:p><text:p>second line</text:p></text:note-body></text:note> and two<text:note text:note-class="endnote"><text:note-citation>i</text:note-citation><text:note-body><text:p>Second</text:p></text:note-body></text:note>.</text:p><text:p>Next</text:p>"#,
        r#"
paragraph
  "One"
  footnoteRef id="fn-loaded-1" index=1
  " and two"
  footnoteRef id="fn-loaded-2" index=2
  "."
paragraph
  "Next"
footnoteContent id="fn-loaded-1" index=1
  "First "
  "note" {italic}
  "."
  hardBreak
  "second line"
footnoteContent id="fn-loaded-2" index=2
  "Second"
"#,
    );
}

fn frame(inner: &str) -> String {
    format!("<draw:frame>{inner}</draw:frame>")
}

#[test]
fn pictures_from_the_package_and_from_the_xml() {
    let linked = frame(r#"<draw:image xlink:href="Pictures/a.png"/><svg:title>Alt</svg:title><svg:desc>Long</svg:desc>"#);
    let described = frame(r#"<draw:image xlink:href="./Pictures/a.png"/><svg:desc>Desc</svg:desc>"#);
    let inline = frame(&format!("<draw:image><office:binary-data>\n {PNG_BASE64}\n</office:binary-data></draw:image>"));
    // An SVG with its PNG after it.
    let fallback = frame(r#"<draw:image xlink:href="Pictures/b.svg"/><draw:image xlink:href="Pictures/a.png"/>"#);
    let xml = format!("<text:p>before {linked} after</text:p><text:p>{described}</text:p>{inline}<text:p>{fallback}</text:p>");
    let imported = read_bytes(&file(&xml, &[("Pictures/a.png", PNG), ("Pictures/b.svg", b"<svg/>")]));
    assert_eq!(
        body(&imported),
        r#"paragraph
  "before"
image src="assets/img001.png" alt="Alt"
paragraph
  "after"
image src="assets/img001.png" alt="Desc"
image src="assets/img002.png" alt=""
image src="assets/img001.png" alt="""#
    );
    // A picture that the file shows again is one file.
    assert_eq!(imported.images.len(), 2);
    assert_eq!(imported.images[1].data, PNG);
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn a_linked_picture_anchored_to_the_page_is_read() {
    let xml = format!(r#"<draw:a xlink:href="https://e.org">{}</draw:a>"#, frame(r#"<draw:image xlink:href="Pictures/a.png"/>"#));
    let imported = read_bytes(&file(&xml, &[("Pictures/a.png", PNG)]));
    assert_eq!(body(&imported), "image src=\"assets/img001.png\" alt=\"\"");
}

#[test]
fn pictures_that_cannot_be_kept_are_counted() {
    let xml: String = [
        r#"xlink:href="Pictures/b.svg""#,
        r#"xlink:href="https://e.org/x.png""#,
        r#"xlink:href="../../etc/passwd""#,
        r#"xlink:href="/etc/passwd""#,
    ]
    .map(|href| format!("<text:p>t{}</text:p>", frame(&format!("<draw:image {href}/>"))))
    .concat();
    let imported = read_bytes(&file(&xml, &[("Pictures/b.svg", b"<svg/>"), ("../../etc/passwd", PNG)]));
    assert!(imported.images.is_empty());
    assert_eq!(imported.warnings, [Warning::PicturesLeftOut(4)]);
}

#[test]
fn text_boxes_shapes_and_sections() {
    check(
        &format!(
            r#"<text:section text:name="s"><text:p>in a section{}</text:p></text:section><draw:g><draw:custom-shape><text:p>in a shape</text:p></draw:custom-shape></draw:g><text:p>end</text:p>"#,
            frame("<draw:text-box><text:p>in a box</text:p></draw:text-box>")
        ),
        "paragraph\n  \"in a section\"\nparagraph\n  \"in a box\"\nparagraph\n  \"in a shape\"\nparagraph\n  \"end\"",
    );
}

#[test]
fn formulas_are_text_with_a_warning() {
    let math = |inner: &str| format!("<math:math><math:semantics><math:mrow><math:mi>E</math:mi><math:mo>=</math:mo><math:mi>m</math:mi></math:mrow>{inner}</math:semantics></math:math>");
    let annotated = math(r#"<math:annotation math:encoding="StarMath 5.0">E = m</math:annotation>"#)
        .replacen("<math:math>", r#"<math:math xmlns:math="http://www.w3.org/1998/Math/MathML">"#, 1);
    let object = frame(r#"<draw:object xlink:href="./Object 1"/><draw:image xlink:href="./ObjectReplacements/Object 1"/>"#);
    let inline = frame(&format!("<draw:object>{}</draw:object>", math("")));
    let imported = read_bytes(&file(
        &format!("<text:p>a {object} b {inline}</text:p>"),
        &[("Object 1/content.xml", annotated.as_bytes()), ("ObjectReplacements/Object 1", b"VCLMTF")],
    ));
    assert_eq!(body(&imported), "paragraph\n  \"a E = m b E=m\"");
    assert_eq!(imported.warnings, [Warning::EquationsAsText]);
}

#[test]
fn a_generated_table_of_contents_is_read_without_its_templates() {
    check(
        r##"<text:table-of-content><text:table-of-content-source><text:index-title-template>Template</text:index-title-template></text:table-of-content-source><text:index-body><text:index-title><text:p>Contents</text:p></text:index-title><text:p><text:a xlink:href="#a|outline">Chapter<text:tab/>1</text:a></text:p></text:index-body></text:table-of-content>"##,
        "paragraph\n  \"Contents\"\nparagraph\n  \"Chapter 1\"",
    );
}

// What must not be read.

#[test]
fn comments_deleted_hidden_text_and_index_marks_are_left_out() {
    check(
        r#"<text:tracked-changes><text:changed-region><text:deletion><text:p>deleted</text:p></text:deletion></text:changed-region></text:tracked-changes>
           <text:sequence-decls><text:sequence-decl text:name="x"/></text:sequence-decls>
           <office:forms><text:p>form</text:p></office:forms>
           <text:p>one<office:annotation><text:p>comment</text:p></office:annotation><office:annotation-end/> <text:change text:change-id="c"/>two<text:span text:style-name="Hidden"> hidden<text:note><text:note-body><text:p>hidden note</text:p></text:note-body></text:note><draw:frame><draw:image xlink:href="x"/></draw:frame></text:span><text:hidden-text text:string-value="s">secret</text:hidden-text><text:span text:display="none">no</text:span><text:alphabetical-index-mark text:string-value="entry"/><text:toc-mark text:string-value="t"/></text:p>
           <text:p text:style-name="Standard"><text:hidden-paragraph text:is-hidden="true"/>hidden paragraph</text:p>
           <text:section text:display="none"><text:p>hidden section</text:p></text:section>
           <text:section text:display="condition" text:is-hidden="true"><text:p>hidden by a condition</text:p></text:section>
           <text:list text:style-name="Num"><text:list-item><text:h text:display="none">hidden heading</text:h></text:list-item></text:list>"#,
        "paragraph\n  \"one two\"",
    );
}

#[test]
fn headers_and_footers_are_not_read() {
    let master = r#"<office:master-styles><style:master-page style:name="Standard"><style:header><text:p>header</text:p></style:header><style:footer><text:p>footer</text:p></style:footer></style:master-page></office:master-styles>"#;
    let styles = format!("<office:document-styles {NAMESPACES}>{master}</office:document-styles>");
    let xml = content("<text:p>body</text:p>");
    let imported = read_bytes(&package(&[("content.xml", xml.as_bytes()), ("styles.xml", styles.as_bytes())]));
    assert_eq!(body(&imported), "paragraph\n  \"body\"");
}

// Hostile files.

fn refused(bytes: &[u8]) -> Error {
    odt::read(bytes, "assets").unwrap_err()
}

#[test]
fn files_of_other_formats_and_protected_files_are_refused() {
    let wrong = Error::WrongFormat("ODT");
    assert_eq!(refused(b""), wrong);
    assert_eq!(refused(b"{\\rtf1 x}"), wrong);
    // A DOCX.
    assert_eq!(refused(&package(&[("word/document.xml", b"<w:document/>"), ("[Content_Types].xml", b"<Types/>")])), wrong);
    // An ODS.
    let sheet = format!("<office:document-content {NAMESPACES}><office:body><office:spreadsheet/></office:body></office:document-content>");
    assert_eq!(refused(&package(&[("content.xml", sheet.as_bytes())])), wrong);
    assert_eq!(refused(&package(&[("content.xml", b"<html/>")])), wrong);
    let manifest = br#"<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0"><manifest:file-entry manifest:full-path="content.xml"><manifest:encryption-data/></manifest:file-entry></manifest:manifest>"#;
    assert_eq!(refused(&package(&[("META-INF/manifest.xml", manifest), ("content.xml", b"\x01\x02")])), Error::Encrypted);
}

#[test]
fn a_broken_file_gives_what_can_be_read_or_an_error() {
    let whole = content("<text:p>first</text:p><text:p>second</text:p>");
    let cut = &whole[..whole.find("second").unwrap() + 3];
    let imported = read_bytes(&package(&[("content.xml", cut.as_bytes())]));
    assert_eq!(body(&imported), "paragraph\n  \"first\"\nparagraph\n  \"sec\"");
    assert_eq!(imported.warnings, [Warning::Damaged]);
    // Cut before the body.
    assert_eq!(refused(&package(&[("content.xml", &whole.as_bytes()[..200])])), Error::Damaged("ODT"));
    // A package cut short has lost its directory.
    let bytes = odt::write(&from_json(r#"{"type":"doc","content":[{"type":"paragraph"}]}"#).unwrap(), &options()).unwrap();
    assert_eq!(refused(&bytes[..bytes.len() / 2]), Error::Damaged("ODT"));
    // Broken styles do not take the text with them.
    let xml = content("<text:p>text</text:p>");
    let imported = read_bytes(&package(&[("content.xml", xml.as_bytes()), ("styles.xml", b"<a><b")]));
    assert_eq!(body(&imported), "paragraph\n  \"text\"");
    assert_eq!(imported.warnings, [Warning::Damaged]);
    // A picture that the file names and does not have.
    let imported = read(&format!("<text:p>a{}</text:p>", frame(r#"<draw:image xlink:href="Pictures/none.png"/>"#)));
    assert_eq!(imported.warnings, [Warning::Damaged, Warning::PicturesLeftOut(1)]);
}

#[test]
fn entities_of_a_dtd_are_not_expanded() {
    let xml = content("<text:p>a &amp; b &big; c &#233;</text:p>")
        .replacen("?>", "?><!DOCTYPE x [<!ENTITY big \"aaaaaaaaaa\"><!ENTITY x SYSTEM \"file:///etc/passwd\">]>", 1);
    let imported = read_bytes(&package(&[("content.xml", xml.as_bytes())]));
    assert_eq!(body(&imported), "paragraph\n  \"a & b c é\"");
    assert_eq!(imported.warnings, [Warning::Damaged]);
}

#[test]
fn utf16_parts_are_read() {
    let xml = content("<text:p>città 😀</text:p>");
    for big in [false, true] {
        let bytes: Vec<u8> = "\u{feff}"
            .encode_utf16()
            .chain(xml.encode_utf16())
            .flat_map(|u| if big { u.to_be_bytes() } else { u.to_le_bytes() })
            .collect();
        let imported = read_bytes(&package(&[("content.xml", &bytes)]));
        assert_eq!(body(&imported), "paragraph\n  \"città 😀\"");
    }
}

#[test]
fn thousands_of_entries_do_not_matter() {
    let xml = content("<text:p>text</text:p>");
    let names: Vec<String> = (0..20_000).map(|i| format!("Pictures/{i}")).collect();
    let mut parts: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), PNG)).collect();
    parts.push(("content.xml", xml.as_bytes()));
    let imported = read_bytes(&package(&parts));
    assert!(imported.images.is_empty());
}

#[test]
fn what_unpacks_to_too_much_is_cut() {
    // More than the limit of one part, in a few hundred kilobytes.
    let mut xml = content("<text:p>first</text:p><text:p>").into_bytes();
    xml.truncate(xml.len() - "</office:text></office:body></office:document-content>".len());
    xml.resize(xml.len() + (130 << 20), b'a');
    let bytes = package(&[("content.xml", &xml)]);
    assert!(bytes.len() < 1 << 20);
    let imported = read_bytes(&bytes);
    assert!(imported.warnings.contains(&Warning::Damaged));
    assert_eq!(all_text(&imported.document.content[0]).trim(), "first");
}

#[test]
fn huge_repetitions_and_spans_are_bounded() {
    let big = "4000000000";
    let cell = |attrs: &str| format!("<table:table-cell {attrs}><text:p>x</text:p></table:table-cell>");
    for xml in [
        format!(r#"<table:table><table:table-row table:number-rows-repeated="{big}">{}</table:table-row></table:table>"#, cell("")),
        format!(r#"<table:table><table:table-row>{}</table:table-row></table:table>"#, cell(&format!(r#"table:number-columns-repeated="{big}""#))),
        format!(r#"<table:table><table:table-row table:number-rows-repeated="{big}">{}</table:table-row></table:table>"#, cell(&format!(r#"table:number-columns-repeated="{big}""#))),
        format!(r#"<table:table><table:table-row>{}</table:table-row></table:table>"#, cell(&format!(r#"table:number-columns-spanned="{big}" table:number-rows-spanned="{big}""#))),
        format!(r#"<table:table><table:table-row><table:covered-table-cell table:number-columns-repeated="{big}"/>{}</table:table-row></table:table>"#, cell("")),
        format!(r#"<table:table><table:table-column table:number-columns-repeated="{big}"/><table:table-row>{}</table:table-row></table:table>"#, cell("")),
    ] {
        let imported = read(&xml);
        let cells: usize = imported.document.content[0].content.iter().map(|r| r.content.len()).sum();
        assert!((1..=200_000).contains(&cells), "{cells} cells from {xml}");
    }
    // A long cell is not copied many times.
    let long = "y".repeat(1 << 20);
    let imported = read(&format!(
        r#"<table:table><table:table-row table:number-rows-repeated="{big}"><table:table-cell><text:p>{long}</text:p></table:table-cell></table:table-row></table:table>"#
    ));
    assert!(imported.document.content[0].content.len() < 20);
    assert_eq!(imported.warnings, [Warning::Damaged]);
    // `text:c`, start values and levels out of range.
    let imported = read(&format!(
        r#"<text:p text:style-name="PCode">a<text:s text:c="{big}"/>b</text:p><text:list text:style-name="Num"><text:list-item text:start-value="99999999999999999999"><text:p>n</text:p></text:list-item><text:list-item text:start-value="{big}"><text:p>m</text:p></text:list-item><text:list-item><text:p>o</text:p></text:list-item></text:list><text:h text:outline-level="{big}">h</text:h>"#
    ));
    assert!(all_text(&imported.document).len() < 2000);
    let spaces = "<text:s text:c=\"1000\"/>".repeat(5000);
    let imported = read(&format!(r#"<text:p text:style-name="PCode">a{spaces}b</text:p>"#));
    assert!(all_text(&imported.document).len() < (1 << 20) + 10_000);
}

/// Neither reading nor dropping what comes out takes much stack: the test runs on less than a thread has,
/// and Windows has less again.
#[test]
fn deeply_nested_elements_are_read_without_exhausting_the_stack() {
    let shapes: [(&str, &str); 8] = [
        ("<text:list><text:list-item><text:p>l</text:p>", "</text:list-item></text:list>"),
        ("<text:list><text:list-item>", "</text:list-item></text:list>"),
        ("<table:table><table:table-row><table:table-cell>", "</table:table-cell></table:table-row></table:table>"),
        ("<text:section>", "</text:section>"),
        ("<text:p><draw:frame><draw:text-box>", "</draw:text-box></draw:frame></text:p>"),
        ("<text:p><text:span><text:a xlink:href=\"https://e.org\">", "</text:a></text:span></text:p>"),
        ("<draw:g>", "</draw:g>"),
        ("<text:unknown>", "</text:unknown>"),
    ];
    for (open, close) in shapes {
        for times in [100, 170, 260, 510, 20_000] {
            // Spans and links are inside one paragraph.
            let inline = open.starts_with("<text:p><text:span");
            let (open_at, close_at) = if inline { (&open[8..], &close[..close.len() - 9]) } else { (open, close) };
            let mut xml = format!("{}<text:p>bottom</text:p>{}", open_at.repeat(times), close_at.repeat(times));
            if open.starts_with("<draw:g>") {
                xml = format!("{}<draw:rect><text:p>bottom</text:p></draw:rect>{}", open.repeat(times), close.repeat(times));
            }
            if inline {
                xml = format!("<text:p>{}bottom{}</text:p>", open_at.repeat(times), close_at.repeat(times));
            }
            let bytes = file(&xml, &[]);
            let reading = std::thread::Builder::new().stack_size(1536 << 10).spawn(move || {
                let imported = odt::read(&bytes, "assets").unwrap();
                validate(&imported.document).unwrap();
                all_text(&imported.document)
                // The document is dropped here, on the same stack.
            });
            assert!(reading.unwrap().join().unwrap().contains("bottom"), "{open} x{times}");
        }
    }
}

// What the writer writes is read again.

fn options() -> ExportOptions {
    let image = ExportImage { data: PNG.to_vec(), kind: ImageType::Png, width: 40, height: 20 };
    ExportOptions {
        images: HashMap::from([("rosso.png".to_owned(), image)]),
        created: "2026-12-21T10:30:00".to_owned(),
        ..ExportOptions::default()
    }
}

/// The words of the text nodes, without what the file format cannot say again.
fn written_words(node: &Node, out: &mut Vec<String>) {
    if let Some(text) = &node.text {
        out.extend(text.split_whitespace().map(str::to_owned));
    }
    node.content.iter().for_each(|c| written_words(c, out));
}

#[test]
fn the_documents_of_the_golden_corpus_are_read_again_with_all_their_text() {
    let mut count = 0;
    for folder in fs::read_dir(root().join("tests/golden")).unwrap() {
        let folder = folder.unwrap().path();
        let settled = folder.join("attesi/doc-assestato.json");
        let source = if settled.exists() { settled } else { folder.join("attesi/doc.json") };
        let Ok(json) = fs::read_to_string(source) else { continue };
        let document = from_json(&json).unwrap();
        let imported = read_bytes(&odt::write(&document, &options()).unwrap());
        let mut read = Vec::new();
        written_words(&imported.document, &mut read);
        let read = read.concat();
        let mut words = Vec::new();
        written_words(&document, &mut words);
        for word in words {
            assert!(read.contains(&word), "{}: {word:?} is lost", folder.display());
        }
        count += 1;
    }
    assert!(count >= 12, "{count}");
}

#[test]
fn a_picture_in_a_note_is_not_a_file() {
    let imported = read(&format!(
        "<text:p>a<text:note><text:note-body><text:p>note{}</text:p></text:note-body></text:note></text:p>",
        frame(&format!("<draw:image><office:binary-data>{PNG_BASE64}</office:binary-data></draw:image>"))
    ));
    assert!(imported.images.is_empty());
    assert_eq!(imported.warnings, [Warning::NotePicturesLeftOut]);
}

#[test]
fn a_numbered_list_that_starts_with_a_deeper_one_still_starts_from_one() {
    check(
        r#"<text:list text:style-name="Num"><text:list-item><text:list><text:list-item><text:p>deep</text:p></text:list-item></text:list></text:list-item><text:list-item><text:p>one</text:p></text:list-item></text:list>"#,
        "bulletList\n  listItem\n    paragraph\n    orderedList type=\"a\"\n      listItem\n        paragraph\n          \"deep\"\n\
         orderedList\n  listItem\n    paragraph\n      \"one\"",
    );
}

/// Small files that asked for gigabytes, or for a time that grew with the square of their size.
#[test]
fn small_files_do_not_take_much_memory() {
    // A picture with a long description, in a cell that is repeated.
    let picture = frame(&format!(
        "<svg:title>{}</svg:title><draw:image><office:binary-data>{PNG_BASE64}</office:binary-data></draw:image>",
        "a".repeat(1 << 20)
    ));
    let imported = read(&format!(
        "<table:table><table:table-row><table:table-cell table:number-columns-repeated=\"1000\"><text:p>{picture}</text:p>\
         </table:table-cell></table:table-row></table:table>"
    ));
    assert!(to_json(&imported.document).len() < 32 << 20);
    assert_eq!(imported.warnings, [Warning::Damaged]);
    // One long formula, shown many times.
    let formula = format!("<math xmlns=\"http://www.w3.org/1998/Math/MathML\"><mi>{}</mi></math>", "x".repeat(1 << 20));
    let shown = frame(r#"<draw:object xlink:href="./Object 1"/>"#).repeat(2_000);
    let imported = read_bytes(&file(&format!("<text:p>{shown}</text:p>"), &[("Object 1/content.xml", formula.as_bytes())]));
    assert!(to_json(&imported.document).len() < 32 << 20);
    // More attributes than any file has.
    let attributes: String = (0..2_100_000).map(|i| format!("a{i}=\"\" ")).collect();
    let imported = read(&format!("<text:p>before</text:p><text:p {attributes}>after</text:p>"));
    assert_eq!(all_text(&imported.document).trim(), "before");
    assert_eq!(imported.warnings, [Warning::Damaged]);
}

/// The empty cells that make the rows of a table equal are counted over all the tables.
#[test]
fn many_tables_with_one_wide_row_do_not_take_much_memory() {
    let wide = r#"<table:table-row><table:table-cell table:number-columns-spanned="1000"/></table:table-row>"#;
    let short = "<table:table-row><table:table-cell/></table:table-row>".repeat(98);
    let columns = r#"<table:table-column table:number-columns-repeated="1000"/>"#;
    let table = format!("<table:table>{columns}{wide}{short}</table:table>");
    let document = read(&table.repeat(300)).document;
    let cells: usize = document.content.iter().flat_map(|table| &table.content).map(|row| row.content.len()).sum();
    assert!(cells < 140_000, "{cells} cells");
}

/// The address of a link is in every piece of its text: a long one over many pieces is not copied forever,
/// and one that is too long is not an address.
#[test]
fn a_long_address_is_not_copied_many_times() {
    let href = format!("https://e.org/{}", "a".repeat(15_000));
    let link = |href: &str, text: &str| format!(r#"<text:p><text:a xlink:href="{href}">{text}</text:a></text:p>"#);
    for text in ["a<text:line-break/>".repeat(5_000), "a\u{2028}".repeat(5_000)] {
        let imported = read(&link(&href, &text));
        assert!(to_json(&imported.document).len() < 24 << 20);
        assert_eq!(imported.warnings, [Warning::Damaged]);
    }
    assert_eq!(read(&link(&href.repeat(2), "a")).warnings, [Warning::LinksRemoved(1)]);
}

/// The XML parts are in memory together: they have one limit.
#[test]
fn many_elements_over_two_parts_are_cut() {
    let elements = "<text:p/>".repeat(600_000);
    let styles = content(&elements);
    let main = content(&(elements + "<text:p>a</text:p>"));
    let read = |parts: &[(&str, &[u8])]| read_bytes(&package(parts));
    let alone = read(&[("content.xml", main.as_bytes())]);
    let both = read(&[("content.xml", main.as_bytes()), ("styles.xml", styles.as_bytes())]);
    assert_eq!(alone.warnings, []);
    assert_eq!(both.warnings, [Warning::Damaged]);
    assert_eq!(both.document, alone.document);
}
