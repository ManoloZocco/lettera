//! Reading RTF files. The expected documents are written from what the RTF says (the control words,
//! and what the application that wrote the file shows), as outlines: one line for a node, indented
//! under its parent, with the attributes that are not the schema's defaults and, for text, its marks.
//!
//! The files of the golden corpus (`da-rtf`, `da-rtf-semplice`) and one written by TextEdit
//! (`tests/data/rtf/textedit.rtf`, from `textutil -convert rtf scripts/golden/office/lettera-di-prova.html`)
//! have their expected outline in `tests/data/rtf/`.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use lettera_formats::import::{Error, Imported, Warning};
use lettera_formats::markdown;
use lettera_formats::rtf;
use lettera_model::{from_json, js_number, schema, validate, Node, NodeType, Value};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn data(name: &str) -> Vec<u8> {
    fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/rtf").join(name)).unwrap()
}

fn expected(name: &str) -> String {
    String::from_utf8(data(name)).unwrap().trim_end().to_owned()
}

fn golden_rtf(folder: &str) -> Vec<u8> {
    fs::read(root().join("tests/golden").join(folder).join("sorgente.rtf")).unwrap()
}

/// The text of a node and what is under it, one node to a line.
fn outline(node: &Node) -> String {
    let mut out = String::new();
    write_outline(node, 0, &mut out);
    out.trim_end().to_owned()
}

fn write_outline(node: &Node, depth: usize, out: &mut String) {
    let pad = "  ".repeat(depth);
    if let Some(text) = &node.text {
        out.push_str(&format!("{pad}{text:?}"));
        if !node.marks.is_empty() {
            let marks: Vec<String> = node
                .marks
                .iter()
                .map(|m| match m.attrs.get("href") {
                    Some(Value::String(href)) => format!("{}({href})", m.kind.name()),
                    _ => m.kind.name().to_owned(),
                })
                .collect();
            out.push_str(&format!(" {{{}}}", marks.join(",")));
        }
        out.push('\n');
        return;
    }
    out.push_str(&format!("{pad}{}", node.kind.name()));
    let defaults = schema().node(&node.kind).map(|d| d.default_attrs()).unwrap_or_default();
    for (key, value) in node.attrs.iter() {
        // The level of a heading and the number of a note are always shown: they are what they say.
        if defaults.get(key) == Some(value) && key != "level" && key != "index" {
            continue;
        }
        let shown = match value {
            Value::Number(n) => js_number(*n),
            Value::String(s) => format!("{s:?}"),
            Value::Bool(b) => b.to_string(),
            Value::Null => "null".to_owned(),
            other => format!("{other:?}"),
        };
        out.push_str(&format!(" {key}={shown}"));
    }
    out.push('\n');
    for child in &node.content {
        write_outline(child, depth + 1, out);
    }
}

fn read_bytes(bytes: &[u8]) -> Imported {
    let imported = rtf::read(bytes, "assets").unwrap();
    validate(&imported.document).unwrap();
    imported
}

/// A file with the usual header and this body.
fn file(body: &str) -> String {
    format!("{{\\rtf1\\ansi\\ansicpg1252\\deff0{{\\fonttbl{{\\f0\\fcharset0 Arial;}}}}\n{body}\n}}")
}

fn read(body: &str) -> Imported {
    read_bytes(file(body).as_bytes())
}

/// The outline of the body of a document, without the `doc` line.
fn body(imported: &Imported) -> String {
    let all = outline(&imported.document);
    all.lines()
        .skip(1)
        .map(|l| l.strip_prefix("  ").unwrap_or(l))
        .collect::<Vec<_>>()
        .join("\n")
}

fn check(body_rtf: &str, expected_outline: &str) {
    let got = body(&read(body_rtf));
    assert_eq!(got, expected_outline.trim_matches('\n'), "\nsource: {body_rtf}");
}

// The files that applications write.

#[test]
fn libreoffice_file_has_headings_lists_table_picture_quotation_and_alignment() {
    let imported = read_bytes(&golden_rtf("da-rtf"));
    assert_eq!(outline(&imported.document), expected("libreoffice.expected.txt"));
    assert_eq!(imported.images.len(), 1);
    assert_eq!(imported.images[0].name, "img001.png");
    assert!(imported.images[0].data.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn textedit_file_has_marks_nested_lists_table_and_a_line_break() {
    let imported = read_bytes(&data("textedit.rtf"));
    assert_eq!(outline(&imported.document), expected("textedit.expected.txt"));
    assert!(imported.images.is_empty());
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn handwritten_file_reads_what_its_control_words_say() {
    let imported = read_bytes(&golden_rtf("da-rtf-semplice"));
    assert_eq!(outline(&imported.document), expected("semplice.expected.txt"));
}

/// Makes the document that the app opens today from a handwritten file, by undoing the three
/// corrections: the alignment, a line break that is a paragraph, and the bullet that the old reader
/// dropped (it is text in the file: `\bullet`).
fn as_the_app_opens_it(doc: &Node) -> Node {
    let mut out = doc.clone();
    out.content.clear();
    for block in &doc.content {
        let mut block = block.clone();
        block.attrs.insert("textAlign", Value::Null);
        let has_break = block.content.iter().any(|n| n.kind == NodeType::HardBreak);
        if has_break {
            let mut current = Node::new(NodeType::Paragraph);
            for child in &block.content {
                if child.kind == NodeType::HardBreak {
                    out.content.push(std::mem::replace(&mut current, Node::new(NodeType::Paragraph)));
                } else {
                    current.content.push(child.clone());
                }
            }
            out.content.push(current);
            continue;
        }
        if let Some(first) = block.content.first_mut() {
            if let Some(text) = first.text.as_mut() {
                if let Some(rest) = text.strip_prefix("• ") {
                    *text = rest.to_owned();
                }
            }
        }
        out.content.push(block);
    }
    out
}

#[test]
fn handwritten_file_differs_from_the_golden_document_only_by_the_declared_corrections() {
    let golden = fs::read_to_string(root().join("tests/golden/da-rtf-semplice/attesi/doc.json")).unwrap();
    let golden = from_json(&golden).unwrap();
    let imported = read_bytes(&golden_rtf("da-rtf-semplice"));
    assert_eq!(as_the_app_opens_it(&imported.document), golden);
}

// Text.

#[test]
fn escaped_characters_and_hex_bytes_in_the_code_page() {
    check(
        r"Esc: \{ \} \\ end\par caff\'e8 \'e0\'e8 \'ab\'bb\'80\par",
        r#"
paragraph
  "Esc: { } \\ end"
paragraph
  "caffè àè «»€"
"#,
    );
}

#[test]
fn unicode_with_its_fallback_characters_skipped() {
    // `\uc1` (the default): one character after `\uN` is the fallback. `\uc0`: none. `\uc2`: two.
    check(
        r"\uc1\u8364?x \uc0\u8364 y \uc2\u8364ab z\par",
        r#"
paragraph
  "€x €y € z"
"#,
    );
}

#[test]
fn unicode_beyond_the_basic_plane_comes_in_two_halves_and_a_lone_half_is_lost() {
    // U+1F600 is the surrogates D83D DE00, as the signed numbers -10179 and -8704.
    check(
        r"\uc0\u-10179\u-8704 !\par \uc0\u-10179 x\par",
        r#"
paragraph
  "😀!"
paragraph
  "x"
"#,
    );
}

#[test]
fn special_characters_and_symbols() {
    check(
        // The space after a control word ends it: `\rdblquote i` is a quote and an `i`.
        r"a\~b c\emdash d\endash e\lquote f\rquote g\ldblquote h\rdblquote i\bullet j\tab k\_l\par",
        "paragraph\n  \"a\\u{a0}b c—d–e‘f’g“h”i•j k-l\"",
    );
}

#[test]
fn a_backslash_before_a_line_break_ends_the_paragraph() {
    // What Cocoa writes instead of `\par`.
    let src = "{\\rtf1\\ansi Alpha\\\nBeta\\\r\nGamma\\\n}";
    let imported = read_bytes(src.as_bytes());
    assert_eq!(body(&imported), "paragraph\n  \"Alpha\"\nparagraph\n  \"Beta\"\nparagraph\n  \"Gamma\"");
}

#[test]
fn line_and_section_breaks() {
    check(
        r"a\line b\lbr c\sect d\par e\page f\column g\par",
        r#"
paragraph
  "a"
  hardBreak
  "b"
  hardBreak
  "c"
paragraph
  "d"
paragraph
  "e"
  hardBreak
  "f"
  hardBreak
  "g"
"#,
    );
}

#[test]
fn a_line_separator_is_a_line_break() {
    // TextEdit writes `\uc0\u8232` for a `<br>`.
    check(
        r"One\uc0\u8232 Two\par",
        r#"
paragraph
  "One"
  hardBreak
  "Two"
"#,
    );
}

#[test]
fn empty_paragraphs_are_left_out() {
    check(r"\par \par a\par \par  \par b\par", "paragraph\n  \"a\"\nparagraph\n  \"b\"");
}

#[test]
fn spaces_are_collapsed_and_trimmed_as_the_editor_keeps_them() {
    check(
        r"  a   b  \par x{\b  y }z\par",
        r#"
paragraph
  "a b"
paragraph
  "x "
  "y" {bold}
  " z"
"#,
    );
}

#[test]
fn the_space_between_runs_with_different_formatting_has_what_they_share() {
    // Underlined text that contains bold text: the space between has the underline only.
    check(
        r"{\ul one {\b two} three}\par",
        r#"
paragraph
  "one " {underline}
  "two" {bold,underline}
  " three" {underline}
"#,
    );
}

// Formatting.

#[test]
fn bold_italic_strike_and_underline_with_their_off_words() {
    check(
        r"{\b a}{\i b}{\strike c}{\ul d}{\b0 e}{\b f\b0 g}\par {\ul one\ulnone  two} {\ulc0\ul three} {\uldb four} \ul0 five\par",
        r#"
paragraph
  "a" {bold}
  "b" {italic}
  "c" {strike}
  "d" {underline}
  "e"
  "f" {bold}
  "g"
paragraph
  "one" {underline}
  " two "
  "three four" {underline}
  " five"
"#,
    );
}

#[test]
fn formatting_is_scoped_to_its_group_and_plain_ends_it() {
    check(
        r"{\b one {\i two} three} four \b five \plain six\par",
        r#"
paragraph
  "one " {bold}
  "two" {bold,italic}
  " three" {bold}
  " four "
  "five" {bold}
  " six"
"#,
    );
}

#[test]
fn superscript_and_subscript_in_all_their_forms() {
    check(
        r"x{\super 2} y{\sub 3} z\super 4\nosupersub  w{\up8 5}{\dn2 6}\up8 7\up0  v\par",
        r#"
paragraph
  "x"
  "2" {superscript}
  " y"
  "3" {subscript}
  " z"
  "4" {superscript}
  " w"
  "5" {superscript}
  "6" {subscript}
  "7" {superscript}
  " v"
"#,
    );
}

#[test]
fn alignment_centre_and_right_are_kept_and_pard_ends_them() {
    check(
        r"\pard\qc c\par \qr r\par \ql l\par \qj j\par \qc again\par \pard plain\par",
        r#"
paragraph textAlign="center"
  "c"
paragraph textAlign="right"
  "r"
paragraph
  "l"
paragraph
  "j"
paragraph textAlign="center"
  "again"
paragraph
  "plain"
"#,
    );
}

// Code pages and fonts.

#[test]
fn the_code_page_of_the_file_and_the_character_set_of_each_font() {
    let src = "{\\rtf1\\ansi\\ansicpg1251{\\fonttbl{\\f0\\fcharset204 A;}{\\f1\\fcharset128 B;}{\\f2\\fcharset238 C;}}\
               \\f0 \\'cf\\'f0\\'e8\\'e2\\'e5\\'f2\\par \\f1 \\'93\\'fa\\'96\\'7b\\par \\f2 \\'e8\\par \\f0 \\'e8\\par}";
    // Windows-1251 `e8` is Cyrillic и; Windows-1250 `e8` is è (Latin č); Shift-JIS `93fa 967b` is 日本.
    assert_eq!(
        body(&read_bytes(src.as_bytes())),
        "paragraph\n  \"Привет\"\nparagraph\n  \"日本\"\nparagraph\n  \"č\"\nparagraph\n  \"и\""
    );
}

#[test]
fn shift_jis_pairs_split_across_a_group_are_not_joined() {
    // The lead byte and its trail byte in the same run make one character; here they are in the same run.
    let src = "{\\rtf1\\ansi\\ansicpg932{\\fonttbl{\\f0\\fcharset128 M;}}\\f0 \\'82\\'a0\\'82\\'a2\\par}";
    assert_eq!(body(&read_bytes(src.as_bytes())), "paragraph\n  \"あい\"");
}

// Headings.

const STYLES: &str = r"{\stylesheet{\s0 Normal;}{\s1\outlinelevel0\b\fs32 heading 1;}{\s2\sbasedon1\outlinelevel1 heading 2;}{\s3\outlinelevel7 heading 8;}{\s4\i Emphasis;}{\s5\sbasedon222\outlinelevel1 Based on nothing;}}";

#[test]
fn a_style_with_an_outline_level_makes_a_heading_and_what_it_sets_in_bold_is_not_the_authors() {
    check(
        &format!(r"{STYLES}\pard\plain\s1 Title\par \pard\plain\s2 {{\b Bold }}inside\par \pard\plain\s1\i Both\par"),
        r#"
heading level=1
  "Title"
heading level=2
  "Bold inside"
heading level=1
  "Both" {italic}
"#,
    );
}

#[test]
fn the_levels_are_from_1_to_6_and_the_direct_word_makes_a_heading_too() {
    check(
        &format!(r"{STYLES}\pard\plain\s3 Deep\par \pard\plain\outlinelevel2 Third\par \pard\plain\outlinelevel9 Body\par"),
        r#"
heading level=6
  "Deep"
heading level=3
  "Third"
paragraph
  "Body"
"#,
    );
}

#[test]
fn bold_text_that_is_bigger_is_not_a_heading() {
    check(
        r"\pard\plain\b\fs48 Big bold\par \plain\s4 text\par",
        r#"
paragraph
  "Big bold" {bold}
paragraph
  "text"
"#,
    );
}

#[test]
fn the_style_that_is_based_on_nothing_inherits_nothing() {
    // `\sbasedon222` is based on nothing, so it does not get the outline of style 1 (which it would
    // if 222 were a style). It has its own.
    check(&format!(r"{STYLES}\pard\plain\s5 H\par"), "heading level=2\n  \"H\"");
}

#[test]
fn a_style_named_quotation_or_code_is_a_block_and_consecutive_paragraphs_are_one_block() {
    check(
        r"{\stylesheet{\s1 Quote;}{\s2 Source Code;}{\s3 Block Quotation;}}\pard\plain\s1 First\par \pard\plain\s1 Second\par \pard\plain\s2 a = 1\par \pard\plain\s2 \par \pard\plain\s2 b = 2\par \pard\plain\s3 Third\par \pard\plain after\par",
        r#"
blockquote
  paragraph
    "First"
  paragraph
    "Second"
codeBlock
  "a = 1\n\nb = 2"
blockquote
  paragraph
    "Third"
paragraph
  "after"
"#,
    );
}

#[test]
fn code_is_literal_text_without_the_formatting_of_its_syntax() {
    check(
        r"{\stylesheet{\s2 Source Code;}}\pard\plain\s2 {\b if} x\line y\par",
        "codeBlock\n  \"if x\\ny\"",
    );
}

// Lists.

const LISTS: &str = r"{\*\listtable
{\list\listtemplateid1{\listlevel\levelnfc0\levelstartat1{\leveltext\'02\'00.;}{\levelnumbers\'01;}}{\listlevel\levelnfc4\levelstartat1{\leveltext\'02\'01);}{\levelnumbers\'01;}}{\listlevel\levelnfc2\levelstartat1{\leveltext\'02\'02.;}{\levelnumbers\'01;}}{\listlevel\levelnfc3\levelstartat1{\leveltext\'02\'03.;}{\levelnumbers\'01;}}{\listlevel\levelnfc1\levelstartat1{\leveltext\'02\'04.;}{\levelnumbers\'01;}}\listid10}
{\list\listtemplateid2{\listlevel\levelnfc0\levelstartat1{\leveltext\'02\'00.;}{\levelnumbers\'01;}}{\listlevel\levelnfc0\levelstartat1{\leveltext\'04\'00.\'01.;}{\levelnumbers\'01\'03;}}\listid20}
{\list\listtemplateid3{\listlevel\levelnfc23{\leveltext\'01\u8226 ;}{\levelnumbers;}}\listid30}
{\list\listtemplateid4{\listlevel\levelnfc255{\leveltext\'00;}{\levelnumbers;}}\listid40}
}
{\*\listoverridetable{\listoverride\listid10\listoverridecount0\ls1}{\listoverride\listid20\listoverridecount0\ls2}{\listoverride\listid30\listoverridecount0\ls3}{\listoverride\listid10\listoverridecount1{\lfolevel\listoverridestartat\levelstartat5}\ls4}{\listoverride\listid40\listoverridecount0\ls5}}";

#[test]
fn a_numbered_list_with_its_levels_kinds_of_marker_and_nesting() {
    // Levels: 1 decimal, 2 lower letter, 3 lower roman, 4 upper letter, 5 upper roman.
    check(
        &format!(
            "{LISTS}\\pard\\ls1\\ilvl0 one\\par \\pard\\ls1\\ilvl1 a\\par \\pard\\ls1\\ilvl2 i\\par \\pard\\ls1\\ilvl3 A\\par \\pard\\ls1\\ilvl4 I\\par \\pard\\ls1\\ilvl1 b\\par \\pard\\ls1\\ilvl0 two\\par"
        ),
        r#"
orderedList
  listItem
    paragraph
      "one"
    orderedList type="a"
      listItem
        paragraph
          "a"
        orderedList type="i"
          listItem
            paragraph
              "i"
            orderedList type="A"
              listItem
                paragraph
                  "A"
                orderedList type="I"
                  listItem
                    paragraph
                      "I"
      listItem
        paragraph
          "b"
  listItem
    paragraph
      "two"
"#,
    );
}

#[test]
fn a_list_goes_on_after_a_paragraph_with_the_number_that_comes_next() {
    check(
        &format!("{LISTS}\\pard\\ls1 a\\par \\pard\\ls1 b\\par \\pard between\\par \\pard\\ls1 c\\par"),
        r#"
orderedList
  listItem
    paragraph
      "a"
  listItem
    paragraph
      "b"
paragraph
  "between"
orderedList start=3
  listItem
    paragraph
      "c"
"#,
    );
}

#[test]
fn a_level_restarts_when_a_shallower_one_advances() {
    check(
        &format!("{LISTS}\\pard\\ls1\\ilvl0 x\\par \\pard\\ls1\\ilvl1 a\\par \\pard\\ls1\\ilvl1 b\\par \\pard\\ls1\\ilvl0 y\\par \\pard\\ls1\\ilvl1 a again\\par"),
        r#"
orderedList
  listItem
    paragraph
      "x"
    orderedList type="a"
      listItem
        paragraph
          "a"
      listItem
        paragraph
          "b"
  listItem
    paragraph
      "y"
    orderedList type="a"
      listItem
        paragraph
          "a again"
"#,
    );
}

#[test]
fn an_override_can_start_the_list_at_another_number() {
    check(
        &format!("{LISTS}\\pard\\ls4 five\\par \\pard\\ls4 six\\par"),
        r#"
orderedList start=5
  listItem
    paragraph
      "five"
  listItem
    paragraph
      "six"
"#,
    );
}

#[test]
fn bullets_and_a_different_list_are_separate_lists() {
    check(
        &format!("{LISTS}\\pard\\ls3 bullet\\par \\pard\\ls3 bullet two\\par \\pard\\ls1 number\\par \\pard\\ls4 other list\\par"),
        r#"
bulletList
  listItem
    paragraph
      "bullet"
  listItem
    paragraph
      "bullet two"
orderedList
  listItem
    paragraph
      "number"
orderedList start=5
  listItem
    paragraph
      "other list"
"#,
    );
}

#[test]
fn a_list_item_can_hold_more_than_one_paragraph_if_it_is_a_picture() {
    // The picture is a block: an item that starts with one has an empty paragraph first.
    let png = "89504e470d0a1a0a0000000d49484452";
    let imported = read(&format!("{LISTS}\\pard\\ls3 {{\\pict\\pngblip {png}}}\\par"));
    assert_eq!(
        body(&imported),
        "bulletList\n  listItem\n    paragraph\n    image src=\"assets/img001.png\" alt=\"\""
    );
}

#[test]
fn a_paragraph_in_a_list_without_a_number_is_not_in_a_list() {
    // The list that has `\levelnfc255` for its levels is the one that headings use for outline numbers.
    check(
        &format!("{LISTS}\\pard\\ls5 not a list\\par"),
        "paragraph\n  \"not a list\"",
    );
}

#[test]
fn numbered_headings_keep_their_number_in_the_text() {
    // `\ls2`: the number is `%1.%2.`, so the second level quotes the first.
    check(
        &format!(
            "{LISTS}{{\\stylesheet{{\\s1\\outlinelevel0 heading 1;}}{{\\s2\\outlinelevel1 heading 2;}}}}\\pard\\s1\\ls2\\ilvl0 Intro\\par \\pard\\s2\\ls2\\ilvl1 Part\\par \\pard\\s2\\ls2\\ilvl1 Other\\par \\pard\\s1\\ls2\\ilvl0 Next\\par \\pard\\s2\\ls2\\ilvl1 Again\\par"
        ),
        r#"
heading level=1
  "1. Intro"
heading level=2
  "1.1. Part"
heading level=2
  "1.2. Other"
heading level=1
  "2. Next"
heading level=2
  "2.1. Again"
"#,
    );
}

#[test]
fn a_list_of_word_6_has_its_marker_from_the_pn_words_and_its_number_from_the_label() {
    check(
        r"\pard\pnlvlblt a\par \pard\pnlvlblt b\par \pard\pnlvlbody{\pntext 4.\tab}four\par \pard\pnlvlbody{\pntext 5.\tab}five\par",
        r#"
bulletList
  listItem
    paragraph
      "a"
  listItem
    paragraph
      "b"
orderedList start=4
  listItem
    paragraph
      "four"
  listItem
    paragraph
      "five"
"#,
    );
}

#[test]
fn a_label_with_no_list_table_gives_the_number_it_shows_or_makes_a_bullet_list() {
    check(
        r"\pard\ls99 {\listtext 7.\tab}seven\par \pard\ls99 {\listtext 8.\tab}eight\par",
        r#"
orderedList start=7
  listItem
    paragraph
      "seven"
  listItem
    paragraph
      "eight"
"#,
    );
    check(
        r"\pard\ls98 {\listtext \u8226 \tab}a\par \pard\ls98 {\listtext \u8226 \tab}b\par",
        r#"
bulletList
  listItem
    paragraph
      "a"
  listItem
    paragraph
      "b"
"#,
    );
}

#[test]
fn a_relative_link_is_kept_as_it_is() {
    check(
        r#"{\field{\*\fldinst HYPERLINK "docs/readme.docx"}{\fldrslt doc}}\par"#,
        "paragraph\n  \"doc\" {link(docs/readme.docx)}",
    );
}

#[test]
fn a_bullet_typed_by_hand_stays_text() {
    check(
        r"\pard\li360\bullet  first\par \pard\li360\bullet  second\par",
        r#"
paragraph
  "• first"
paragraph
  "• second"
"#,
    );
}

// Tables.

#[test]
fn a_table_has_its_rows_and_cells_and_the_header_that_the_file_marks() {
    check(
        r"\trowd\trhdr\cellx3000\cellx6000 \pard\intbl H1\cell H2\cell\row \trowd\cellx3000\cellx6000 \pard\intbl a\cell b\cell\row \pard after\par",
        r#"
table
  tableRow
    tableHeader
      paragraph
        "H1"
    tableHeader
      paragraph
        "H2"
  tableRow
    tableCell
      paragraph
        "a"
    tableCell
      paragraph
        "b"
paragraph
  "after"
"#,
    );
}

#[test]
fn cells_merged_in_a_row_span_columns_and_in_a_column_span_rows() {
    check(
        r"\trowd\clmgf\cellx3000\clmrg\cellx6000\cellx9000 \pard\intbl wide\cell \cell x\cell\row
\trowd\clvmgf\cellx3000\cellx6000\cellx9000 \pard\intbl tall\cell b\cell c\cell\row
\trowd\clvmrg\cellx3000\cellx6000\cellx9000 \pard\intbl \cell d\cell e\cell\row \pard end\par",
        r#"
table
  tableRow
    tableHeader colspan=2
      paragraph
        "wide"
    tableHeader
      paragraph
        "x"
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
paragraph
  "end"
"#,
    );
}

#[test]
fn a_row_with_fewer_cells_gets_empty_ones_so_that_the_table_is_a_grid() {
    check(
        r"\trowd\cellx1000\cellx2000\cellx3000 \pard\intbl a\cell b\cell c\cell\row \trowd\cellx1000 \pard\intbl d\cell\row \pard end\par",
        r#"
table
  tableRow
    tableHeader
      paragraph
        "a"
    tableHeader
      paragraph
        "b"
    tableHeader
      paragraph
        "c"
  tableRow
    tableCell
      paragraph
        "d"
    tableCell
      paragraph
    tableCell
      paragraph
paragraph
  "end"
"#,
    );
}

#[test]
fn a_cell_has_paragraphs_a_picture_and_an_empty_cell_has_an_empty_paragraph() {
    let png = "89504e470d0a1a0a0000000d49484452";
    check(
        &format!(r"\trowd\cellx1000\cellx2000 \pard\intbl one\par two {{\pict\pngblip {png}}}\cell \cell\row \pard end\par"),
        r#"
table
  tableRow
    tableHeader
      paragraph
        "one"
      paragraph
        "two"
      image src="assets/img001.png" alt=""
    tableHeader
      paragraph
paragraph
  "end"
"#,
    );
}

#[test]
fn a_table_inside_a_cell_is_where_it_was_in_the_text() {
    check(
        r"\trowd\cellx5000 \pard\intbl before\par
\trowd\itap2\cellx2000\cellx4000 \pard\intbl\itap2 n1\nestcell n2\nestcell\nestrow
\pard\intbl after\cell\row \pard end\par",
        r#"
table
  tableRow
    tableHeader
      paragraph
        "before"
      table
        tableRow
          tableHeader
            paragraph
              "n1"
          tableHeader
            paragraph
              "n2"
      paragraph
        "after"
paragraph
  "end"
"#,
    );
}

#[test]
fn text_before_a_table_stays_out_of_its_first_cell() {
    check(
        r"Intro\par \trowd\cellx2000\cellx4000 A\cell B\cell\row \pard end\par",
        r#"
paragraph
  "Intro"
table
  tableRow
    tableHeader
      paragraph
        "A"
    tableHeader
      paragraph
        "B"
paragraph
  "end"
"#,
    );
}

#[test]
fn a_style_that_is_a_block_works_inside_cells_and_stops_before_them() {
    check(
        r"{\stylesheet{\s1 Source Code;}}\pard\plain\s1 before table\par \trowd\cellx2000 \pard\plain\intbl\s1 first\par second\cell\row \pard end\par",
        r#"
codeBlock
  "before table"
table
  tableRow
    tableHeader
      codeBlock
        "first\nsecond"
paragraph
  "end"
"#,
    );
}

#[test]
fn a_table_that_is_not_finished_is_kept() {
    // No `\row` for the last row, and the cell is not closed.
    check(
        r"\trowd\cellx1000\cellx2000 \pard\intbl a\cell b\cell\row \trowd\cellx1000\cellx2000 \pard\intbl c\cell d",
        r#"
table
  tableRow
    tableHeader
      paragraph
        "a"
    tableHeader
      paragraph
        "b"
  tableRow
    tableCell
      paragraph
        "c"
    tableCell
      paragraph
        "d"
"#,
    );
}

// Footnotes.

#[test]
fn footnotes_are_numbered_in_order_with_their_content_at_the_end() {
    check(
        r"One{\super\chftn}{\footnote\pard\plain {\super\chftn} First {\i note}.\par second line} and two{\*\footnote\pard \chftn Second}.\par Next paragraph\par",
        r#"
paragraph
  "One"
  footnoteRef id="fn-loaded-1" index=1
  " and two"
  footnoteRef id="fn-loaded-2" index=2
  "."
paragraph
  "Next paragraph"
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

#[test]
fn a_footnote_in_a_cell_and_an_empty_footnote() {
    check(
        r"\trowd\cellx2000 \pard\intbl cell{\footnote note in cell}\cell\row \pard end{\footnote \par}\par",
        r#"
table
  tableRow
    tableHeader
      paragraph
        "cell"
        footnoteRef id="fn-loaded-1" index=1
paragraph
  "end"
footnoteContent id="fn-loaded-1" index=1
  "note in cell"
"#,
    );
}

// Fields and links.

#[test]
fn hyperlinks_in_the_forms_that_applications_write() {
    check(
        r#"{\field{\*\fldinst HYPERLINK "https://example.org/a?b=1&c=2" }{\fldrslt {\ul\cf1 link text}}} after, {\field{\*\fldinst{HYPERLINK "mailto:a@b.it"}}{\fldrslt mail}}, {\field{\*\fldinst HYPERLINK \\l "sec2"}{\fldrslt inner}}, {\field{\*\fldinst HYPERLINK "https://e.org/p" \\l "frag"}{\fldrslt both}}\par"#,
        r#"
paragraph
  "link text" {link(https://example.org/a?b=1&c=2)}
  " after, "
  "mail" {link(mailto:a@b.it)}
  ", inner, "
  "both" {link(https://e.org/p#frag)}
"#,
    );
}

#[test]
fn a_field_that_is_not_a_link_leaves_its_result_as_text() {
    check(
        r"Page {\field{\*\fldinst PAGE}{\fldrslt 7}} of {\field{\*\fldinst NUMPAGES \\* MERGEFORMAT}{\fldrslt 9}}\par",
        "paragraph\n  \"Page 7 of 9\"",
    );
}

#[test]
fn a_link_to_a_script_is_not_a_link_and_is_told() {
    let imported = read(r#"{\field{\*\fldinst HYPERLINK "javascript:alert(1)"}{\fldrslt bad}} and {\field{\*\fldinst HYPERLINK "data:text/html,x"}{\fldrslt worse}}\par"#);
    assert_eq!(body(&imported), "paragraph\n  \"bad and worse\"");
    assert_eq!(imported.warnings, [Warning::LinksRemoved(2)]);
}

#[test]
fn fields_inside_the_result_of_a_field_keep_their_own_address() {
    check(
        r#"{\field{\*\fldinst HYPERLINK "https://outer.example"}{\fldrslt outer {\field{\*\fldinst HYPERLINK "https://inner.example"}{\fldrslt inner}} tail}}\par"#,
        r#"
paragraph
  "outer" {link(https://outer.example)}
  " "
  "inner" {link(https://inner.example)}
  " "
  "tail" {link(https://outer.example)}
"#,
    );
}

// Pictures.

fn png_hex() -> String {
    // The signature of a PNG and the start of a chunk: enough for the reader, which checks the signature.
    "89504e470d0a1a0a0000000d49484452".to_owned()
}

#[test]
fn pictures_are_files_named_in_order_and_the_document_points_to_them() {
    let jpeg = "ffd8ffe000104a46494600";
    let imported = read(&format!(
        r"before {{\pict\pngblip {}}} middle {{\pict\jpegblip {jpeg}}} after\par",
        png_hex()
    ));
    assert_eq!(
        body(&imported),
        "paragraph\n  \"before\"\nimage src=\"assets/img001.png\" alt=\"\"\nparagraph\n  \"middle\"\nimage src=\"assets/img002.jpeg\" alt=\"\"\nparagraph\n  \"after\""
    );
    assert_eq!(imported.images.len(), 2);
    assert_eq!(imported.images[0].name, "img001.png");
    assert_eq!(imported.images[0].data, [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a, 0, 0, 0, 0x0d, b'I', b'H', b'D', b'R']);
    assert_eq!(imported.images[1].name, "img002.jpeg");
    assert_eq!(imported.images[1].data, [0xff, 0xd8, 0xff, 0xe0, 0x00, 0x10, b'J', b'F', b'I', b'F', 0x00]);
}

#[test]
fn a_picture_that_comes_as_binary_data_is_read_too() {
    let mut src = b"{\\rtf1\\ansi {\\pict\\pngblip\\bin8 ".to_vec();
    src.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    src.extend_from_slice(b"}\\par}");
    let imported = read_bytes(&src);
    assert_eq!(imported.images.len(), 1);
    assert_eq!(imported.images[0].data, b"\x89PNG\r\n\x1a\n");
}

#[test]
fn the_picture_to_use_is_read_once_and_its_copy_for_old_readers_is_not() {
    let imported = read(&format!(
        r"{{\*\shppict{{\pict\pngblip {}}}}}{{\nonshppict{{\pict\wmetafile8 0102}}}}\par",
        png_hex()
    ));
    assert_eq!(imported.images.len(), 1);
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn properties_inside_a_picture_are_not_its_data() {
    let imported = read(&format!(
        r"{{\pict{{\*\picprop{{\sp{{\sn wzDescription}}{{\sv abcdef}}}}}}\picw80\pngblip {}}}\par",
        png_hex()
    ));
    assert_eq!(imported.images.len(), 1);
    assert_eq!(imported.images[0].data.len(), 16);
}

#[test]
fn pictures_in_other_formats_or_with_wrong_data_are_skipped_and_told() {
    let imported = read(r"a {\pict\emfblip 0102030405} b {\pict\pngblip 0102030405} c {\pict\jpegblip 89504e47} d\par");
    assert_eq!(body(&imported), "paragraph\n  \"a b c d\"");
    assert!(imported.images.is_empty());
    assert_eq!(imported.warnings, [Warning::PicturesLeftOut(3)]);
}

#[test]
fn a_picture_in_a_header_is_not_kept() {
    let imported = read(&format!(r"{{\header {{\pict\pngblip {}}}}}text\par", png_hex()));
    assert_eq!(body(&imported), "paragraph\n  \"text\"");
    assert!(imported.images.is_empty());
}

#[test]
fn the_folder_of_the_pictures_is_part_of_the_address_and_may_be_empty() {
    let src = file(&format!(r"{{\pict\pngblip {}}}\par", png_hex()));
    let imported = rtf::read(src.as_bytes(), "notes_assets/").unwrap();
    assert_eq!(body(&imported), "image src=\"notes_assets/img001.png\" alt=\"\"");
    let imported = rtf::read(src.as_bytes(), "").unwrap();
    assert_eq!(body(&imported), "image src=\"img001.png\" alt=\"\"");
}

#[test]
fn pictures_in_footnotes_are_left_out_and_told() {
    let imported = read(&format!(r"text{{\footnote note {{\pict\pngblip {}}} end}}\par", png_hex()));
    assert_eq!(imported.warnings, [Warning::NotePicturesLeftOut]);
    assert!(body(&imported).ends_with("footnoteContent id=\"fn-loaded-1\" index=1\n  \"note end\""));
}

// What Word, WordPad and LibreOffice write around the text.

#[test]
fn deleted_and_hidden_text_is_not_read_and_added_text_is() {
    check(
        r"One {\deleted\revauthdel1 gone }two {\revised\revauth1 added}{\v  hidden}.\par",
        "paragraph\n  \"One two added.\"",
    );
    // `\plain` ends the hidden text, and the words with 0 end both.
    check(r"\v a\plain b\v c\v0 d\deleted e\deleted0 f\par", "paragraph\n  \"bdf\"");
}

#[test]
fn a_paragraph_whose_mark_is_hidden_or_deleted_still_ends() {
    check(r"one{\v\par}two{\deleted\par}three\par", "paragraph\n  \"one\"\nparagraph\n  \"two\"\nparagraph\n  \"three\"");
}

#[test]
fn a_deleted_footnote_link_or_picture_is_gone() {
    let imported = read(&format!(
        r#"a{{\deleted{{\footnote away}}{{\field{{\*\fldinst HYPERLINK "javascript:x"}}{{\fldrslt link}}}}{{\pict\pngblip {}}}}} b{{\footnote stays}}\par"#,
        png_hex()
    ));
    assert_eq!(
        body(&imported),
        "paragraph\n  \"a b\"\n  footnoteRef id=\"fn-loaded-1\" index=1\nfootnoteContent id=\"fn-loaded-1\" index=1\n  \"stays\""
    );
    assert!(imported.images.is_empty());
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn entries_of_an_index_and_of_the_contents_are_not_text() {
    check(r"word{\xe {\v entry}}{\xe entry}{\tc title\tcl1}{\tcn title} end\par", "paragraph\n  \"word end\"");
}

#[test]
fn a_header_is_silent_whatever_is_inside_it() {
    let imported = read(&format!(
        r"{{\header {{\shp{{\*\shpinst{{\shptxt box\par}}{{\sp{{\sn pib}}{{\sv {{\pict\pngblip {}}}}}}}}}}}{{\object{{\result object}}}}{{\upr{{a}}{{\*\ud{{b}}}}}}\par}}text\par",
        png_hex()
    ));
    assert_eq!(body(&imported), "paragraph\n  \"text\"");
    assert!(imported.images.is_empty());
}

#[test]
fn a_floating_picture_is_read_once_and_the_filling_of_a_shape_is_not() {
    let png = png_hex();
    let imported = read(&format!(
        r"a{{\shp{{\*\shpinst\shpleft0{{\sp{{\sn shapeType}}{{\sv 75}}}}{{\sp{{\sn pib}}{{\sv {{\pict\pngblip {png}}}}}}}}}{{\shprslt\par{{\pict\pngblip {png}}}\par}}}}b\par{{\shp{{\*\shpinst{{\sp{{\sn fillBlip}}{{\sv {{\pict\pngblip {png}}}}}}}{{\shptxt inside\par}}}}{{\shprslt inside\par}}}}\par"
    ));
    assert_eq!(
        body(&imported),
        "paragraph\n  \"a\"\nimage src=\"assets/img001.png\" alt=\"\"\nparagraph\n  \"b\"\nparagraph\n  \"inside\""
    );
    assert_eq!(imported.images.len(), 1);
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn the_description_of_a_picture_is_its_alternative_text() {
    let imported = read(&format!(
        r"{{\pict{{\*\picprop{{\sp{{\sn wzDescription}}{{\sv Il lago \'e8 blu}}}}{{\sp{{\sn wzName}}{{\sv Name}}}}}}\pngblip {}}}\par",
        png_hex()
    ));
    assert_eq!(body(&imported), "image src=\"assets/img001.png\" alt=\"Il lago è blu\"");
}

#[test]
fn lists_as_wordpad_writes_them() {
    check(
        r"\pard{\pntext\f0\'B7\tab}{\*\pn\pnlvlblt\pnf0\pnindent0{\pntxtb\'B7}}\fi-360\li720 a\par{\pntext\f0\'B7\tab}b\par\pard{\pntext\f0 1.\tab}{\*\pn\pnlvlbody\pnf0\pnindent0\pnstart1\pndec{\pntxta.}}\fi-360\li720 c\par{\pntext\f0 2.\tab}d\par\pard end\par",
        r#"
bulletList
  listItem
    paragraph
      "a"
  listItem
    paragraph
      "b"
orderedList
  listItem
    paragraph
      "c"
  listItem
    paragraph
      "d"
paragraph
  "end""#,
    );
}

#[test]
fn a_heading_is_known_by_the_name_of_its_style_too() {
    let src = r"{\rtf1\ansi{\stylesheet{\s0 Normal;}{\s1\b heading 1;}{\s2 Heading 2,Titolo 2;}{\s3 heading;}{\s4\outlinelevel0 heading 3;}}\pard\s1\b One\par\pard\plain\s2 Two\par\pard\s3 Three\par\pard\s4 Four\par}";
    assert_eq!(
        body(&read_bytes(src.as_bytes())),
        "heading level=1\n  \"One\"\nheading level=2\n  \"Two\"\nparagraph\n  \"Three\"\nheading level=1\n  \"Four\""
    );
}

#[test]
fn highlighted_text_is_kept_and_the_color_0_is_none() {
    check(r"a {\highlight7 b} and \highlight3 c\highlight0  d\par", "paragraph\n  \"a \"\n  \"b\" {highlight}\n  \" and \"\n  \"c\" {highlight}\n  \" d\"");
}

#[test]
fn the_underline_of_a_link_is_not_the_authors() {
    check(
        r#"{\ul a} {\field{\*\fldinst HYPERLINK "https://e.org"}{\fldrslt {\cf2\ul b}}}\par"#,
        "paragraph\n  \"a\" {underline}\n  \" \"\n  \"b\" {link(https://e.org)}",
    );
}

#[test]
fn a_link_that_goes_on_in_the_next_paragraph_is_a_link_in_both() {
    check(
        r#"a {\field{\*\fldinst HYPERLINK "https://e.org"}{\fldrslt b\par c}} d\par"#,
        "paragraph\n  \"a \"\n  \"b\" {link(https://e.org)}\nparagraph\n  \"c\" {link(https://e.org)}\n  \" d\"",
    );
}

#[test]
fn a_link_to_a_bookmark_of_the_file_is_text() {
    let imported = read(r#"{\field{\*\fldinst HYPERLINK \\l "_Toc1"}{\fldrslt Chapter one}}\par"#);
    assert_eq!(body(&imported), "paragraph\n  \"Chapter one\"");
    assert!(imported.warnings.is_empty(), "{:?}", imported.warnings);
}

#[test]
fn no_break_spaces_are_kept() {
    check(r"10\~000 \'ab\'a0oui\~\'bb\par", "paragraph\n  \"10\\u{a0}000 «\\u{a0}oui\\u{a0}»\"");
}

#[test]
fn text_written_twice_for_old_readers_is_read_once_in_unicode() {
    check(r"{\upr{a?b}{\*\ud{\uc0 a\u233 b}}}\par", "paragraph\n  \"aéb\"");
}

#[test]
fn plain_goes_back_to_the_font_of_the_document() {
    let src = r"{\rtf1\ansi\ansicpg1252\deff0{\fonttbl{\f0\fcharset0 Arial;}{\f1\fcharset204 Arial Cyr;}}\f1 \'e8\plain \'e8\par}";
    assert_eq!(body(&read_bytes(src.as_bytes())), "paragraph\n  \"иè\"");
}

#[test]
fn the_first_row_of_a_table_is_its_header_and_does_not_keep_the_bold_of_one() {
    check(
        r"\trowd\cellx3000\cellx6000\pard\intbl{\b A}\cell{\b B} c\cell\row\trowd\cellx3000\cellx6000\pard\intbl{\b 1}\cell 2\cell\row\pard end\par",
        r#"
table
  tableRow
    tableHeader
      paragraph
        "A"
    tableHeader
      paragraph
        "B" {bold}
        " c"
  tableRow
    tableCell
      paragraph
        "1" {bold}
    tableCell
      paragraph
        "2"
paragraph
  "end""#,
    );
}

#[test]
fn a_list_between_two_quotations_stays_between_them() {
    check(
        r"{\stylesheet{\s8 Quote;}}{\*\listtable{\list{\listlevel\levelnfc23{\leveltext\'01\'b7;}{\levelnumbers;}}\listid1}}{\*\listoverridetable{\listoverride\listid1\ls1}}\pard\s8 a\par\pard\ls1 b\par\pard\s8 c\par",
        r#"
blockquote
  paragraph
    "a"
bulletList
  listItem
    paragraph
      "b"
blockquote
  paragraph
    "c""#,
    );
}

#[test]
fn a_cell_has_lists_and_headings_like_the_body() {
    check(
        r"{\stylesheet{\s1 heading 1;}}{\*\listtable{\list{\listlevel\levelnfc0{\leveltext\'02\'00.;}{\levelnumbers\'01;}}\listid1}}{\*\listoverridetable{\listoverride\listid1\ls1}}\trowd\cellx1000\cellx2000\pard\intbl\ls1 one\par two\cell\pard\intbl\s1 Title\par\pard\intbl text\cell\row\pard\ls1 three\par",
        r#"
table
  tableRow
    tableHeader
      orderedList
        listItem
          paragraph
            "one"
        listItem
          paragraph
            "two"
    tableHeader
      heading level=1
        "Title"
      paragraph
        "text"
orderedList start=3
  listItem
    paragraph
      "three""#,
    );
}

// What is left out and what is read as text.

#[test]
fn headers_footers_information_fonts_and_unknown_destinations_are_not_text() {
    check(
        r"{\header header text}{\footer footer text}{\info{\title T}{\author A}}{\*\unknown hidden}{\stylesheet{\s1 Name;}}{\colortbl;\red0\green0\blue0;}visible\par",
        "paragraph\n  \"visible\"",
    );
}

#[test]
fn equations_are_read_as_text_and_told() {
    let imported = read(r"Eq: {\mmath{\*\moMath{\mr{\*\mrPr\mstyle}x+y}}{\mmathPict{\pict\wmetafile8 0102}}} end\par");
    assert_eq!(body(&imported), "paragraph\n  \"Eq: x+y end\"");
    assert_eq!(imported.warnings, [Warning::EquationsAsText]);
}

#[test]
fn text_that_a_shape_holds_is_kept() {
    check(
        r"{\shp{\*\shpinst{\sp{\sn x}{\sv 1}}{\shptxt Inside the shape\par}}}\par",
        "paragraph\n  \"Inside the shape\"",
    );
}

// Files that are not what they should be.

#[test]
fn a_file_that_is_not_rtf_is_an_error() {
    for bytes in [&b""[..], b"hello", b"{\\rt", b"<html>", b"PK\x03\x04", b"{\\pard}"] {
        assert_eq!(rtf::read(bytes, "a").unwrap_err(), Error::WrongFormat("RTF"), "{bytes:?}");
    }
}

#[test]
fn a_byte_order_mark_or_blank_lines_before_the_file_are_ignored() {
    let imported = read_bytes(b"\xEF\xBB\xBF\n\r\n{\\rtf1\\ansi hello\\par}");
    assert_eq!(body(&imported), "paragraph\n  \"hello\"");
}

#[test]
fn an_empty_document_has_one_empty_paragraph() {
    let imported = read_bytes(b"{\\rtf1}");
    assert_eq!(outline(&imported.document), "doc\n  paragraph");
}

#[test]
fn groups_left_open_or_closed_twice_are_recovered_and_told() {
    let open = read_bytes(b"{\\rtf1\\ansi {\\b bold {\\i both");
    assert_eq!(body(&open), "paragraph\n  \"bold \" {bold}\n  \"both\" {bold,italic}");
    assert_eq!(open.warnings.len(), 1);
    let closed = read_bytes(b"{\\rtf1\\ansi text}}}\\par more}");
    assert_eq!(body(&closed), "paragraph\n  \"text\"\nparagraph\n  \"more\"");
    assert_eq!(closed.warnings.len(), 1);
}

#[test]
fn bin_beyond_the_end_of_the_file_takes_what_is_left() {
    let imported = read_bytes(b"{\\rtf1\\ansi before\\par {\\pict\\pngblip\\bin99999 \x89PNG");
    assert_eq!(body(&imported), "paragraph\n  \"before\"");
}

#[test]
fn bin_data_that_looks_like_rtf_is_not_read_as_rtf() {
    // The six bytes after `\bin6 ` are `}\par{`: they are data, so `x` follows `a` and the `}` after it
    // closes the first group.
    let imported = read_bytes(b"{\\rtf1\\ansi a\\bin6 }\\par{x} b\\par}");
    assert_eq!(body(&imported), "paragraph\n  \"ax\"\nparagraph\n  \"b\"");
}

#[test]
fn ten_thousand_nested_groups_are_read_without_exhausting_the_stack() {
    let mut src = String::from("{\\rtf1\\ansi ");
    src.push_str(&"{\\b ".repeat(10_000));
    src.push_str("deep");
    src.push_str(&"}".repeat(10_000));
    src.push_str(" after\\par}");
    let imported = read_bytes(src.as_bytes());
    assert!(outline(&imported.document).contains("\"deep\""));
    assert!(outline(&imported.document).contains("after"));
}

#[test]
fn nested_footnotes_fields_and_tables_without_end_are_read() {
    let mut src = String::from("{\\rtf1\\ansi ");
    for _ in 0..5_000 {
        src.push_str("{\\footnote a {\\field{\\*\\fldinst HYPERLINK \"https://e.org\"}{\\fldrslt b ");
    }
    src.push_str("end");
    let imported = read_bytes(src.as_bytes());
    assert_eq!(imported.document.kind, NodeType::Doc);
    let mut tables = String::from("{\\rtf1\\ansi ");
    for i in 0..2_000 {
        tables.push_str(&format!("\\trowd\\itap{}\\cellx{}\\pard\\intbl\\itap{} x\\nestcell\\nestrow", i % 10, 1000 + i, i % 10));
    }
    read_bytes(tables.as_bytes());
}

/// A generator of numbers that is the same on every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

#[test]
fn damaged_files_never_panic_and_give_a_valid_document_or_not_rtf() {
    let originals = [golden_rtf("da-rtf"), golden_rtf("da-rtf-semplice"), data("textedit.rtf")];
    let mut rng = Lcg(7);
    let pieces: [&[u8]; 12] = [b"{", b"}", b"\\bin99999", b"\\trowd", b"\\cell", b"\\row", b"\\nestrow", b"\\field", b"\\footnote", b"\\pict", b"\\u-1", b"\\'"];
    for original in &originals {
        for _ in 0..150 {
            let mut bytes = original.clone();
            for _ in 0..1 + rng.below(8) {
                let at = rng.below(bytes.len());
                match rng.below(5) {
                    0 => bytes[at] = rng.next() as u8,
                    1 => bytes.truncate(at.max(8)),
                    2 => {
                        let end = (at + rng.below(200)).min(bytes.len());
                        bytes.drain(at..end);
                    }
                    3 => {
                        let piece = pieces[rng.below(pieces.len())];
                        bytes.splice(at..at, piece.iter().copied());
                    }
                    _ => {
                        let end = (at + rng.below(40)).min(bytes.len());
                        let copy: Vec<u8> = bytes[at..end].to_vec();
                        bytes.splice(at..at, copy);
                    }
                }
                if bytes.len() < 8 {
                    bytes = original.clone();
                }
            }
            match rtf::read(&bytes, "assets") {
                Ok(imported) => validate(&imported.document).unwrap(),
                Err(e) => assert_eq!(e, Error::WrongFormat("RTF")),
            }
        }
    }
}

#[test]
fn random_bytes_after_the_header_never_panic() {
    let mut rng = Lcg(99);
    for _ in 0..300 {
        let mut bytes = b"{\\rtf1\\ansi ".to_vec();
        for _ in 0..rng.below(3000) {
            bytes.push(rng.next() as u8);
        }
        match rtf::read(&bytes, "assets") {
            Ok(imported) => validate(&imported.document).unwrap(),
            Err(e) => panic!("{e}"),
        }
    }
}

// What survives being saved as Markdown and opened again.

/// What Markdown cannot hold, taken out of a document: the alignment of a paragraph, the kind of
/// marker of an ordered list, the tables that have no header row get an empty one (a pipe table
/// needs a header), a picture is preceded by an empty paragraph, and a code block ends with a line break.
fn what_markdown_keeps(node: &Node) -> Node {
    let mut out = node.clone();
    out.content.clear();
    for child in &node.content {
        let mut child = what_markdown_keeps(child);
        if matches!(child.kind, NodeType::Paragraph | NodeType::Heading) {
            child.attrs.insert("textAlign", Value::Null);
        }
        if child.kind == NodeType::OrderedList {
            child.attrs.insert("type", Value::Null);
        }
        // Reading a fenced block gives its text with the line break before the closing fence.
        if child.kind == NodeType::CodeBlock {
            for text in &mut child.content {
                if let Some(t) = text.text.as_mut() {
                    t.push('\n');
                }
            }
        }
        if child.kind == NodeType::Image && matches!(node.kind, NodeType::Doc) {
            out.content.push(Node::new(NodeType::Paragraph));
        }
        if child.kind == NodeType::Table {
            let first_is_header = child.content.first().and_then(|r| r.content.first()).is_some_and(|c| c.kind == NodeType::TableHeader);
            if !first_is_header {
                let width = child.content.first().map_or(0, |r| r.content.len());
                let mut row = Node::new(NodeType::TableRow);
                for _ in 0..width {
                    let mut cell = Node::new(NodeType::TableHeader);
                    cell.content.push(Node::new(NodeType::Paragraph));
                    row.content.push(cell);
                }
                child.content.insert(0, row);
            }
        }
        out.content.push(child);
    }
    out
}

fn survives_markdown(doc: &Node) {
    let md = markdown::write(doc, None).unwrap();
    let back = markdown::read(&md, None).unwrap();
    let expected = what_markdown_keeps(doc);
    assert_eq!(outline(&back), outline(&expected), "markdown:\n{md}");
    assert_eq!(back, expected);
}

#[test]
fn the_files_that_applications_write_survive_markdown_except_for_what_it_cannot_hold() {
    survives_markdown(&read_bytes(&golden_rtf("da-rtf")).document);
    survives_markdown(&read_bytes(&golden_rtf("da-rtf-semplice")).document);
    survives_markdown(&read_bytes(&data("textedit.rtf")).document);
}

#[test]
fn text_with_links_lists_headings_code_and_quotations_survives_markdown_as_it_is() {
    let imported = read(&format!(
        "{LISTS}{STYLES}{{\\stylesheet{{\\s7 Source Code;}}{{\\s8 Quote;}}}}\\pard\\s1 Title\\par \\pard\\s2 Sub\\par \
         \\pard\\plain Some {{\\b bold}} {{\\i it}} {{\\ul under}} {{\\strike gone}} x{{\\super 2}} y{{\\sub 3}} and a \
         {{\\field{{\\*\\fldinst HYPERLINK \"https://e.org/x\"}}{{\\fldrslt link}}}}.\\par \
         \\pard\\ls3 one\\par \\pard\\ls3 two\\par \\pard\\ls1\\ilvl0 n1\\par \\pard\\ls1\\ilvl1 n1a\\par \\pard\\ls1\\ilvl0 n2\\par \
         \\pard\\plain\\s7 let x = 1;\\par \\pard\\plain\\s7 let y = 2;\\par \\pard\\plain\\s8 quoted\\par \\pard\\plain end\\par"
    ));
    survives_markdown(&imported.document);
}

#[test]
fn footnotes_survive_markdown_unless_they_have_a_line_break() {
    let imported = read(r"One{\footnote First {\i note}.} and two{\footnote Second}.\par");
    survives_markdown(&imported.document);
    // A line break in a note is a space after Markdown.
    let imported = read(r"One{\footnote a\par b}.\par");
    let back = markdown::read(&markdown::write(&imported.document, None).unwrap(), None).unwrap();
    assert_eq!(outline(&back).lines().last(), Some("    \"a b\""));
}

#[test]
fn merged_cells_and_lists_with_letters_do_not_survive_markdown() {
    // The pipe table has no spans, and an ordered list has no kind of marker.
    let imported = read(&format!(
        "{LISTS}\\trowd\\clmgf\\cellx3000\\clmrg\\cellx6000 \\pard\\intbl wide\\cell \\cell\\row \\pard\\ls1\\ilvl0 one\\par \\pard\\ls1\\ilvl1 a\\par"
    ));
    let doc = &imported.document;
    let back = markdown::read(&markdown::write(doc, None).unwrap(), None).unwrap();
    assert!(outline(doc).contains("colspan=2"));
    assert!(!outline(&back).contains("colspan"));
    assert!(outline(doc).contains("type=\"a\""));
    assert!(!outline(&back).contains("type="));
}
