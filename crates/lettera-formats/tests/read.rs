//! Reading Markdown up to HTML (`markdown::to_unsanitized_html`, the port of marked 17.0.6 with
//! Lettera's extensions) is the same, byte for byte, as in today's app.
//!
//! The data is frozen, so the test does not need bun:
//! - `tests/dati/oracolo-leggi.json`: 226 documents (46 cases written by hand, one for each corner
//!   the port imitates; the rest from the three generators of `lettera-golden`) with the HTML that
//!   `marked.parse` gives in `src/lib/markdown.ts`;
//! - `tests/dati/oracolo-leggi-golden.json`: the HTML of the `.md` files of the `tests/golden/`
//!   corpus (for files larger than 100 KB, the novel, only length and FNV-1a fingerprint).
//!
//! To regenerate them and to try ten thousand documents per seed: `scripts/oracolo/leggi.sh` (see
//! `tests/golden/README.md`).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use lettera_formats::markdown::{to_unsanitized_html, MarkedError};
use serde_json::Value;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn load(name: &str) -> Vec<Value> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/dati")
        .join(name);
    let v: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    v.as_array().unwrap().clone()
}

/// The 64-bit FNV-1a fingerprint (the same as in `oracolo_leggi`).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3)
    })
}

#[test]
fn frozen_cases_produce_the_same_html_as_typescript() {
    let entries = load("oracolo-leggi.json");
    assert!(
        entries.len() >= 200,
        "at least 200 cases are required, there are {}",
        entries.len()
    );
    let mut different = Vec::new();
    for (i, v) in entries.iter().enumerate() {
        let md = v["md"].as_str().unwrap();
        let expected = v["html"].as_str().unwrap();
        match to_unsanitized_html(md) {
            Ok(html) if html == expected => {}
            _ => different.push(i),
        }
    }
    assert!(
        different.is_empty(),
        "cases with HTML different from the TS one: {different:?}"
    );
}

#[test]
fn golden_corpus_documents_produce_the_same_html_as_typescript() {
    let entries = load("oracolo-leggi-golden.json");
    assert!(entries.len() >= 14, "the corpus has at least 14 documents");
    let mut different = Vec::new();
    for v in &entries {
        let name = v["nome"].as_str().unwrap();
        let md = String::from_utf8_lossy(&fs::read(root().join(name)).unwrap()).into_owned();
        let html = to_unsanitized_html(&md).unwrap();
        let same = match v.get("html").and_then(Value::as_str) {
            Some(expected) => html == expected,
            None => {
                html.len() as u64 == v["byte"].as_u64().unwrap()
                    && format!("{:016x}", fnv1a(html.as_bytes())) == v["fnv"].as_str().unwrap()
            }
        };
        if !same {
            different.push(name.to_owned());
        }
    }
    assert!(
        different.is_empty(),
        "documents with HTML different from the TS one: {different:?}"
    );
}

/// Runs `f` in a thread with the stack that the depth cap (100 levels) requires: about 4 KB per
/// level in release, 40 KB in debug. A recursion without a cap would blow it.
fn with_measured_stack<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    let stack = if cfg!(debug_assertions) {
        16 * 1024 * 1024
    } else {
        1024 * 1024
    };
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(f)
        .unwrap()
        .join()
        .unwrap()
}

#[test]
fn too_deep_nesting_is_an_error_and_does_not_overflow_the_stack() {
    // marked, on these texts, would overflow the JavaScript stack (or nearly): here the depth cap
    // stops them with a typed error.
    let list: String = (0..300)
        .map(|i| format!("{}- a\n", "  ".repeat(i)))
        .collect();
    let cases = [
        ">".repeat(300) + " x",
        "- ".repeat(300) + "x",
        "> - ".repeat(150) + "x",
        list,
        "*a ".repeat(300) + &"*".repeat(300),
        "<div>".repeat(300),
        "::: layout-row\n".repeat(300) + &":::\n".repeat(300),
        "> [!note]\n".to_owned() + &"> > [!note]\n".repeat(300),
        "> ".repeat(120) + "x",
    ];
    let mut errors = 0;
    for (i, md) in cases.into_iter().enumerate() {
        let result = with_measured_stack(move || to_unsanitized_html(&md).map(|h| h.len()));
        // Ok is fine (a nesting that does not recurse), a crash is not.
        if let Err(e) = result {
            assert!(matches!(e, MarkedError::TooDeeplyNested), "case {i}: {e}");
            errors += 1;
        }
    }
    assert!(
        errors >= 5,
        "deeply nested texts should almost all be errors, got {errors}"
    );
}

#[test]
fn modest_nesting_is_not_an_error() {
    // The cap does not touch real documents: 40 blockquotes, 40 lists, 40 nested emphases.
    let blockquotes = "> ".repeat(40) + "x";
    let lists: String = (0..40)
        .map(|i| format!("{}- a\n", "  ".repeat(i)))
        .collect();
    let emphasis = "*a ".repeat(40) + &"*".repeat(40);
    for md in [blockquotes, lists, emphasis] {
        with_measured_stack(move || to_unsanitized_html(&md).unwrap());
    }
}

#[test]
fn invalid_unicode_becomes_the_replacement_character_without_errors() {
    // A `&str` has no lone surrogates, but the port produces them inside (by cutting an emoji in
    // half): the output is always valid text.
    for md in [
        "\\😀",
        "a\\😀b",
        "😀*a*😀",
        "[😀](😀)",
        "`😀`",
        "<😀>",
        "http://😀.it",
    ] {
        assert!(to_unsanitized_html(md).is_ok(), "{md:?}");
    }
}

#[test]
fn the_novel_converts_in_reasonable_time() {
    // The real cap (50 ms, in release) is measured by `misura_leggi`; here it is enough that one
    // pass is not quadratic, even in debug: a wide margin, only to notice it.
    let md = fs::read_to_string(root().join("tests/golden/romanzo-150k/sorgente.md")).unwrap();
    let start = std::time::Instant::now();
    let html = to_unsanitized_html(&md).unwrap();
    assert!(html.len() > md.len() / 2);
    assert!(
        start.elapsed().as_secs() < 20,
        "too slow: {:?}",
        start.elapsed()
    );
}

#[test]
fn time_grows_like_the_text() {
    // A very long list and paragraph, and headings with no blank lines in between: as long as a
    // failed rule, or the search for the next blank line, cost as much as the remaining text, in debug
    // it took minutes (in release up to 3.5 s; now about 30 ms).
    let list: String = (0..6000)
        .map(|i| format!("- voce {i} con un po' di testo e *enfasi*\n"))
        .collect();
    let paragraph: String = (0..3000)
        .map(|i| format!("parola{i} *enfasi{i}* e [link](https://a.it/{i}) "))
        .collect();
    let headings: String = (0..6000)
        .map(|i| format!("## Titolo {i}\nTesto {i} con qualche parola.\n"))
        .collect();
    let start = std::time::Instant::now();
    assert_eq!(
        to_unsanitized_html(&headings)
            .unwrap()
            .matches("<h2>")
            .count(),
        6000
    );
    assert_eq!(
        to_unsanitized_html(&list).unwrap().matches("<li>").count(),
        6000
    );
    assert_eq!(
        to_unsanitized_html(&paragraph)
            .unwrap()
            .matches("<a ")
            .count(),
        3000
    );
    assert!(
        start.elapsed().as_secs() < 20,
        "too slow: {:?}",
        start.elapsed()
    );
}

// The cases of `src/lib/markdown.test.ts` (`describe('markdownToHtml')`) that concern only the
// conversion by marked, with the same texts and the same assertions (`toContain`) on the HTML of
// `to_unsanitized_html`. Sanitization (DOMPurify) and the round trip with `htmlToMarkdown` are
// other steps, and the matrix entries that concern them stay open.

fn html(md: &str) -> String {
    to_unsanitized_html(md).unwrap()
}

#[test]
fn vitest_renders_basic_markdown() {
    let h = html("# Title\n\n**Bold** and *italics*.");
    assert!(
        h.contains("<h1>Title</h1>")
            && h.contains("<strong>Bold</strong>")
            && h.contains("<em>italics</em>")
    );
}

#[test]
fn vitest_checkboxes_become_task_items() {
    let h = html("- [x] Fatto\n- [ ] Da fare");
    for s in [
        "data-type=\"taskList\"",
        "data-type=\"taskItem\"",
        "data-checked=\"true\"",
        "data-checked=\"false\"",
        "Fatto",
        "Da fare",
    ] {
        assert!(h.contains(s), "missing {s}");
    }
}

#[test]
fn vitest_checkboxes_in_a_nested_list_stay_at_their_level() {
    let h = html("1. Passo\n   - [x] Sotto-task fatto\n   - [ ] Sotto-task da fare");
    assert_eq!(h.matches("data-type=\"taskItem\"").count(), 2);
    assert!(h.contains("data-checked=\"true\"") && h.contains("data-checked=\"false\""));
}

#[test]
fn vitest_callouts() {
    let h = html("> [!info]\n> This is a callout");
    assert!(
        h.contains("data-type=\"callout\"")
            && h.contains("data-callout-type=\"info\"")
            && h.contains("This is a callout")
    );
    let h = html("> [!warning] Attenzione\n> Rischio di overflow.");
    for s in [
        "data-type=\"callout\"",
        "data-callout-type=\"warning\"",
        "Attenzione",
        "Rischio di overflow.",
    ] {
        assert!(h.contains(s), "missing {s}");
    }
    assert!(!h.contains("[!warning]"));
    let h = html("> [!info]\n> Testo **grassetto**, *corsivo*, `codice` e $E = mc^2$.");
    for s in [
        "<strong>grassetto</strong>",
        "<em>corsivo</em>",
        "<code>codice</code>",
        "data-type=\"math-inline\"",
    ] {
        assert!(h.contains(s), "missing {s}");
    }
}

#[test]
fn vitest_math() {
    let h = html("$$\nE = mc^2\n$$");
    assert!(h.contains("data-type=\"math-block\"") && h.contains("E = mc^2"));
}

#[test]
fn vitest_superscript_subscript_and_strikethrough() {
    assert!(html("E = mc^2^").contains("<sup>2</sup>"));
    assert!(html("H~2~O").contains("<sub>2</sub>"));
    let h = html("~~barrato~~");
    assert!(h.contains("<del>barrato</del>") && !h.contains("<sub>"));
}

#[test]
fn vitest_footnotes() {
    let h = html("Testo[^1].\n\n[^1]: Questa è la nota.");
    assert!(h.contains("data-footnote-content") && !h.contains("<ol>") && !h.contains("<li>"));

    let h = html("Testo di rischio[^rischio].\n\n[^rischio]: Nota di rischio alto.");
    for s in [
        "data-footnote-ref",
        "data-footnote-content",
        "Nota di rischio alto.",
        "lettera-footnote-ref\">1<",
        "lettera-footnote-back\">1. <",
    ] {
        assert!(h.contains(s), "missing {s}");
    }
    assert!(!h.contains("[^rischio]") && !h.contains("NaN"));

    let h =
        html("Testo[^1].\n\n[^1]: Nota con **grassetto**, `codice` e [link](https://example.com).");
    for s in [
        "<strong>grassetto</strong>",
        "<code>codice</code>",
        "<a href=\"https://example.com\">link</a>",
    ] {
        assert!(h.contains(s), "missing {s}");
    }
    assert!(!h.contains("**grassetto**"));

    let h = html("A[^1] e B[^2].\n\n[^1]: Prima nota.\n[^2]: Seconda nota.");
    assert!(
        h.contains("data-footnote-id=\"fn-loaded-1\"")
            && h.contains("data-footnote-id=\"fn-loaded-2\"")
    );
    assert!(h.matches("data-footnote-content").count() >= 2);
}

#[test]
fn vitest_highlight_with_formatting_inside() {
    let h = html("==testo con **grassetto** e *corsivo*==");
    assert!(
        h.contains("<mark>")
            && h.contains("<strong>grassetto</strong>")
            && h.contains("<em>corsivo</em>")
    );
}

#[test]
fn vitest_tables() {
    let h = html("| A | B |\n|---|---|\n| 1 | 2 |");
    assert!(h.contains("<table>") && h.contains("<th>") && h.contains("<td>"));
}

#[test]
fn vitest_variables() {
    assert!(html("Ciao {{nome}}, come stai?")
        .contains("<span data-type=\"variable\" data-key=\"nome\"></span>"));
}

#[test]
fn vitest_layout_blocks() {
    let h = html("::: layout-row\n::: layout-column {width=\"50%\"}\nLeft\n:::\n::: layout-column {width=\"50%\"}\nRight\n:::\n:::");
    for s in [
        "data-type=\"layout-row\"",
        "data-type=\"layout-column\"",
        "data-width=\"50%\"",
        "Left",
        "Right",
    ] {
        assert!(h.contains(s), "missing {s}");
    }
}

#[test]
fn vitest_mermaid() {
    let h = html("```mermaid\ngraph TD\n  A --> B\n```");
    assert!(h.contains("data-type=\"mermaid-diagram\"") && h.contains("graph TD"));
}
