//! HTML to document, tested against what the app does today.
//!
//! - `tests/data/oracle-html.json` holds frozen cases: an input (`k` its kind, `t` the text, `c` the
//!   folder of the document) and what the TypeScript of the app gave in WebKit: the document `d`, the
//!   sanitized HTML `s` for `sanitize` (the attacks are those of DOMPurify's own tests), or `error`. The
//!   test needs no WebKit. `scripts/oracolo/html.sh --fixture <file>` asks for the outputs again; the
//!   same script compares 10,000 generated documents per seed.
//! - The other tests are the cases of `sanitize.test.ts` and `markdown.test.ts` that the matrix of
//!   parity lists for this step, written for the Rust reader.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::PathBuf;

use lettera_formats::html::{self, steps, Source};
use lettera_formats::markdown;
use lettera_model::{to_json, validate, Node, NodeType};
use serde_json::Value;

fn data(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data").join(name);
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn frozen_cases_give_what_typescript_gave() {
    let cases = data("oracle-html.json");
    let cases = cases.as_array().unwrap();
    assert!(cases.len() >= 700, "the file should have at least 700 cases, it has {}", cases.len());
    let mut wrong = Vec::new();
    for (i, case) in cases.iter().enumerate() {
        let text = case["t"].as_str().unwrap();
        let source = match case["k"].as_str().unwrap() {
            "md" => Source::Markdown,
            "html" => Source::Html,
            "saved" => Source::Saved,
            "sanitize" => {
                if html::probe::sanitize(text) != case["s"].as_str().unwrap() {
                    wrong.push(format!("case {i} (sanitize): {text:?}"));
                }
                continue;
            }
            other => panic!("case {i}: unknown kind {other}"),
        };
        match (steps(source, text, case["c"].as_str()), case.get("error")) {
            (Err(_), Some(_)) => {}
            (Ok(got), None) => {
                let doc: Value = serde_json::from_str(&to_json(&got.doc)).unwrap();
                if doc != case["d"] || validate(&got.doc).is_err() {
                    wrong.push(format!("case {i} ({}): {text:?}", case["k"]));
                }
            }
            (Err(e), None) => wrong.push(format!("case {i}: Rust failed ({e}) and TypeScript did not: {text:?}")),
            (Ok(_), Some(_)) => wrong.push(format!("case {i}: TypeScript failed and Rust did not: {text:?}")),
        }
    }
    assert!(wrong.is_empty(), "cases that differ:\n{}", wrong.join("\n"));
}

fn sanitized(input: &str) -> String {
    steps(Source::Saved, input, None).unwrap().sanitized
}

// `src/lib/sanitize.test.ts`

#[test]
fn sanitize_strips_script_tags() {
    let output = sanitized("<p>Hello</p><script>alert(\"xss\")</script>");
    assert!(!output.contains("<script>"));
    assert_eq!(output, "<p>Hello</p>");
}

#[test]
fn sanitize_strips_event_handlers() {
    let output = sanitized("<img src=\"x\" onerror=\"alert(1)\">");
    assert!(!output.contains("onerror"));
    assert_eq!(output, "<img src=\"x\">");
}

#[test]
fn sanitize_allows_legitimate_markdown_like_tags() {
    let input = "<h1>Title</h1><p>Paragraph with <b>bold</b> and <i>italics</i>.</p>";
    assert_eq!(sanitized(input), input);
}

#[test]
fn sanitize_allows_links_with_safe_hrefs() {
    let input = "<a href=\"https://example.com\">Link</a>";
    assert_eq!(sanitized(input), input);
}

#[test]
fn sanitize_keeps_the_number_an_ordered_list_starts_from() {
    assert_eq!(sanitized("<ol start=\"7\"><li>Sette</li></ol>"), "<ol start=\"7\"><li>Sette</li></ol>");
}

#[test]
fn sanitize_strips_javascript_links() {
    assert!(!sanitized("<a href=\"javascript:alert(1)\">Link</a>").contains("javascript:"));
}

#[test]
fn sanitize_preserves_table_appearance_custom_properties() {
    let input = "<table style=\"--table-padding: 16px; --table-border-color: #ff0000\" data-border-style=\"none\"><tbody><tr><td>Cell</td></tr></tbody></table>";
    let output = sanitized(input);
    assert!(output.contains("--table-padding: 16px"));
    assert!(output.contains("data-border-style=\"none\""));
}

#[test]
fn sanitize_keeps_import_image_placeholders_and_drops_active_content_around_them() {
    let input = "<p><img src=\"__IMPORT_IMG__image1.png\" alt=\"Fig\" onerror=\"alert(1)\"></p>\
                 <iframe src=\"https://example.com\"></iframe>\
                 <table><tfoot><tr><td>Totale</td></tr></tfoot></table>";
    let output = sanitized(input);
    assert!(output.contains("src=\"__IMPORT_IMG__image1.png\""));
    assert!(output.contains("alt=\"Fig\""));
    assert!(!output.contains("onerror"));
    assert!(!output.contains("iframe"));
    assert!(output.contains("<td>Totale</td>"));
}

// `sanitizeStoredHtml` in `src/lib/markdown.test.ts`

#[test]
fn stored_html_strips_script_elements() {
    let out = sanitized("<p>ok</p><script>window.x=1</script>");
    assert!(out.contains("<p>ok</p>"));
    assert!(!out.to_lowercase().contains("<script"));
}

#[test]
fn stored_html_strips_inline_event_handlers() {
    assert!(!sanitized("<img src=\"a.png\" onerror=\"window.x=1\">").to_lowercase().contains("onerror"));
}

#[test]
fn stored_html_preserves_formatting_and_editor_data_attributes() {
    let out = sanitized("<p data-text-align=\"center\"><strong>hi</strong></p>");
    assert!(out.contains("<strong>hi</strong>"));
    assert!(out.contains("data-text-align=\"center\""));
}

#[test]
fn stored_html_blank_input_gives_an_empty_string() {
    assert_eq!(sanitized("   "), "");
}

// `markdownToHtml`, `markdownToRichTab` and `resolveImagePaths` in `src/lib/markdown.test.ts`

fn markdown_steps(md: &str, folder: Option<&str>) -> html::Steps {
    steps(Source::Markdown, md, folder).unwrap()
}

#[test]
fn markdown_strips_event_handlers_javascript_links_and_scripts() {
    let handlers = markdown_steps("<img src=\"x\" onerror=\"alert(1)\">", None).sanitized;
    assert!(!handlers.contains("onerror"));
    let links = markdown_steps("[x](javascript:alert(1))", None).sanitized;
    assert!(!links.contains("javascript:"));
    let scripts = markdown_steps("<script>alert(1)</script>\n\ntext", None).sanitized;
    assert!(!scripts.contains("<script"));
}

#[test]
fn markdown_rich_tab_renders_the_body_without_the_frontmatter() {
    let got = markdown_steps("---\ntitle: Nota\n---\n\n# Titolo", Some("/notes"));
    assert!(got.final_html.contains("<h1>Titolo</h1>"));
    assert!(!got.final_html.contains("title: Nota"));
    let doc = markdown::read("---\ntitle: Nota\n---\n\n# Titolo", Some("/notes")).unwrap();
    assert!(!to_json(&doc).contains("Nota"));
}

#[test]
fn markdown_rich_tab_resolves_relative_image_paths_against_the_folder() {
    let got = markdown_steps("![logo](img/logo.png)", Some("/notes"));
    assert!(got.final_html.contains("src=\"localfile://localhost/notes/img/logo.png\""));
}

#[test]
fn image_placeholder_metadata_survives_the_comment_and_the_sanitizer() {
    let md = "![]()<!-- img:{\"placeholder\":true,\"phWidth\":800,\"phHeight\":450} -->";
    let resolved = markdown_steps(md, Some("/docs/mydoc")).final_html;
    assert!(resolved.contains("data-placeholder=\"true\""));
    assert!(resolved.contains("data-ph-width=\"800\""));
    assert!(resolved.contains("data-ph-height=\"450\""));
}

#[test]
fn remote_https_image_sources_are_left_alone() {
    let resolved = markdown_steps("![alt](https://example.com/photo.png)", Some("/docs/mydoc")).final_html;
    assert!(resolved.contains("src=\"https://example.com/photo.png\""));
    assert!(!resolved.contains("data-relative-src"));
}

#[test]
fn relative_asset_paths_become_localfile_urls() {
    let resolved = markdown_steps("![alt](assets/photo.png)", Some("/docs/mydoc")).final_html;
    assert!(resolved.contains("localfile://"));
    assert!(resolved.contains("data-relative-src=\"assets/photo.png\""));
}

#[test]
fn image_width_preset_and_caption_survive_the_resolving_of_paths() {
    let md = "![alt](assets/photo.png)<!-- img:{\"width\":80,\"widthPreset\":\"wide\",\"caption\":\"hello\"} -->";
    let resolved = markdown_steps(md, Some("/docs/mydoc")).final_html;
    assert!(resolved.contains("data-width=\"80\""));
    assert!(resolved.contains("data-width-preset=\"wide\""));
    assert!(resolved.contains("data-caption=\"hello\""));
}

#[test]
fn the_public_functions_give_valid_documents() {
    let from_html = html::to_document("<h1>Title</h1><p>Text with <b>bold</b>.</p><script>x</script>").unwrap();
    assert!(validate(&from_html).is_ok());
    let from_markdown = markdown::read("# Title\n\nText with **bold**.", None).unwrap();
    assert!(validate(&from_markdown).is_ok());
    assert_eq!(to_json(&from_html), to_json(&from_markdown));
}

/// WebKit nests up to 512 elements and makes siblings of the deeper ones: no text is too deep to open.
#[test]
fn elements_nest_up_to_the_depth_of_webkit() {
    fn quotes(node: &Node) -> usize {
        usize::from(node.kind == NodeType::Blockquote) + node.content.iter().map(quotes).max().unwrap_or(0)
    }
    for (levels, kept) in [(100, 100), (510, 510), (511, 510), (3000, 510)] {
        let doc = html::to_document(&("<blockquote>".repeat(levels) + "x")).unwrap();
        assert_eq!(quotes(&doc), kept, "{levels} levels");
        assert!(validate(&doc).is_ok());
    }
    let divs = html::to_document(&("<div>".repeat(3000) + "x")).unwrap();
    assert_eq!(to_json(&divs), to_json(&html::to_document("<p>x</p>").unwrap()));
    // Every list directly inside a list moves into the item before it, which makes a level more.
    assert!(html::to_document(&"<ul><li>a</li>".repeat(600)).is_ok());
}
