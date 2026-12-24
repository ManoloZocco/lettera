//! A document written to Markdown and read again is the same document: what the user typed does not vanish, does not turn
//! into syntax and does not get characters that were not there.

#![allow(clippy::unwrap_used)]

use lettera_formats::markdown;
use lettera_model::{from_json, to_json};
use serde_json::{json, Value};

/// The text of the file, and the content of the first block read from it.
fn trip(block: Value) -> (String, Value) {
    let doc = from_json(&json!({"type": "doc", "content": [block]}).to_string()).unwrap();
    let md = markdown::write(&doc, None).unwrap();
    let back: Value = serde_json::from_str(&to_json(&markdown::read(&md, None).unwrap())).unwrap();
    (md, back["content"].clone())
}

fn text(text: &str, marks: &[&str]) -> Value {
    if marks.is_empty() {
        return json!({"type": "text", "text": text});
    }
    json!({"type": "text", "text": text, "marks": marks.iter().map(|m| json!({"type": m})).collect::<Vec<_>>()})
}

/// The runs of text with their marks sorted: the order in which two marks open is not part of the text.
fn runs(content: &Value) -> Vec<(String, Vec<String>)> {
    content
        .as_array()
        .unwrap()
        .iter()
        .map(|run| {
            let marks = run["marks"].as_array().map(Vec::as_slice).unwrap_or_default();
            let mut marks: Vec<String> = marks.iter().map(|m| m["type"].as_str().unwrap().to_owned()).collect();
            marks.sort();
            (run["text"].as_str().unwrap_or("<br>").to_owned(), marks)
        })
        .collect()
}

/// The text of a document, without what is around it.
fn assert_text_survives(typed: &str) {
    let (md, back) = trip(json!({"type": "paragraph", "content": [text(typed, &[])]}));
    let read: String = runs(&back[0]["content"]).into_iter().map(|(text, _)| text).collect();
    assert_eq!(read, typed, "{md}");
}

fn assert_survives(block_type: &str, content: Value) {
    let (md, back) = trip(json!({"type": block_type, "content": content}));
    assert_eq!(back.as_array().unwrap().len(), 1, "{md}");
    assert_eq!(back[0]["type"], block_type, "{md}");
    assert_eq!(runs(&back[0]["content"]), runs(&content), "{md}");
}

#[test]
fn text_that_looks_like_syntax_stays_text() {
    for s in [
        "Caro <nome>,", "<b>a</b>", "<a", "</p>", "<!-- a -->", "a<!-- b -->c", "x<y e y>z", "a <3 b", "&copy;", "&nbsp;", "&#65;",
        "a &lt; b", "a & b", "+", "-", "1.", "#", "##", "1) a", "10) a", "1. a", "- a", "# a", "> a", "file_di_prova.txt", "a*b*c", "[a](b)", "![a](b)", "[^1]", "C:\\Users\\io", "\\",
    ] {
        assert_survives("paragraph", json!([text(s, &[])]));
        assert_survives("heading", json!([text(s, &[])]));
    }
    // An address becomes a link, with the same text.
    for s in ["http://a.it/x_y_z", "vedi http://a.it/x_y_z ora", "(vedi https://a.it/b_c)", "http://a.it/_next/a", "http://a.it/x_(y)_z", "http://a.it/*a*/b",
        "mario_rossi@example.it", "(vedi mario_rossi@a.it)."] {
        assert_text_survives(s);
    }
    assert_survives("heading", json!([text("a #", &[])]));
    assert_survives("heading", json!([text("a", &[]), {"type": "hardBreak"}, text("b", &[])]));
}

#[test]
fn bold_italic_and_strike_survive_next_to_anything() {
    const MARKS: [&str; 3] = ["bold", "italic", "strike"];
    const TEXTS: [&str; 3] = ["a", "(a)", "bc"];
    let mut paragraphs = Vec::new();
    for code in 0..8 * 8 * 8 * 27 {
        let sets = [code % 8, code / 8 % 8, code / 64 % 8];
        if sets[0] == sets[1] || sets[1] == sets[2] {
            continue;
        }
        let texts = [code / 512 % 3, code / 1536 % 3, code / 4608];
        let run = |i: usize| {
            let marks: Vec<&str> = (0..3).filter(|bit| sets[i] >> bit & 1 == 1).map(|bit| MARKS[bit]).collect();
            text(TEXTS[texts[i]], &marks)
        };
        paragraphs.push(json!({"type": "paragraph", "content": [run(0), run(1), run(2)]}));
    }
    // Many paragraphs in a document: a document each takes ten times as long.
    for some in paragraphs.chunks(500) {
        let doc = from_json(&json!({"type": "doc", "content": some}).to_string()).unwrap();
        let md = markdown::write(&doc, None).unwrap();
        let back: Value = serde_json::from_str(&to_json(&markdown::read(&md, None).unwrap())).unwrap();
        let back = back["content"].as_array().unwrap();
        assert_eq!(back.len(), some.len());
        for ((read, written), line) in back.iter().zip(some).zip(md.split("\n\n")) {
            assert_eq!(runs(&read["content"]), runs(&written["content"]), "{line}");
        }
    }
}

#[test]
fn a_mark_survives_around_its_own_delimiters_and_spaces() {
    for (mark, s) in [
        ("superscript", "a b"), ("subscript", "a b"), ("superscript", "a^b"), ("superscript", "a*b"), ("subscript", "a~b"), ("highlight", "a=b"),
        ("highlight", "a==b"), ("strike", "a~b"), ("strike", "a~~b"), ("bold", "Nota:"), ("italic", "«ciao»"), ("bold", "😀"), ("bold", "è"),
    ] {
        assert_survives("paragraph", json!([text(s, &[mark]), text("testo", &[])]));
        assert_survives("paragraph", json!([text("testo", &[]), text(s, &[mark])]));
    }
}

#[test]
fn tildes_and_exclamation_marks_do_not_join_what_follows() {
    assert_survives("paragraph", json!([text("x y", &["strike"]), text("a", &["subscript"])]));
    assert_survives("paragraph", json!([text("b", &["subscript"]), text("~", &[])]));
    assert_survives("paragraph", json!([text("~", &[]), text("a", &["strike"])]));
    let link = json!({"type": "text", "text": "x", "marks": [{"type": "link", "attrs": {"href": "u"}}]});
    assert_survives("paragraph", json!([text("Guarda!", &[]), link]));
    let address = json!({"type": "text", "text": "http://a.it/*a*/_b_", "marks": [{"type": "link", "attrs": {"href": "http://a.it/*a*/_b_"}}]});
    assert_survives("paragraph", json!([address]));
}

#[test]
fn an_image_keeps_its_description_title_caption_and_address() {
    for (name, value) in [
        ("alt", "a]b"), ("alt", "a[b"), ("alt", "a\\"), ("alt", "a*b*"), ("alt", "<b>"), ("title", "a\"b"), ("title", "a\\"), ("caption", "a > b"),
        ("caption", "a &amp; b"), ("caption", "$& e $$"),
        ("alt", "_a_ b"), ("alt", "==a== $x$ {{k}} ~b~ ^c^"), ("alt", "&copy; x"), ("title", "&copy; x"),
        ("caption", "a \" b"),
    ] {
        let (md, back) = trip(json!({"type": "image", "attrs": {"src": "a.png", name: value}}));
        assert_eq!(back.as_array().unwrap().len(), 1, "no empty paragraph above the image: {md}");
        assert_eq!(back[0]["attrs"][name], value, "{md}");
    }
    for (src, written) in [("a b.png", "<a b.png>"), ("a(b.png", "<a(b.png>"), ("a)b.png", "<a)b.png>"), ("a(b).png", "a(b).png")] {
        let (md, back) = trip(json!({"type": "image", "attrs": {"src": "x", "relativeSrc": src}}));
        assert_eq!(md, format!("![]({written})"));
        assert_eq!(back[0]["type"], "image", "{md}");
    }
}

#[test]
fn a_code_block_gets_no_line_at_its_end() {
    for code in ["a", "a\nb", "```", "  a\n\n\n b", "\na"] {
        let (md, back) = trip(json!({"type": "codeBlock", "content": [text(code, &[])]}));
        assert_eq!(back[0]["content"][0]["text"], code, "{md}");
    }
}

#[test]
fn the_lines_of_a_cell_stay_apart() {
    let cell = |kind: &str, content: Value| json!({"type": "tableRow", "content": [{"type": kind, "content": content}]});
    let two = json!([{"type": "paragraph", "content": [text("a", &[]), {"type": "hardBreak"}, text("b", &[])]}, {"type": "paragraph", "content": [text("c", &[])]}]);
    let head = json!([{"type": "paragraph", "content": [text("H", &[])]}]);
    let (md, _) = trip(json!({"type": "table", "content": [cell("tableHeader", head), cell("tableCell", two)]}));
    assert!(md.contains("| a<br>b<br>c |"), "{md}");
}

#[test]
fn a_document_between_two_lines_is_not_its_frontmatter() {
    let line = json!({"type": "horizontalRule"});
    let doc = json!({"type": "doc", "content": [line, {"type": "paragraph", "content": [text("a: b", &[])]}, line]});
    let md = markdown::write(&from_json(&doc.to_string()).unwrap(), None).unwrap();
    let back: Value = serde_json::from_str(&to_json(&markdown::read(&md, None).unwrap())).unwrap();
    assert_eq!(back["content"].as_array().unwrap().len(), 3, "{md}");
}

#[test]
fn a_table_inside_a_cell_is_written_once() {
    let p = |s: &str| json!({"type": "paragraph", "content": [text(s, &[])]});
    let table = |rows: Vec<Vec<Vec<Value>>>| {
        let cell = |content: Vec<Value>| json!({"type": "tableCell", "content": content});
        let row = |cells: Vec<Vec<Value>>| json!({"type": "tableRow", "content": cells.into_iter().map(cell).collect::<Vec<_>>()});
        json!({"type": "table", "content": rows.into_iter().map(row).collect::<Vec<_>>()})
    };
    let inner = table(vec![vec![vec![p("uno")], vec![p("due")]], vec![vec![p("tre")], vec![table(vec![vec![vec![p("quattro")]]])]]]);
    let (md, _) = trip(table(vec![vec![vec![p("prima"), inner], vec![p("accanto")]], vec![vec![p("sotto")], vec![p("a|b")]]]));
    let lines: Vec<String> = md.lines().skip(2).map(|line| line.split_whitespace().collect::<Vec<_>>().join(" ")).collect();
    assert_eq!(lines, [r"| prima<br>uno \| due<br>tre \| quattro | accanto |", r"| sotto | a\|b |"]);
    let again = markdown::write(&markdown::read(&md, None).unwrap(), None).unwrap();
    assert_eq!(again, md);

    // The work does not double at every level.
    let deep = (0..18).fold(p("fondo"), |inside, _| table(vec![vec![vec![inside]]]));
    assert_eq!(trip(deep).0.matches("fondo").count(), 1);
}

#[test]
fn a_tab_stays_where_it_is() {
    let md = "a\tb\n\n&#9;rientro\n\n## Titolo\tuno\n\n-   voce&#9;uno\n    -   sotto\n\n> cit\tazione\n\n| x\ty | z |\n| --- | --- |\n| 1\t2 | 3 |";
    let read = |md: &str| to_json(&markdown::read(md, None).unwrap());
    let doc = read(md);
    for text in ["a\\tb", "\\trientro", "Titolo\\tuno", "voce\\tuno", "cit\\tazione", "x\\ty", "1\\t2"] {
        assert!(doc.contains(&format!("\"{text}\"")), "{text}: {doc}");
    }
    let written = markdown::write(&markdown::read(md, None).unwrap(), None).unwrap();
    assert_eq!(read(&written), doc, "{written}");
    // The end of a line in a paragraph with a tab is still only a space.
    let doc = read("a\tb\nc");
    assert!(doc.contains("a\\tb c") && !doc.contains("hardBreak"), "{doc}");
}

#[test]
fn a_reference_to_a_note_is_not_only_a_small_number() {
    let md = "Testo[^1] e x<sup>2</sup>.\n\n[^1]: La nota";
    let doc = markdown::read(md, None).unwrap();
    let json = to_json(&doc);
    assert!(json.contains("footnoteRef") && json.contains("superscript"), "{json}");
    let written = markdown::write(&doc, None).unwrap();
    assert!(written.starts_with("Testo[^1] e x^2^.") && written.contains("[^1]: La nota"), "{written}");
}
