//! The HTML of a document is read back as the same document. The comparison with the editor is
//! `oracle_md --compare-html`, in `lettera-golden`.

#![allow(clippy::unwrap_used)]

use lettera_formats::{html, markdown};
use lettera_model::{from_json, to_json};

#[test]
fn golden_documents_come_back_from_their_html() {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    let mut seen = 0;
    for folder in std::fs::read_dir(golden).unwrap().flatten() {
        let Ok(text) = std::fs::read_to_string(folder.path().join("attesi/documento.md")) else { continue };
        let doc = markdown::read(markdown::split_frontmatter(&text).1, None).unwrap();
        let back = html::to_document(&html::write(&doc)).unwrap();
        let (back, doc) = (to_json(&back), to_json(&doc));
        let difference = back.lines().zip(doc.lines()).find(|(a, b)| a != b);
        assert!(back == doc, "{:?}: {difference:?}", folder.file_name());
        seen += 1;
    }
    assert!(seen > 10, "{seen}");
}

#[test]
fn neighbors_share_their_marks_and_nothing_escapes_from_its_place() {
    let doc = from_json(
        r#"{"type":"doc","content":[{"type":"paragraph","content":[
            {"type":"text","text":"a<b","marks":[{"type":"bold"}]},
            {"type":"text","text":"c","marks":[{"type":"bold"},{"type":"italic"}]},
            {"type":"text","text":"d","marks":[{"type":"link","attrs":{"href":"javascript:alert(1)","title":"\"x\""}}]}
        ]}]}"#,
    )
    .unwrap();
    let html = html::write(&doc);
    assert!(html.starts_with("<p><strong>a&lt;b<em>c</em></strong><a "), "{html}");
    assert!(html.contains(r#"href="""#) && html.contains(r#"title="&quot;x&quot;""#), "{html}");
}

#[test]
fn in_a_page_the_numbers_of_the_notes_lead_to_the_notes_and_back() {
    let text = "Uno[^b] due[^a] tre[^b] quattro[^c].\n\n[^a]: Nota a\n\n[^b]: Nota b\n\n[^d]: Sola\n";
    let doc = markdown::read(text, None).unwrap();
    let page = html::Linked::new(&doc).write(&doc);
    for part in [
        // The second note, cited twice.
        r##"id="cite-2""##, r##"id="cite-2-2""##, r##"<a href="#note-2" role="doc-noteref">"##, r##"<a href="#cite-2" role="doc-backlink">"##,
        r##"id="cite-1""##, r##"<a href="#note-1" role="doc-noteref">"##, r##"id="note-3""##,
    ] {
        assert!(page.contains(part), "{part} is not in {page}");
    }
    // One that nobody cites, and one that is not there.
    assert_eq!((page.matches("doc-backlink").count(), page.matches("doc-noteref").count()), (2, 3), "{page}");
    let mut ids: Vec<&str> = page.split(" id=\"").skip(1).filter_map(|rest| rest.split('"').next()).collect();
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!((ids.len(), count), (6, 6), "{page}");
    // Without notes, a page is as the editor has it.
    let doc = markdown::read("# Uno\n\ndue^2^", None).unwrap();
    assert_eq!(html::Linked::new(&doc).write(&doc), html::write(&doc));
}
