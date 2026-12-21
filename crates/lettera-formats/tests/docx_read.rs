//! Reading DOCX files. The expected documents are written from what the XML says (and what Word shows), as
//! outlines: one line for a node, indented under its parent, with the attributes that are not the schema's
//! defaults and, for text, its marks.
//!
//! The file of the golden corpus (`da-docx`, written by LibreOffice) and one written by TextEdit
//! (`tests/data/docx/textedit.docx`, from `textutil -convert docx scripts/golden/office/lettera-di-prova.html`,
//! which has neither lists, tables nor links of its own) have their expected outline in `tests/data/docx/`.

#![allow(clippy::unwrap_used)]

mod common;
mod package;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use common::{body, outline, root};
use lettera_formats::export::{ExportImage, ExportOptions, ImageType};
use lettera_formats::import::{Error, Imported, Warning};
use lettera_formats::{docx, odt};
use lettera_model::{from_json, to_json, validate, Node};
use package::{package, PNG};

fn data(name: &str) -> Vec<u8> {
    fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/docx").join(name)).unwrap()
}

fn expected(name: &str) -> String {
    String::from_utf8(data(name)).unwrap().trim_end().to_owned()
}

fn read_bytes(bytes: &[u8]) -> Imported {
    let imported = docx::read(bytes, "assets").unwrap();
    validate(&imported.document).unwrap();
    imported
}

const NAMESPACES: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:wp="http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing" xmlns:pic="http://schemas.openxmlformats.org/drawingml/2006/picture" xmlns:wps="http://schemas.microsoft.com/office/word/2010/wordprocessingShape" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006" xmlns:v="urn:schemas-microsoft-com:vml" xmlns:o="urn:schemas-microsoft-com:office:office" xmlns:m="http://schemas.openxmlformats.org/officeDocument/2006/math""#;

const STYLES: &str = r#"<w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val="24"/></w:rPr></w:rPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style>
<w:style w:type="paragraph" w:styleId="Base"><w:name w:val="Heading"/><w:basedOn w:val="Normal"/><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="H2"><w:name w:val="heading 2"/><w:basedOn w:val="Base"/><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/></w:style>
<w:style w:type="paragraph" w:styleId="Level3"><w:name w:val="Mine"/><w:pPr><w:outlineLvl w:val="2"/></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/></w:style>
<w:style w:type="paragraph" w:styleId="Code"><w:name w:val="HTML Preformatted"/></w:style>
<w:style w:type="paragraph" w:styleId="Bold"><w:name w:val="All bold"/><w:rPr><w:b/><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Hidden"><w:name w:val="Hidden"/><w:rPr><w:vanish/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Loop1"><w:basedOn w:val="Loop2"/><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Loop2"><w:basedOn w:val="Loop1"/><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Listed"><w:name w:val="List Bullet"/><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Numbered1"><w:name w:val="heading 1"/><w:pPr><w:numPr><w:numId w:val="4"/></w:numPr></w:pPr></w:style>
<w:style w:type="paragraph" w:styleId="Numbered2"><w:name w:val="heading 2"/><w:pPr><w:numPr><w:numId w:val="4"/></w:numPr></w:pPr></w:style>
<w:style w:type="character" w:styleId="Strong"><w:name w:val="Strong"/><w:rPr><w:b/></w:rPr></w:style>
<w:style w:type="numbering" w:styleId="ListStyle"><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr></w:style>"#;

fn level(index: usize, format: &str, text: &str, more: &str) -> String {
    format!(r#"<w:lvl w:ilvl="{index}"><w:start w:val="1"/><w:numFmt w:val="{format}"/><w:lvlText w:val="{text}"/>{more}</w:lvl>"#)
}

/// 1: bullets; 2: `1.` then `a)`; 3: a definition that points to the list style of 2; 4: the numbers of the
/// headings; 5: the same definition as 2, started again from 5.
fn numbering() -> String {
    let abstract_num = |id: usize, inside: String| format!(r#"<w:abstractNum w:abstractNumId="{id}">{inside}</w:abstractNum>"#);
    let num = |id: usize, of: usize, more: &str| format!(r#"<w:num w:numId="{id}"><w:abstractNumId w:val="{of}"/>{more}</w:num>"#);
    [
        abstract_num(0, level(0, "bullet", "•", "") + &level(1, "bullet", "◦", "")),
        abstract_num(1, level(0, "decimal", "%1.", "") + &level(1, "lowerLetter", "%2)", "")),
        abstract_num(2, r#"<w:numStyleLink w:val="ListStyle"/>"#.to_owned()),
        abstract_num(
            3,
            level(0, "decimal", "%1", r#"<w:pStyle w:val="Numbered1"/>"#)
                + &level(1, "decimal", "%1.%2.", r#"<w:pStyle w:val="Numbered2"/>"#),
        ),
        num(1, 0, ""),
        num(2, 1, ""),
        num(3, 2, ""),
        num(4, 3, ""),
        num(5, 1, r#"<w:lvlOverride w:ilvl="0"><w:startOverride w:val="5"/></w:lvlOverride>"#),
        num(6, 1, &format!(r#"<w:lvlOverride w:ilvl="0">{}</w:lvlOverride>"#, level(0, "upperRoman", "%1.", ""))),
    ]
    .concat()
}

fn part(root: &str, inside: &str) -> String {
    format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><w:{root} {NAMESPACES}>{inside}</w:{root}>")
}

fn document(body: &str) -> String {
    part("document", &format!("<w:body>{body}</w:body>"))
}

const RELATIONSHIPS: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships/";

fn relationships(entries: &[(&str, &str, &str)]) -> String {
    let entries: String = entries
        .iter()
        .map(|(id, kind, target)| {
            let mode = if target.contains(':') { " TargetMode=\"External\"" } else { "" };
            format!(r#"<Relationship Id="{id}" Type="{RELATIONSHIPS}{kind}" Target="{target}"{mode}/>"#)
        })
        .collect();
    format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{entries}</Relationships>"#)
}

/// A file with the styles and lists of the tests, this body and these other parts.
fn file(body: &str, more: &[(&str, &[u8])]) -> Vec<u8> {
    let (document, styles) = (document(body), part("styles", STYLES));
    let numbering = part("numbering", &numbering());
    let mut parts: Vec<(&str, &[u8])> = vec![
        ("word/document.xml", document.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
    ];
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

/// A paragraph with properties and runs.
fn p(properties: &str, inside: &str) -> String {
    format!("<w:p><w:pPr>{properties}</w:pPr>{inside}</w:p>")
}

fn t(text: &str) -> String {
    format!(r#"<w:r><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn run(properties: &str, text: &str) -> String {
    format!(r#"<w:r><w:rPr>{properties}</w:rPr><w:t xml:space="preserve">{text}</w:t></w:r>"#)
}

fn para(text: &str) -> String {
    p("", &t(text))
}

fn styled(style: &str, text: &str) -> String {
    p(&format!(r#"<w:pStyle w:val="{style}"/>"#), &t(text))
}

fn item(list: usize, level: usize, text: &str) -> String {
    p(&format!(r#"<w:numPr><w:ilvl w:val="{level}"/><w:numId w:val="{list}"/></w:numPr>"#), &t(text))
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
    let imported = read_bytes(&fs::read(root().join("tests/golden/da-docx/sorgente.docx")).unwrap());
    assert_eq!(outline(&imported.document), expected("libreoffice.expected.txt"));
    assert_eq!(imported.images.len(), 1);
    assert_eq!(imported.images[0].name, "img001.png");
    assert!(imported.images[0].data.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn textedit_file_without_styles() {
    let imported = read_bytes(&data("textedit.docx"));
    assert_eq!(outline(&imported.document), expected("textedit.expected.txt"));
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

// What is read.

#[test]
fn headings_from_the_outline_level_and_from_the_names_of_the_styles() {
    check(
        &[
            styled("H2", "Two"),
            styled("Title", "Title"),
            styled("Level3", "Three"),
            p(r#"<w:outlineLvl w:val="0"/><w:jc w:val="center"/>"#, &t("Direct")),
            p(r#"<w:pStyle w:val="H2"/><w:outlineLvl w:val="9"/>"#, &t("off")),
            p(r#"<w:pStyle w:val="H2"/>"#, &(t("a ") + &run("<w:i/>", "b"))),
            styled("Unknown", "plain"),
        ]
        .concat(),
        r#"
heading level=2
  "Two"
heading level=1
  "Title"
heading level=3
  "Three"
heading textAlign="center" level=1
  "Direct"
paragraph
  "off" {bold}
heading level=2
  "a "
  "b" {italic}
paragraph
  "plain"
"#,
    );
}

#[test]
fn the_character_formatting_the_switches_and_the_alignment() {
    let formats = [
        ("<w:b/>", "b"),
        ("<w:i w:val=\"1\"/>", "i"),
        ("<w:u w:val=\"single\"/>", "u"),
        ("<w:strike/>", "s"),
        ("<w:dstrike/>", "d"),
        ("<w:vertAlign w:val=\"superscript\"/>", "p"),
        ("<w:position w:val=\"-4\"/>", "q"),
        ("<w:highlight w:val=\"yellow\"/>", "h"),
        ("<w:shd w:fill=\"FFFF00\"/>", "g"),
        ("<w:rStyle w:val=\"Strong\"/>", "c"),
        (
            "<w:b w:val=\"0\"/><w:i w:val=\"false\"/><w:strike w:val=\"off\"/><w:u w:val=\"none\"/>\
             <w:shd w:fill=\"FFFFFF\"/><w:highlight w:val=\"none\"/>",
            "n",
        ),
    ];
    let runs: String = formats.iter().map(|(f, text)| run(f, text)).collect();
    check(
        &(p("", &runs) + &p(r#"<w:jc w:val="end"/>"#, &t("right")) + &p(r#"<w:jc w:val="both"/>"#, &t("both"))),
        r#"
paragraph
  "b" {bold}
  "i" {italic}
  "u" {underline}
  "sd" {strike}
  "p" {superscript}
  "q" {subscript}
  "hg" {highlight}
  "c" {bold}
  "n"
paragraph textAlign="right"
  "right"
paragraph
  "both"
"#,
    );
}

#[test]
fn switches_of_the_styles_alternate_and_direct_formatting_counts_more() {
    let strong = r#"<w:rStyle w:val="Strong"/>"#;
    check(
        &p(
            r#"<w:pStyle w:val="Bold"/>"#,
            &(t("both ")
                + &run(strong, "neither")
                + &run(&format!("{strong}<w:b/>"), " direct")
                + &run("<w:i w:val=\"0\"/>", " up")),
        ),
        r#"
paragraph
  "both" {bold,italic}
  " neither " {italic}
  "direct" {bold,italic}
  " up" {bold}
"#,
    );
}

#[test]
fn styles_that_go_in_a_circle_do_not_hang() {
    check(&styled("Loop1", "x"), "paragraph\n  \"x\" {bold,italic}");
}

#[test]
fn tabs_breaks_hyphens_and_symbols() {
    check(
        &p(
            "",
            r#"<w:r><w:t>a</w:t><w:tab/><w:t>b</w:t><w:br/><w:t>c</w:t><w:br w:type="page"/><w:t>d</w:t><w:cr/><w:t>e</w:t><w:noBreakHyphen/><w:t>f</w:t><w:softHyphen/><w:t>g </w:t><w:sym w:font="Symbol" w:char="F061"/><w:sym w:font="Wingdings" w:char="F0FC"/></w:r>"#,
        ),
        "paragraph\n  \"a b\"\n  hardBreak\n  \"c\"\n  hardBreak\n  \"d\"\n  hardBreak\n  \"e-fg α✓\"",
    );
    let imported = read(&p("", &(t("x") + r#"<w:r><w:sym w:font="Wingdings" w:char="F021"/></w:r>"#)));
    assert_eq!(imported.warnings, [Warning::SymbolsLeftOut(1)]);
}

#[test]
fn a_file_with_more_than_one_body_is_read_whole() {
    let two = document(&(para("a") + "</w:body><w:body>" + &para("b")));
    let imported = read_bytes(&package(&[("word/document.xml", two.as_bytes())]));
    assert_eq!(all_text(&imported.document).split_whitespace().collect::<String>(), "ab");
}

#[test]
fn quotations_and_code_come_from_the_style_names() {
    check(
        &(styled("Quote", "one") + &styled("Quote", "two") + &styled("Code", "x = 1") + &p(r#"<w:pStyle w:val="Code"/>"#, "") + &styled("Code", "y")),
        "blockquote\n  paragraph\n    \"one\"\n  paragraph\n    \"two\"\ncodeBlock\n  \"x = 1\\n\\ny\"",
    );
}

#[test]
fn links_by_relationship_anchor_and_field() {
    let rels = relationships(&[
        ("rId1", "hyperlink", "https://e.org/?a&amp;b"),
        ("rId2", "hyperlink", "javascript:alert(1)"),
    ]);
    let complex = |instruction: &str, result: &str| {
        format!(
            r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve">{instruction}</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{result}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#
        )
    };
    let body_xml = [
        p("", &format!(r#"<w:hyperlink r:id="rId1">{}</w:hyperlink>{}"#, run("<w:u w:val=\"single\"/>", "web"), t(" "))),
        p("", &format!(r#"<w:hyperlink r:id="rId1" w:anchor="part">{}</w:hyperlink>"#, t("anchored"))),
        p("", &format!(r#"<w:hyperlink w:anchor="_Toc1">{}</w:hyperlink> <w:hyperlink r:id="rId2">{}</w:hyperlink>"#, t("inside "), t("bad"))),
        p("", &format!(r#"<w:fldSimple w:instr=" HYPERLINK &quot;https://s.org&quot; ">{}</w:fldSimple>"#, t("simple"))),
        p("", &(t("a ") + &complex(" HYPERLINK \"https://c.org\" ", &t("complex")) + &t(" z"))),
        p("", &complex(" PAGE ", &t("7"))),
    ]
    .concat();
    let imported = read_bytes(&file(&body_xml, &[("word/_rels/document.xml.rels", rels.as_bytes())]));
    assert_eq!(
        body(&imported),
        r#"paragraph
  "web" {link(https://e.org/?a&b)}
paragraph
  "anchored" {link(https://e.org/?a&b#part)}
paragraph
  "inside bad"
paragraph
  "simple" {link(https://s.org)}
paragraph
  "a "
  "complex" {link(https://c.org)}
  " z"
paragraph
  "7""#
    );
    assert_eq!(imported.warnings, [Warning::LinksRemoved(1)]);
}

#[test]
fn a_field_over_more_paragraphs_and_fields_inside_fields() {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let instruction = |text: &str| format!(r#"<w:r><w:instrText xml:space="preserve">{text}</w:instrText></w:r>"#);
    check(
        &[
            p("", &(mark("begin") + &instruction(r#"HYPERLINK "https://e.org""#) + &mark("separate") + &t("one"))),
            p("", &(t("two") + &mark("end") + &t(" out"))),
            // A field in the instruction of another: what it shows is instruction too.
            p("", &{
                let inner = mark("begin") + &instruction("PAGE") + &mark("separate") + &t("3") + &mark("end");
                mark("begin") + &instruction("IF ") + &inner + &mark("separate") + &t("yes") + &mark("end")
            }),
        ]
        .concat(),
        r#"
paragraph
  "one" {link(https://e.org)}
paragraph
  "two" {link(https://e.org)}
  " out"
paragraph
  "yes"
"#,
    );
}

#[test]
fn fields_that_are_never_closed_or_never_opened_hide_nothing() {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    check(
        &[
            p("", &(mark("end") + &mark("separate") + &t("a"))),
            p("", &(mark("begin") + &t("b"))),
            p("", &(mark("begin") + r#"<w:r><w:instrText>HYPERLINK "https://e.org"</w:instrText></w:r>"# + &mark("separate") + &t("c"))),
            para("d"),
        ]
        .concat(),
        "paragraph\n  \"a\"\nparagraph\n  \"b\"\nparagraph\n  \"c\"\nparagraph\n  \"d\"",
    );
}

#[test]
fn bulleted_numbered_and_nested_lists() {
    check(
        &[
            item(1, 0, "a"),
            item(1, 1, "a1"),
            item(1, 0, "b"),
            item(2, 0, "one"),
            item(2, 1, "letter"),
            item(2, 0, "two"),
            item(2, 1, "again a"),
        ]
        .concat(),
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
fn lists_of_the_style_taken_away_continued_started_again_and_overridden() {
    let text = |imported: &Imported| -> Vec<(String, String)> {
        imported
            .document
            .content
            .iter()
            .map(|n| {
                let start = n.attrs.get("start").map(|v| format!("{v:?}")).unwrap_or_default();
                (format!("{}{start}", n.kind.name()), all_text(n).trim().to_owned())
            })
            .collect()
    };
    let imported = read(
        &[
            styled("Listed", "of the style"),
            p(r#"<w:pStyle w:val="Listed"/><w:numPr><w:numId w:val="0"/></w:numPr>"#, &t("taken away")),
            item(2, 0, "a"),
            para("x"),
            item(2, 0, "b"),
            // The definition of 3 points to the list style, which names the list 2: it goes on from it.
            item(3, 0, "linked"),
            item(5, 0, "five"),
            item(5, 0, "six"),
            item(6, 0, "roman"),
        ]
        .concat(),
    );
    let lists = text(&imported);
    let expected = [
        ("bulletList", "of the style"),
        ("paragraph", "taken away"),
        ("orderedListNumber(1.0)", "a"),
        ("paragraph", "x"),
        ("orderedListNumber(2.0)", "b linked"),
        ("orderedListNumber(5.0)", "five six"),
        ("orderedListNumber(7.0)", "roman"),
    ];
    assert_eq!(lists, expected.map(|(a, b)| (a.to_owned(), b.to_owned())));
}

#[test]
fn numbered_headings_keep_their_number_in_the_text() {
    let imported = read(
        &[("1", "A"), ("2", "B"), ("2", "C"), ("1", "D"), ("2", "E")]
            .map(|(level, text)| styled(&format!("Numbered{level}"), text))
            .concat(),
    );
    let headings: Vec<String> = imported.document.content.iter().map(|n| all_text(n).trim().to_owned()).collect();
    assert_eq!(headings, ["1 A", "1.1. B", "1.2. C", "2 D", "2.1. E"]);
}

fn cell(properties: &str, content: &str) -> String {
    format!("<w:tc><w:tcPr>{properties}</w:tcPr>{content}</w:tc>")
}

fn row(properties: &str, cells: &[String]) -> String {
    format!("<w:tr><w:trPr>{properties}</w:trPr>{}</w:tr>", cells.concat())
}

#[test]
fn tables_with_merged_cells_a_header_and_empty_columns_at_the_start() {
    let c = |text: &str| cell("", &para(text));
    check(
        &format!(
            "<w:tbl>{}{}{}{}</w:tbl>",
            row("<w:tblHeader/>", &[c("a"), cell(r#"<w:gridSpan w:val="2"/>"#, &para("wide"))]),
            row("", &[cell(r#"<w:vMerge w:val="restart"/>"#, &para("tall")), c("b"), c("c")]),
            row("", &[cell("<w:vMerge/>", "<w:p/>"), c("d"), c("e")]),
            row(r#"<w:gridBefore w:val="1"/>"#, &[c("f"), c("g")]),
        ),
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
  tableRow
    tableCell
      paragraph
    tableCell
      paragraph
        "f"
    tableCell
      paragraph
        "g"
"#,
    );
}

#[test]
fn cells_hold_blocks_and_tables() {
    let inner = format!("<w:tbl>{}</w:tbl>", row("", &[cell("", &para("nested"))]));
    let header = p("", &run("<w:b/>", "H"));
    let content = item(1, 0, "in a cell") + &inner + "<w:p/>";
    check(
        &format!("<w:tbl>{}{}</w:tbl>", row("", &[cell("", &header)]), row("", &[cell("", &content)])),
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

fn notes_parts(kind: &str, notes: &[(&str, &str)]) -> String {
    let separator = format!(r#"<w:{kind} w:type="separator" w:id="0">{}</w:{kind}>"#, para("line"));
    let notes: String = notes.iter().map(|(id, inside)| format!(r#"<w:{kind} w:id="{id}">{inside}</w:{kind}>"#)).collect();
    part(&format!("{kind}s"), &(separator + &notes))
}

fn cite(kind: &str, id: &str) -> String {
    format!(r#"<w:r><w:{kind}Reference w:id="{id}"/></w:r>"#)
}

#[test]
fn footnotes_and_endnotes_with_their_own_links() {
    let first = p("", &(r#"<w:r><w:footnoteRef/></w:r>"#.to_owned() + &t(" First ") + &run("<w:i/>", "note") + &t(".")))
        + &p("", &format!(r#"<w:hyperlink r:id="rId1">{}</w:hyperlink>"#, t("second line")))
        // A note cannot have notes.
        + &p("", &cite("footnote", "1"));
    let footnotes = notes_parts("footnote", &[("1", &first)]);
    let endnotes = notes_parts("endnote", &[("1", &para("Second"))]);
    let note_rels = relationships(&[("rId1", "hyperlink", "https://n.org")]);
    let text = t("One")
        + &cite("footnote", "1")
        + &t(" and two")
        + &cite("endnote", "1")
        + &t(" again")
        + &cite("footnote", "1")
        + &cite("footnote", "0")
        + &t(".");
    let body_xml = p("", &text) + &para("Next");
    let imported = read_bytes(&file(
        &body_xml,
        &[
            ("word/footnotes.xml", footnotes.as_bytes()),
            ("word/endnotes.xml", endnotes.as_bytes()),
            ("word/_rels/footnotes.xml.rels", note_rels.as_bytes()),
        ],
    ));
    assert_eq!(
        body(&imported),
        r#"paragraph
  "One"
  footnoteRef id="fn-loaded-1" index=1
  " and two"
  footnoteRef id="fn-loaded-2" index=2
  " again"
  "1" {superscript}
  "."
paragraph
  "Next"
footnoteContent id="fn-loaded-1" index=1
  "First "
  "note" {italic}
  "."
  hardBreak
  "second line" {link(https://n.org)}
footnoteContent id="fn-loaded-2" index=2
  "Second""#
    );
    // The reference to the separator is to a note that is not there.
    assert_eq!(imported.warnings, [Warning::Damaged]);
}

fn drawing(description: &str, blip: &str) -> String {
    format!(
        r#"<w:r><w:drawing><wp:inline><wp:docPr id="1" name="x" {description}/><a:graphic><a:graphicData><pic:pic><pic:blipFill><a:blip {blip}/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"#
    )
}

#[test]
fn pictures_of_drawings_and_of_vml() {
    let rels = relationships(&[
        ("rId1", "image", "media/a.png"),
        ("rId2", "image", "/word/media/a.png"),
        ("rId3", "image", "media/b%20c.png"),
    ]);
    let vml = r#"<w:r><w:pict><v:shape alt="Shape"><v:imagedata r:id="rId3"/></v:shape></w:pict></w:r>"#;
    let body_xml = p("", &(t("before ") + &drawing(r#"title="Alt" descr="Long""#, r#"r:embed="rId1""#) + &t(" after")))
        + &p("", &drawing(r#"descr="Desc""#, r#"r:embed="rId2""#))
        + &p("", vml);
    let imported = read_bytes(&file(
        &body_xml,
        &[("word/_rels/document.xml.rels", rels.as_bytes()), ("word/media/a.png", PNG), ("word/media/b c.png", PNG)],
    ));
    assert_eq!(
        body(&imported),
        r#"paragraph
  "before"
image src="assets/img001.png" alt="Alt"
paragraph
  "after"
image src="assets/img001.png" alt="Desc"
image src="assets/img002.png" alt="Shape""#
    );
    assert_eq!(imported.images.len(), 2);
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn pictures_that_cannot_be_kept_are_counted() {
    let rels = relationships(&[
        ("rId1", "image", "media/a.svg"),
        ("rId2", "image", "https://e.org/x.png"),
        ("rId3", "image", "../../etc/passwd"),
    ]);
    let body_xml: String = ["rId1", "rId2", "rId3"].map(|id| p("", &(t("t") + &drawing("", &format!(r#"r:embed="{id}""#))))).concat();
    let imported = read_bytes(&file(
        &body_xml,
        &[("word/_rels/document.xml.rels", rels.as_bytes()), ("word/media/a.svg", b"<svg/>"), ("etc/passwd", PNG)],
    ));
    assert!(imported.images.is_empty());
    assert_eq!(imported.warnings, [Warning::PicturesLeftOut(3)]);
}

fn text_box(text: &str) -> String {
    format!("<w:txbxContent>{}</w:txbxContent>", para(text))
}

#[test]
fn only_one_version_of_alternate_content_and_text_boxes_after_their_paragraph() {
    let shape = format!(
        r#"<w:r><mc:AlternateContent><mc:Choice Requires="wps"><w:drawing><wp:anchor><wps:txbx>{}</wps:txbx></wp:anchor></w:drawing></mc:Choice><mc:Fallback><w:pict><v:textbox>{}</v:textbox></w:pict></mc:Fallback></mc:AlternateContent></w:r>"#,
        text_box("in a box"),
        text_box("in a box")
    );
    let emoji = format!(
        r#"<w:r><mc:AlternateContent><mc:Choice Requires="w16se"><w:t>choice</w:t></mc:Choice><mc:Fallback>{}</mc:Fallback></mc:AlternateContent></w:r>"#,
        "<w:t>😀</w:t>"
    );
    check(
        &(p("", &(t("anchor") + &shape + &emoji)) + &para("end")),
        "paragraph\n  \"anchor😀\"\nparagraph\n  \"in a box\"\nparagraph\n  \"end\"",
    );
}

#[test]
fn content_controls_custom_xml_smart_tags_and_insertions() {
    let wrapped = format!(
        "<w:sdt><w:sdtPr><w:alias w:val=\"no\"/></w:sdtPr><w:sdtContent>{}</w:sdtContent></w:sdt>\
         <w:customXml>{}</w:customXml>",
        para("one"),
        para("two")
    );
    let inline = format!(
        "<w:sdt><w:sdtContent>{}</w:sdtContent></w:sdt><w:smartTag>{}</w:smartTag><w:ins>{}</w:ins>\
         <w:moveTo>{}</w:moveTo>",
        t("a"),
        t("b"),
        t("c"),
        t("d")
    );
    check(&(wrapped + &p("", &inline)), "paragraph\n  \"one\"\nparagraph\n  \"two\"\nparagraph\n  \"abcd\"");
}

#[test]
fn formulas_are_text_with_a_warning() {
    let math = "<m:oMath><m:r><m:t>E=</m:t></m:r><w:del><m:r><m:t>old</m:t></m:r></w:del>\
                <m:r><m:t>m</m:t></m:r></m:oMath>";
    let imported = read(&(p("", &(t("a ") + math)) + &format!("<m:oMathPara>{math}{math}</m:oMathPara>")));
    assert_eq!(body(&imported), "paragraph\n  \"a E=m\"\nparagraph\n  \"E=m E=m\"");
    assert_eq!(imported.warnings, [Warning::EquationsAsText]);
}

#[test]
fn a_generated_table_of_contents_is_read_as_its_text() {
    let mark = |kind: &str| format!(r#"<w:r><w:fldChar w:fldCharType="{kind}"/></w:r>"#);
    let first = mark("begin") + "<w:r><w:instrText>TOC \\o</w:instrText></w:r>" + &mark("separate");
    let entry = format!(r#"<w:hyperlink w:anchor="_Toc1">{}<w:r><w:tab/></w:r>{}</w:hyperlink>"#, t("Chapter"), t("1"));
    check(
        &format!(
            "<w:sdt><w:sdtContent>{}{}{}</w:sdtContent></w:sdt>",
            para("Contents"),
            p("", &(first + &entry)),
            p("", &mark("end"))
        ),
        "paragraph\n  \"Contents\"\nparagraph\n  \"Chapter 1\"",
    );
}

// What must not be read.

#[test]
fn deleted_moved_hidden_commented_and_instructions_are_left_out() {
    let gone = |tag: &str| format!("<w:{tag}><w:r><w:t>gone</w:t><w:delText>gone</w:delText></w:r></w:{tag}>");
    check(
        &[
            p("", &(t("one ") + &gone("del") + &gone("moveFrom") + &run("<w:vanish/>", "hidden") + r#"<w:commentRangeStart w:id="1"/><w:bookmarkStart w:name="x"/>"# + &t("two") + r#"<w:r><w:commentReference w:id="1"/><w:delText>no</w:delText></w:r>"#)),
            styled("Hidden", "hidden by its style"),
            p(r#"<w:rPr><w:vanish/></w:rPr>"#, &run("<w:vanish/>", "hidden paragraph")),
            r#"<w:sectPr><w:headerReference w:type="default" r:id="rId9"/></w:sectPr>"#.to_owned(),
        ]
        .concat(),
        "paragraph\n  \"one two\"",
    );
}

#[test]
fn a_hidden_paragraph_does_not_end_a_list() {
    check(
        &(item(2, 0, "a") + &p(r#"<w:rPr><w:vanish/></w:rPr>"#, &run("<w:vanish/>", "no")) + &styled("Hidden", "no") + &item(2, 0, "b")),
        "orderedList\n  listItem\n    paragraph\n      \"a\"\n  listItem\n    paragraph\n      \"b\"",
    );
}

#[test]
fn a_deleted_paragraph_mark_joins_the_paragraph_to_the_next() {
    let deleted = r#"<w:rPr><w:del w:id="1" w:author="a"/></w:rPr>"#;
    check(
        &(p(deleted, &t("one ")) + &p(deleted, "") + &p(r#"<w:jc w:val="center"/>"#, &t("two")) + &p(deleted, &t("last"))),
        "paragraph textAlign=\"center\"\n  \"one two\"\nparagraph\n  \"last\"",
    );
    // At the end of a cell too, and a deleted row or cell is not there.
    check(
        &format!(
            "<w:tbl>{}{}</w:tbl>",
            row("", &[cell("", &p(deleted, &t("kept"))), cell("<w:cellDel/>", &para("cell"))]),
            row("<w:del/>", &[cell("", &para("row"))])
        ),
        "table\n  tableRow\n    tableHeader\n      paragraph\n        \"kept\"",
    );
}

// The files.

fn refused(bytes: &[u8]) -> Error {
    docx::read(bytes, "assets").unwrap_err()
}

#[test]
fn files_of_other_formats_and_protected_files_are_refused() {
    let wrong = Error::WrongFormat("DOCX");
    assert_eq!(refused(b""), wrong);
    assert_eq!(refused(b"{\\rtf1 x}"), wrong);
    assert_eq!(refused(&package(&[("content.xml", b"<office:document-content/>")])), wrong);
    // A spreadsheet.
    let rels = relationships(&[("rId1", "officeDocument", "xl/workbook.xml")]);
    assert_eq!(refused(&package(&[("_rels/.rels", rels.as_bytes()), ("xl/workbook.xml", b"<workbook/>")])), wrong);
    assert_eq!(refused(&package(&[("word/document.xml", b"<html/>")])), wrong);
    let mut old = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
    old.resize(512, 0);
    assert_eq!(refused(&old), wrong);
    old.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
    assert_eq!(refused(&old), Error::Encrypted);
}

#[test]
fn the_main_part_is_the_one_that_the_relationships_name_and_the_strict_namespaces_are_read() {
    let strict = r#"<w:document xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main" xmlns:r="http://purl.oclc.org/ooxml/officeDocument/relationships"><w:body><w:p><w:pPr><w:pStyle w:val="T"/></w:pPr><w:hyperlink r:id="h"><w:r><w:t>x</w:t></w:r></w:hyperlink></w:p></w:body></w:document>"#;
    let styles = r#"<w:styles xmlns:w="http://purl.oclc.org/ooxml/wordprocessingml/main"><w:style w:type="paragraph" w:styleId="T"><w:name w:val="Title"/></w:style></w:styles>"#;
    let kind = |kind: &str| format!("http://purl.oclc.org/ooxml/officeDocument/relationships/{kind}");
    let rels = |entries: &[(&str, &str, &str, &str)]| {
        let entries: String = entries
            .iter()
            .map(|(id, k, target, mode)| format!(r#"<Relationship Id="{id}" Type="{}" Target="{target}" {mode}/>"#, kind(k)))
            .collect();
        format!(r#"<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">{entries}</Relationships>"#)
    };
    let root = rels(&[("a", "officeDocument", "/other/main.xml", "")]);
    let main = rels(&[("s", "styles", "look.xml", ""), ("h", "hyperlink", "https://e.org", "TargetMode=\"External\"")]);
    let imported = read_bytes(&package(&[
        ("_rels/.rels", root.as_bytes()),
        ("other/main.xml", strict.as_bytes()),
        ("other/_rels/main.xml.rels", main.as_bytes()),
        ("other/look.xml", styles.as_bytes()),
    ]));
    assert_eq!(body(&imported), "heading level=1\n  \"x\" {link(https://e.org)}");
}

#[test]
fn a_broken_file_gives_what_can_be_read_or_an_error() {
    let whole = document(&(para("first") + &para("second")));
    let cut = &whole[..whole.find("second").unwrap() + 3];
    let imported = read_bytes(&package(&[("word/document.xml", cut.as_bytes())]));
    assert_eq!(body(&imported), "paragraph\n  \"first\"\nparagraph\n  \"sec\"");
    assert_eq!(imported.warnings, [Warning::Damaged]);
    // Cut before the body.
    assert_eq!(refused(&package(&[("word/document.xml", &whole.as_bytes()[..200])])), Error::Damaged("DOCX"));
    // A package cut short has lost its directory.
    let bytes = file(&para("x"), &[]);
    assert_eq!(refused(&bytes[..bytes.len() / 2]), Error::Damaged("DOCX"));
    // Broken styles do not take the text with them.
    let xml = document(&para("text"));
    let imported = read_bytes(&package(&[("word/document.xml", xml.as_bytes()), ("word/styles.xml", b"<a><b")]));
    assert_eq!(body(&imported), "paragraph\n  \"text\"");
    assert_eq!(imported.warnings, [Warning::Damaged]);
    // A picture that the file names and does not have.
    let imported = read(&p("", &(t("a") + &drawing("", r#"r:embed="none""#))));
    assert_eq!(imported.warnings, [Warning::Damaged, Warning::PicturesLeftOut(1)]);
}

// Hostile files.

#[test]
fn entities_of_a_dtd_are_not_expanded() {
    let xml = document(&para("a &amp; b &big; c &#233;"))
        .replacen("?>", "?><!DOCTYPE x [<!ENTITY big \"aaaaaaaaaa\"><!ENTITY x SYSTEM \"file:///etc/passwd\">]>", 1);
    let imported = read_bytes(&package(&[("word/document.xml", xml.as_bytes())]));
    assert_eq!(body(&imported), "paragraph\n  \"a & b c é\"");
    assert_eq!(imported.warnings, [Warning::Damaged]);
}

#[test]
fn utf16_parts_are_read() {
    let xml = document(&para("città 😀"));
    for big in [false, true] {
        let bytes: Vec<u8> = "\u{feff}"
            .encode_utf16()
            .chain(xml.encode_utf16())
            .flat_map(|u| if big { u.to_be_bytes() } else { u.to_le_bytes() })
            .collect();
        let imported = read_bytes(&package(&[("word/document.xml", &bytes)]));
        assert_eq!(body(&imported), "paragraph\n  \"città 😀\"");
    }
}

#[test]
fn thousands_of_entries_do_not_matter() {
    let xml = document(&para("text"));
    let names: Vec<String> = (0..20_000).map(|i| format!("word/media/{i}")).collect();
    let mut parts: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), PNG)).collect();
    parts.push(("word/document.xml", xml.as_bytes()));
    assert!(read_bytes(&package(&parts)).images.is_empty());
}

#[test]
fn what_unpacks_to_too_much_is_cut() {
    // More than the limit of one part, in a few hundred kilobytes.
    let mut xml = document(&(para("first") + "<w:p><w:r><w:t>")).into_bytes();
    xml.truncate(xml.len() - "</w:body></w:document>".len());
    xml.resize(xml.len() + (130 << 20), b'a');
    let bytes = package(&[("word/document.xml", &xml)]);
    assert!(bytes.len() < 1 << 20);
    let imported = read_bytes(&bytes);
    assert!(imported.warnings.contains(&Warning::Damaged));
    assert_eq!(all_text(&imported.document.content[0]).trim(), "first");
}

#[test]
fn a_part_that_declares_a_smaller_size_than_its_own() {
    let mut bytes = package(&[("word/document.xml", document(&para("x").repeat(200_000)).as_bytes())]);
    // The size after unpacking, in the header of the entry and in the directory.
    for (signature, offset) in [(b"PK\x03\x04", 22), (b"PK\x01\x02", 24)] {
        let at = bytes.windows(4).position(|w| w == signature).unwrap() + offset;
        bytes[at..at + 4].copy_from_slice(&10u32.to_le_bytes());
    }
    match docx::read(&bytes, "assets") {
        Ok(imported) => assert!(imported.warnings.contains(&Warning::Damaged)),
        Err(e) => assert_eq!(e, Error::Damaged("DOCX")),
    }
}

#[test]
fn a_picture_in_a_note_is_not_a_file() {
    let footnotes = notes_parts("footnote", &[("1", &p("", &(t("note") + &drawing("", r#"r:embed="rId1""#))))]);
    let body_xml = p("", &(t("a") + &cite("footnote", "1")));
    let imported = read_bytes(&file(&body_xml, &[("word/footnotes.xml", footnotes.as_bytes())]));
    assert!(imported.images.is_empty());
    assert_eq!(imported.warnings, [Warning::NotePicturesLeftOut]);
}

#[test]
fn huge_spans_and_merges_are_bounded() {
    let big = "4000000000";
    let c = |properties: String| cell(&properties, &para("x"));
    for table in [
        row("", &[c(format!(r#"<w:gridSpan w:val="{big}"/>"#))]),
        row(&format!(r#"<w:gridBefore w:val="{big}"/><w:gridAfter w:val="{big}"/>"#), &[c(String::new())]),
        row("", &[c(r#"<w:vMerge w:val="restart"/>"#.into())]) + &row("", &[c("<w:vMerge/>".into())]).repeat(10_000),
        row("", &[c(r#"<w:gridSpan w:val="1000"/><w:vMerge w:val="restart"/>"#.into())])
            + &row("", &[c(r#"<w:gridSpan w:val="1000"/><w:vMerge/>"#.into())]).repeat(10_000),
        row("", &vec![c(String::new()); 5_000]),
    ] {
        let imported = read(&format!("<w:tbl>{table}</w:tbl>"));
        assert!(to_json(&imported.document).len() < 4 << 20);
    }
    // One long row and many short ones, in thousands of tables: the empty cells are counted over all of them.
    let table = format!(
        "<w:tbl>{}{}</w:tbl>",
        row("", &[c(r#"<w:gridSpan w:val="1000"/>"#.into())]),
        row("", &[c(String::new())]).repeat(99)
    );
    let imported = read(&table.repeat(300));
    let rows = imported.document.content.iter().flat_map(|table| &table.content);
    let cells: usize = rows.map(|row| row.content.len()).sum();
    assert!(cells < 140_000, "{cells} cells");
}

#[test]
fn chains_and_circles_of_styles_and_lists() {
    let chain: String = (0..10_000)
        .map(|i| format!(r#"<w:style w:type="paragraph" w:styleId="S{i}"><w:basedOn w:val="S{}"/><w:rPr><w:i/></w:rPr></w:style>"#, i + 1))
        .collect();
    let styles = part("styles", &chain);
    let paragraphs: String = (0..10_000).map(|i| styled(&format!("S{i}"), "x")).collect();
    let xml = document(&paragraphs);
    let parts = [("word/document.xml", xml.as_bytes()), ("word/styles.xml", styles.as_bytes())];
    let imported = read_bytes(&package(&parts));
    assert_eq!(imported.document.content.len(), 10_000);
    // Definitions that point to one another through their list styles.
    let styles = part(
        "styles",
        r#"<w:style w:type="numbering" w:styleId="A"><w:pPr><w:numPr><w:numId w:val="2"/></w:numPr></w:pPr></w:style><w:style w:type="numbering" w:styleId="B"><w:pPr><w:numPr><w:numId w:val="1"/></w:numPr></w:pPr></w:style>"#,
    );
    let numbering = part(
        "numbering",
        r#"<w:abstractNum w:abstractNumId="1"><w:numStyleLink w:val="A"/></w:abstractNum><w:abstractNum w:abstractNumId="2"><w:numStyleLink w:val="B"/></w:abstractNum><w:num w:numId="1"><w:abstractNumId w:val="1"/></w:num><w:num w:numId="2"><w:abstractNumId w:val="2"/></w:num>"#,
    );
    let xml = document(&(item(1, 0, "a") + &item(2, 0, "b")));
    let imported = read_bytes(&package(&[
        ("word/document.xml", xml.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/numbering.xml", numbering.as_bytes()),
    ]));
    assert!(all_text(&imported.document).contains('b'));
    // Levels, lists and starts out of range.
    let imported = read(&[item(2, 4_000_000, "a"), item(2_000_000, 0, "b"), item(5, 0, "c")].concat());
    assert!(all_text(&imported.document).contains('c'));
}

#[test]
fn the_same_picture_and_the_same_note_many_times_are_read_once() {
    let rels = relationships(&[("rId1", "image", "media/a.png")]);
    let mut picture = PNG.to_vec();
    picture.resize(1 << 20, 7);
    let body_xml = p("", &drawing("", r#"r:embed="rId1""#)).repeat(10_000);
    let parts: [(&str, &[u8]); 2] =
        [("word/_rels/document.xml.rels", rels.as_bytes()), ("word/media/a.png", &picture)];
    let imported = read_bytes(&file(&body_xml, &parts));
    assert_eq!((imported.images.len(), imported.document.content.len()), (1, 10_000));
    let footnotes = notes_parts("footnote", &[("1", &para(&"long ".repeat(200_000)))]);
    let body_xml = p("", &cite("footnote", "1").repeat(10_000));
    let imported = read_bytes(&file(&body_xml, &[("word/footnotes.xml", footnotes.as_bytes())]));
    assert!(to_json(&imported.document).len() < 4 << 20);
}

#[test]
fn thousands_of_pictures_notes_and_relationships_that_are_not_there() {
    let pictures: String = (0..10_000).map(|i| p("", &drawing("", &format!(r#"r:embed="m{i}""#)))).collect();
    let links: String = (0..10_000).map(|i| p("", &format!(r#"<w:hyperlink r:id="l{i}">{}</w:hyperlink>"#, t("x")))).collect();
    let notes: String = (0..10_000).map(|i| p("", &(t("n") + &cite("footnote", &i.to_string())))).collect();
    let imported = read(&(pictures + &links + &notes));
    assert_eq!(imported.warnings, [Warning::Damaged, Warning::PicturesLeftOut(10_000)]);
    // Relationships whose parts are not in the package.
    let entries: Vec<String> = (0..10_000).map(|i| format!("m{i}")).collect();
    let targets: Vec<String> = (0..10_000).map(|i| format!("media/{i}.png")).collect();
    let entries: Vec<(&str, &str, &str)> =
        entries.iter().zip(&targets).map(|(id, target)| (id.as_str(), "image", target.as_str())).collect();
    let pictures: String = (0..10_000).map(|i| p("", &drawing("", &format!(r#"r:embed="m{i}""#)))).collect();
    let rels = relationships(&entries);
    let imported = read_bytes(&file(&pictures, &[("word/_rels/document.xml.rels", rels.as_bytes())]));
    assert_eq!(imported.warnings, [Warning::Damaged, Warning::PicturesLeftOut(10_000)]);
}

#[test]
fn long_descriptions_and_addresses_are_not_copied_many_times() {
    // One description for a group of pictures.
    let blips = r#"<a:blip r:embed="rId1"/>"#.repeat(2_000);
    let group = format!(r#"<w:r><w:drawing><wp:inline><wp:docPr id="1" name="x" descr="{}"/>{blips}</wp:inline></w:drawing></w:r>"#, "a".repeat(1 << 20));
    let rels = relationships(&[("rId1", "image", "media/a.png")]);
    let parts = [("word/_rels/document.xml.rels", rels.as_bytes()), ("word/media/a.png", PNG)];
    let imported = read_bytes(&file(&p("", &group), &parts));
    assert!(to_json(&imported.document).len() < 8 << 20);
    // A long address on many runs that cannot be joined, by relationship, by anchor and by field.
    let long = "a".repeat(15_000);
    let rels = relationships(&[("rId1", "hyperlink", &format!("https://e.org/{long}"))]);
    let runs = (run("<w:b/>", "b") + &t("t")).repeat(10_000);
    let field = format!(
        r#"<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText>HYPERLINK "https://e.org/{long}"</w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r>{runs}<w:r><w:fldChar w:fldCharType="end"/></w:r>"#
    );
    let anchored = format!(r#"<w:hyperlink r:id="rId1" w:anchor="x">{}</w:hyperlink>"#, t("x")).repeat(10_000);
    let lines = t(&"a\u{2028}".repeat(10_000));
    let linked = |inside: &str| p("", &format!(r#"<w:hyperlink r:id="rId1">{inside}</w:hyperlink>"#));
    for body_xml in [linked(&runs), linked(&lines), p("", &field), p("", &anchored)] {
        let imported = read_bytes(&file(&body_xml, &[("word/_rels/document.xml.rels", rels.as_bytes())]));
        assert!(to_json(&imported.document).len() < 24 << 20);
        assert_eq!(imported.warnings, [Warning::Damaged]);
    }
    // An address longer than any.
    let rels = relationships(&[("rId1", "hyperlink", &format!("https://e.org/{}", "a".repeat(1 << 20)))]);
    let body_xml = p("", &format!(r#"<w:hyperlink r:id="rId1">{}</w:hyperlink>"#, t("x"))).repeat(5_000);
    let imported = read_bytes(&file(&body_xml, &[("word/_rels/document.xml.rels", rels.as_bytes())]));
    assert_eq!(imported.warnings, [Warning::LinksRemoved(1)]);
}

/// Neither reading nor dropping what comes out takes much stack: the test runs on less than a thread has,
/// and Windows has less again.
#[test]
fn deeply_nested_elements_are_read_without_exhausting_the_stack() {
    // What goes around a paragraph, and what goes around a run.
    let blocks: [(&str, &str); 6] = [
        ("<w:tbl><w:tr><w:tc>", "</w:tc></w:tr></w:tbl>"),
        ("<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>"),
        ("<w:customXml>", "</w:customXml>"),
        ("<mc:AlternateContent><mc:Choice Requires=\"w\">", "</mc:Choice></mc:AlternateContent>"),
        ("<w:p><w:r><w:drawing><wps:txbx><w:txbxContent>", "</w:txbxContent></wps:txbx></w:drawing></w:r></w:p>"),
        ("<w:unknown>", "</w:unknown>"),
    ];
    let inline: [(&str, &str); 7] = [
        ("<w:hyperlink w:anchor=\"a\">", "</w:hyperlink>"),
        ("<w:sdt><w:sdtContent>", "</w:sdtContent></w:sdt>"),
        ("<w:ins>", "</w:ins>"),
        ("<w:fldSimple w:instr=\"HYPERLINK https://e.org\">", "</w:fldSimple>"),
        ("<mc:AlternateContent><mc:Fallback>", "</mc:Fallback></mc:AlternateContent>"),
        ("<w:r><mc:AlternateContent><mc:Fallback>", "</mc:Fallback></mc:AlternateContent></w:r>"),
        ("<w:r><w:ruby><w:rubyBase>", "</w:rubyBase></w:ruby></w:r>"),
    ];
    let mut shapes = Vec::new();
    for times in [100, 170, 260, 510, 20_000] {
        for (open, close) in blocks {
            // What is not known is not read, however deep it is.
            if open != "<w:unknown>" {
                shapes.push((open, times, format!("{}{}{}", open.repeat(times), para("bottom"), close.repeat(times))));
            }
        }
        for (open, close) in inline {
            let run = if open.starts_with("<w:r><mc") { "<w:t>bottom</w:t>".to_owned() } else { t("bottom") };
            let inside = if open.starts_with("<w:r><mc") {
                // Each level of these is inside the one before, in the same run.
                let (first, rest) = (open, &open[5..]);
                format!("{first}{}{run}{}{close}", rest.repeat(times - 1), close[..close.len() - 6].repeat(times - 1))
            } else {
                format!("{}{run}{}", open.repeat(times), close.repeat(times))
            };
            shapes.push((open, times, p("", &inside)));
        }
    }
    for (open, times, xml) in shapes {
        let bytes = file(&xml, &[]);
        let reading = std::thread::Builder::new().stack_size(1536 << 10).spawn(move || {
            let imported = docx::read(&bytes, "assets").unwrap();
            validate(&imported.document).unwrap();
            all_text(&imported.document)
            // The document is dropped here, on the same stack.
        });
        assert!(reading.unwrap().join().unwrap().contains("bottom"), "{open} x{times}");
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

fn golden_documents() -> Vec<(PathBuf, Node)> {
    let folders = fs::read_dir(root().join("tests/golden")).unwrap();
    let documents: Vec<(PathBuf, Node)> = folders
        .filter_map(|folder| {
            let folder = folder.unwrap().path();
            let settled = folder.join("attesi/doc-assestato.json");
            let source = if settled.exists() { settled } else { folder.join("attesi/doc.json") };
            let json = fs::read_to_string(source).ok()?;
            Some((folder, from_json(&json).unwrap()))
        })
        .collect();
    assert!(documents.len() >= 12, "{}", documents.len());
    documents
}

#[test]
fn the_documents_of_the_golden_corpus_are_read_again_with_all_their_text() {
    for (folder, document) in golden_documents() {
        let imported = read_bytes(&docx::write(&document, &options()).unwrap());
        let mut read = Vec::new();
        written_words(&imported.document, &mut read);
        let read = read.concat();
        let mut words = Vec::new();
        written_words(&document, &mut words);
        for word in words {
            assert!(read.contains(&word), "{}: {word:?} is lost", folder.display());
        }
    }
}

/// The same document, written in ODT and in DOCX and read again, has the same text. The two writers differ in
/// the blocks (DOCX has no style for quotations and code), not in what they say.
#[test]
fn odt_and_docx_give_the_same_text() {
    for (folder, document) in golden_documents() {
        let from_odt = odt::read(&odt::write(&document, &options()).unwrap(), "assets").unwrap();
        let from_docx = read_bytes(&docx::write(&document, &options()).unwrap());
        let letters = |node: &Node| all_text(node).split_whitespace().collect::<String>();
        assert_eq!(letters(&from_docx.document), letters(&from_odt.document), "{}", folder.display());
        assert_eq!(from_docx.images, from_odt.images, "{}", folder.display());
    }
}
