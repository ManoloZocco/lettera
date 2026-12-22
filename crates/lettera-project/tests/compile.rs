//! The cases of the choice of chapters of `src/lib/compile.test.ts`, that of `compilePrintLayout` of
//! `src/lib/print.test.ts`, and what has no case there.

#![allow(clippy::unwrap_used)]

use lettera_project::binder::Manifest;
use lettera_project::compile::{
    count_words, flatten, html_page, markdown, print_layout, saved_choice, selection, Config, Document,
};
use lettera_project::json::Json;
use lettera_project::Error;

fn chosen(saved_order: &[&str], saved_selected: &[&str]) -> (Vec<&'static str>, Vec<&'static str>) {
    let ids = ["a.md", "b.md", "c.md"];
    let fixed = |s: &[&str]| -> Vec<&'static str> {
        s.iter().map(|x| *ids.iter().find(|i| *i == x).unwrap_or(&"x.md")).collect()
    };
    let got = selection(&ids, &fixed(saved_order), &fixed(saved_selected));
    (got.order, got.selected)
}

#[test]
fn with_nothing_saved_takes_them_all_in_the_order_of_the_project() {
    assert_eq!(chosen(&[], &[]), (vec!["a.md", "b.md", "c.md"], vec!["a.md", "b.md", "c.md"]));
}

#[test]
fn keeps_the_order_and_the_choice_of_last_time() {
    assert_eq!(chosen(&["c.md", "a.md", "b.md"], &["a.md"]), (vec!["c.md", "a.md", "b.md"], vec!["a.md"]));
}

#[test]
fn puts_at_the_end_already_chosen_a_chapter_written_later() {
    assert_eq!(chosen(&["b.md", "a.md"], &["a.md"]), (vec!["b.md", "a.md", "c.md"], vec!["a.md", "c.md"]));
}

#[test]
fn leaves_out_the_chapters_that_are_gone() {
    assert_eq!(chosen(&["x.md", "b.md", "a.md", "c.md"], &[]).0, ["b.md", "a.md", "c.md"]);
}

#[test]
fn reads_the_saved_choice_of_a_manifest() {
    let read = |config: &str| saved_choice(&Manifest::parse(&format!("{{\"compileConfig\":{config}}}")).unwrap());
    let strings = |s: &[&str]| s.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    assert_eq!(read(r#"{"docOrder":["a"],"selectedDocIds":"bc"}"#), Ok((strings(&["a"]), strings(&["b", "c"]))));
    assert_eq!(read("null"), Ok((Vec::new(), Vec::new())));
    assert_eq!(read(r#"{"docOrder":5}"#), Err(Error::NotAList("docOrder")));
}

#[test]
fn maps_the_compile_settings_to_the_printed_page() {
    let config = Config {
        margins: "wide".to_owned(),
        line_spacing: "double".to_owned(),
        font_size_pt: Some(Json::Number(14.0)),
        ..Config::default()
    };
    let layout = print_layout(&config);
    assert_eq!(
        (layout.margin, layout.font_family.as_str(), layout.font_size_pt, layout.line_height),
        ("1.3in", "'Literata', Georgia, serif", Some(Json::Number(14.0)), 2.0)
    );
}

fn chapter(title: &str, text: Option<&str>) -> Document {
    let manifest =
        Manifest::parse(&format!("{{\"tree\":[{{\"id\":\"i\",\"type\":\"file\",\"path\":\"{title}.md\",\"title\":\"{title}\"}}]}}"))
            .unwrap();
    let item = flatten(&manifest).unwrap()[0];
    Document::new(item, text.map(str::to_owned)).unwrap()
}

#[test]
fn a_chapter_counts_its_words_and_says_if_it_is_missing() {
    assert_eq!(count_words(" uno\u{a0}due\u{feff}tre\u{85}ancora\n "), 3);
    let there = chapter("Uno", Some("# C'era una volta"));
    assert_eq!((there.word_count, there.missing, there.id.as_str()), (4, false, "i"));
    assert!(chapter("Due", None).missing);
}

#[test]
fn joins_the_chapters_in_markdown() {
    let documents = [chapter("Zero", None), chapter("Uno", Some("a")), chapter("Due", Some("b"))];
    // The separator comes also before the first chapter printed when an earlier one is missing.
    assert_eq!(
        markdown(&documents, &Config::default()).unwrap(),
        "\n\n---\n\n\n# Uno\n\n\na\n\n\n---\n\n\n# Due\n\n\nb"
    );
    let plain = Config { separator: "extraSpace".to_owned(), auto_heading: false, ..Config::default() };
    assert_eq!(markdown(&documents[1..], &plain).unwrap(), "a\n\n\n\n\nb");
    let impossible = Config { heading_level: -1.0, ..Config::default() };
    assert_eq!(markdown(&documents, &impossible), Err(Error::HeadingLevel));
}

#[test]
fn builds_a_page_with_the_title_escaped() {
    let page = html_page("<p>{x}</p>", "Il <mare> & \"l'onda\"", &Config::default());
    assert!(page.starts_with("<!DOCTYPE html>\n<html lang=\"en\">"));
    assert!(page.contains("<title>Il &lt;mare&gt; &amp; &quot;l&#39;onda&quot;</title>"));
    assert!(page.contains("@page { margin: 1in; }"));
    assert!(page.contains("font-size: 11pt;\n      line-height: 1.6;"));
    assert!(page.ends_with("<body>\n<p>{x}</p>\n</body>\n</html>"));
}
