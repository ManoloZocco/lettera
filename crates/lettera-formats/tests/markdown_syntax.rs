//! A file that is read and written again: the syntax that only this editor has, and what is nested. What matters is the
//! file, and that a second turn changes nothing.

#![allow(clippy::unwrap_used)]

use lettera_formats::markdown;
use lettera_model::{to_json, Node};
use serde_json::Value;

fn read(md: &str) -> Node {
    markdown::read(md, None).unwrap()
}

/// How many blocks of a type there are.
fn count(md: &str, name: &str) -> usize {
    fn within(node: &Value, name: &str) -> usize {
        let children = node["content"].as_array().map(Vec::as_slice).unwrap_or_default();
        usize::from(node["type"] == name) + children.iter().map(|child| within(child, name)).sum::<usize>()
    }
    within(&serde_json::from_str(&to_json(&read(md))).unwrap(), name)
}

#[track_caller]
fn becomes(md: &str, written: &str) {
    let once = markdown::write(&read(md), None).unwrap();
    assert_eq!(once, written);
    assert_eq!(markdown::write(&read(&once), None).unwrap(), once);
}

#[track_caller]
fn stays(md: &str) {
    becomes(md, md);
}

#[test]
fn the_syntax_of_the_editor_stays() {
    for md in [
        "Ciao {{nome}}, come stai?",
        "In grassetto: **{{titolo}}**.",
        "| A          |\n| ---------- |\n| {{autore}} |",
        "Formula $e^{i\\pi} + 1 = 0$ qui.",
        "$$\n\\mathbf{F} = m\\mathbf{a}\n$$",
        "$$\n\\begin{aligned}\na &= b \\\\\nc &= d\n\\end{aligned}\n$$",
        "```mermaid\ngraph TD\n  A --> B\n```",
        "> [!warning]\n> Testo con *corsivo* dentro.",
        "::: layout-row\n::: layout-column {width=\"50%\"}\nLeft\n:::\n\n::: layout-column {width=\"50%\"}\nRight\n:::\n:::",
        "Testo[^1].\n\n[^1]: Nota con **grassetto** e `codice`.",
        "| A          | B   |\n| ---------- | --- |\n| uno \\| due | tre |",
        "3.  tre\n    \n4.  quattro",
    ] {
        stays(md);
    }
}

#[test]
fn a_callout_holds_anything() {
    let md = "> [!note]\n> Primo.\n>\n> Secondo.\n>\n> - uno\n>   - annidato\n>\n> ```js\n> x();\n> ```";
    becomes(md, &md.replace("- uno\n>   - annidato\n", "-   uno\n>     \n>     -   annidato\n>         \n"));
    let types = ["callout", "paragraph", "bulletList", "codeBlock", "blockquote"].map(|name| count(md, name));
    assert_eq!(types, [1, 4, 2, 1, 0]);
    assert_eq!(count("> [!NOTE]\n> Testo", "callout"), 1);
}

#[test]
fn the_title_of_a_callout_is_a_paragraph_of_its_own() {
    becomes("> [!tip] Consiglio\n> - uno\n> - due\n", "> [!tip]\n> **Consiglio**\n>\n> -   uno\n>     \n> -   due");
    becomes("> [!note] Titolo\n> ```js\n> let x = 1;\n> ```\n", "> [!note]\n> **Titolo**\n>\n> ```js\n> let x = 1;\n> ```");
    becomes("> [!tip] Solo titolo", "> [!tip]\n> **Solo titolo**");
}

#[test]
fn tasks_stay_inside_their_task() {
    let md = "- [ ] Principale\n  - [x] Figlia\n    - [ ] Nipote\n- [x] Seconda";
    assert_eq!(count(md, "taskList"), 3);
    let written = markdown::write(&read(md), None).unwrap();
    assert_eq!(to_json(&read(&written)), to_json(&read(md)), "{written}");
}

#[test]
fn prices_are_not_formulas() {
    assert_eq!(count("Costa 5$ oggi e 10$ domani.", "mathInline"), 0);
    assert_eq!(count("Sia $x$ e $\\frac{1}{2}$.", "mathInline"), 2);
}

#[test]
fn an_old_save_in_html_is_told_from_markdown() {
    for md in ["<u>a</u> b\n\n# T", "<strong>(a)</strong>b", "<!-- nota -->\n# T", "<https://a.it>", "<br>a", "# T", "<paese>", ""] {
        assert!(!markdown::is_html(md), "{md}");
    }
    for html in ["<p>a</p>", "<h1>a</h1>", "<div data-type=\"callout\">", "<!DOCTYPE html>", "<hr>", "  <ul><li>a</li></ul>", "<IMG/>"] {
        assert!(markdown::is_html(html), "{html}");
    }
}

#[test]
fn the_frontmatter_is_set_aside_and_put_back() {
    let yaml = "---\ntitle: Capitolo uno\ntags: [bozza]\n---";
    for (file, head, body) in [
        (format!("{yaml}\n\nTesto.\n"), Some(yaml), "\nTesto.\n"),
        (yaml.to_owned(), Some(yaml), ""),
        (yaml.replace('\n', "\r\n") + "\r\nTesto.", Some(&*yaml.replace('\n', "\r\n")), "Testo."),
        ("# Titolo".to_owned(), None, "# Titolo"),
        ("---\nsenza fine".to_owned(), None, "---\nsenza fine"),
    ] {
        assert_eq!(markdown::split_frontmatter(&file), (head, body), "{file:?}");
        let written = markdown::write(&read(&file), head).unwrap();
        assert_eq!(markdown::split_frontmatter(&written).0, head, "{written:?}");
    }
}
