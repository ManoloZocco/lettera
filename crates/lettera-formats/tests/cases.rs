//! Small hand-picked cases, with the expected Markdown taken from today's TypeScript (`htmlToMarkdown`
//! and `composeMarkdownFile`, run with `bun run oracolo:md`), defects included. Each function is a
//! behavior named by the parity matrix (`specs/parity-matrix.toml`).

#![allow(clippy::unwrap_used)]

use lettera_formats::markdown::write;
use lettera_model::from_json;

fn md(doc: &str) -> String {
    write(&from_json(doc).unwrap(), None).unwrap()
}

#[test]
fn markdown_characters_are_escaped_at_the_start_of_a_line() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"# titolo * _ ` [x] 1. a"}]}]}"##
        ),
        "\\# titolo \\* \\_ \\` \\[x\\] 1. a"
    );
}

#[test]
fn spaces_around_bold_text_stay_outside_the_delimiters() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a "},{"type":"text","text":" b ","marks":[{"type":"bold"}]},{"type":"text","text":" c"}]}]}"##
        ),
        "a **b** c"
    );
}

#[test]
fn nested_marks_open_and_close_in_order() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"x","marks":[{"type":"bold"},{"type":"italic"},{"type":"strike"}]},{"type":"text","text":"y","marks":[{"type":"italic"}]},{"type":"text","text":"z","marks":[{"type":"bold"}]}]}]}"##
        ),
        // Between asterisks, `~~x~~` next to a letter would be read back only by marked, not by CommonMark.
        "<strong><em>~~x~~</em></strong>*y***z**"
    );
}

#[test]
fn inline_code_collapses_whitespace() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a  b\n c","marks":[{"type":"code"}]}]}]}"##
        ),
        "`a b c`"
    );
}

#[test]
fn link_with_title_and_spaces_in_the_url() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"v","marks":[{"type":"link","attrs":{"href":"https://a.b/c d","title":"t \"x\""}}]}]}]}"##
        ),
        "[v](<https://a.b/c d> \"t \\\"x\\\"\")"
    );
}

#[test]
fn javascript_link_keeps_only_the_text() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"v","marks":[{"type":"link","attrs":{"href":"javascript:alert(1)"}}]}]}]}"##
        ),
        "v"
    );
}

#[test]
fn empty_code_block_disappears() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]},{"type":"codeBlock","attrs":{"language":"js"}},{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}"##
        ),
        "a\n\nb"
    );
}

#[test]
fn fence_grows_when_the_code_contains_one() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"codeBlock","content":[{"type":"text","text":"a\n```\nb"}]}]}"##
        ),
        "````\na\n```\nb\n````"
    );
}

#[test]
fn tabs_survive_in_paragraphs_and_code_blocks() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a\tb"}]},{"type":"codeBlock","content":[{"type":"text","text":"\tx\ty"}]}]}"##
        ),
        "a\tb\n\n```\n\tx\ty\n```"
    );
}

#[test]
fn hard_break_is_two_spaces_and_a_newline() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a"},{"type":"hardBreak"},{"type":"text","text":"b"}]}]}"##
        ),
        "a  \nb"
    );
}

#[test]
fn ordered_list_can_start_at_5() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"orderedList","attrs":{"start":5},"content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]}]},{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}]}]}"##
        ),
        "5.  a\n    \n6.  b"
    );
}

#[test]
fn task_list_writes_checkboxes() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"taskList","content":[{"type":"taskItem","attrs":{"checked":true},"content":[{"type":"paragraph","content":[{"type":"text","text":"fatto"}]}]},{"type":"taskItem","content":[{"type":"paragraph","content":[{"type":"text","text":"da fare"}]}]}]}]}"##
        ),
        "- [x] fatto\n- [ ] da fare"
    );
}

#[test]
fn adjacent_images_are_written_without_a_separator() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"image","attrs":{"src":"a.png"}},{"type":"image","attrs":{"src":"b.png","alt":"B","title":"T"}}]}"##
        ),
        "![](a.png)![B](b.png \"T\")"
    );
}

#[test]
fn merged_table_cells_are_padded_with_empty_cells() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"table","content":[{"type":"tableRow","content":[{"type":"tableHeader","attrs":{"colspan":2},"content":[{"type":"paragraph","content":[{"type":"text","text":"H"}]}]}]},{"type":"tableRow","content":[{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"a|b"}]}]},{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"c"}]}]}]}]}]}"##
        ),
        "| H    |     |\n| ---- | --- |\n| a\\|b | c   |"
    );
}

#[test]
fn variable_without_a_key_is_written_empty() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a "},{"type":"variable"},{"type":"text","text":" b"},{"type":"variable","attrs":{"key":"nome"}}]}]}"##
        ),
        "a {{}} b{{nome}}"
    );
}

#[test]
fn footnote_reference_and_content() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"t"},{"type":"footnoteRef","attrs":{"id":"fn-1","index":1}}]},{"type":"footnoteContent","attrs":{"id":"fn-1","index":1},"content":[{"type":"text","text":"nota ","marks":[{"type":"italic"}]},{"type":"text","text":"x"}]}]}"##
        ),
        "t[^1]\n\n[^1]: *nota* x"
    );
}

#[test]
fn math_is_written_between_dollar_signs() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a "},{"type":"mathInline","content":[{"type":"text","text":"x^2"}]}]},{"type":"mathBlock","content":[{"type":"text","text":"\\frac{a}{b}"}]}]}"##
        ),
        "a $x^2$\n\n$$\n\\frac{a}{b}\n$$"
    );
}

#[test]
fn callout_followed_by_layout_columns() {
    assert_eq!(
        md(r##"{"type":"doc","content":[{"type":"callout","attrs":{"type":"warning"},"content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]}]},{"type":"layoutRow","content":[{"type":"layoutColumn","attrs":{"width":"30%"},"content":[{"type":"paragraph","content":[{"type":"text","text":"c1"}]}]},{"type":"layoutColumn","content":[{"type":"paragraph","content":[{"type":"text","text":"c2"}]}]}]}]}"##),
        "> [!warning]\n> a\n\n::: layout-row\n::: layout-column {width=\"30%\"}\nc1\n:::\n\n::: layout-column {width=\"50%\"}\nc2\n:::\n:::"
    );
}

#[test]
fn out_of_range_heading_level_becomes_level_1() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"heading","attrs":{"level":9},"content":[{"type":"text","text":"x"}]},{"type":"horizontalRule"}]}"##
        ),
        "# x\n\n---"
    );
}

#[test]
fn mermaid_diagram_is_a_mermaid_code_block() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"mermaidDiagram","content":[{"type":"text","text":"graph TD\nA-->B"}]}]}"##
        ),
        "```mermaid\ngraph TD\nA-->B\n```"
    );
}

#[test]
fn nested_blockquote() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"blockquote","content":[{"type":"paragraph","content":[{"type":"text","text":"a"}]},{"type":"blockquote","content":[{"type":"paragraph","content":[{"type":"text","text":"b"}]}]}]}]}"##
        ),
        "> a\n> \n> > b"
    );
}

#[test]
fn underline_highlight_superscript_and_subscript() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a","marks":[{"type":"underline"}]},{"type":"text","text":"b","marks":[{"type":"highlight","attrs":{"color":"#ff0"}}]},{"type":"text","text":"c","marks":[{"type":"superscript"}]},{"type":"text","text":"d","marks":[{"type":"subscript"}]}]}]}"##
        ),
        "<u>a</u>==b==^c^~d~"
    );
}

#[test]
fn variable_inside_a_sentence() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Ciao "},{"type":"variable","attrs":{"key":"nome"}},{"type":"text","text":", come stai?"}]}]}"##
        ),
        "Ciao {{nome}}, come stai?"
    );
}

#[test]
fn layout_columns_at_40_and_60_percent() {
    assert_eq!(
        md(r##"{"type":"doc","content":[{"type":"layoutRow","content":[{"type":"layoutColumn","attrs":{"width":"40%"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Col A"}]}]},{"type":"layoutColumn","attrs":{"width":"60%"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Col B"}]}]}]}]}"##),
        "::: layout-row\n::: layout-column {width=\"40%\"}\nCol A\n:::\n\n::: layout-column {width=\"60%\"}\nCol B\n:::\n:::"
    );
}

#[test]
fn placeholder_image_keeps_its_size_in_a_comment() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"image","attrs":{"src":"","alt":"","placeholder":true,"phWidth":800,"phHeight":450}}]}"##
        ),
        "![]()<!-- img:{\"placeholder\":true,\"phWidth\":800,\"phHeight\":450} -->"
    );
}

#[test]
fn tabs_between_words_stay_literal() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a\tb"}]},{"type":"paragraph","content":[{"type":"text","text":"a\t\tb"}]}]}"##
        ),
        "a\tb\n\na\t\tb"
    );
}

#[test]
fn tab_at_the_start_of_a_line_becomes_an_entity() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"\trientro"}]}]}"##
        ),
        "&#9;rientro"
    );
}

#[test]
fn tab_at_the_end_of_a_line_becomes_an_entity() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"fine\t"}]}]}"##
        ),
        "fine&#9;"
    );
}

#[test]
fn tab_next_to_a_space_becomes_an_entity() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"a \tb"}]}]}"##
        ),
        "a &#9;b"
    );
}

#[test]
fn tab_in_a_list_item_becomes_an_entity() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"voce\ttre"}]}]}]}]}"##
        ),
        "-   voce&#9;tre"
    );
}

#[test]
fn tab_in_a_code_block_stays_literal() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"codeBlock","content":[{"type":"text","text":"if x:\n\treturn"}]}]}"##
        ),
        "```\nif x:\n\treturn\n```"
    );
}

#[test]
fn tab_in_inline_code_stays_literal() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"usa "},{"type":"text","text":"a \tx","marks":[{"type":"code"}]}]}]}"##
        ),
        "usa `a \tx`"
    );
}

#[test]
fn math_block_can_span_multiple_lines() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"mathBlock","content":[{"type":"text","text":"\\begin{aligned}\na &= b \\\\\nc &= d\n\\end{aligned}"}]}]}"##
        ),
        "$$\n\\begin{aligned}\na &= b \\\\\nc &= d\n\\end{aligned}\n$$"
    );
}

#[test]
fn pipe_in_a_table_cell_is_escaped() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"table","content":[{"type":"tableRow","content":[{"type":"tableHeader","content":[{"type":"paragraph","content":[{"type":"text","text":"A"}]}]},{"type":"tableHeader","content":[{"type":"paragraph","content":[{"type":"text","text":"B"}]}]}]},{"type":"tableRow","content":[{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"uno | due"}]}]},{"type":"tableCell","content":[{"type":"paragraph","content":[{"type":"text","text":"tre"}]}]}]}]}]}"##
        ),
        "| A          | B   |\n| ---------- | --- |\n| uno \\| due | tre |"
    );
}

#[test]
fn variable_can_be_the_only_content_of_a_mark() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"In grassetto: "},{"type":"variable","attrs":{"key":"titolo"},"marks":[{"type":"bold"}]},{"type":"text","text":"."}]}]}"##
        ),
        "In grassetto: **{{titolo}}**."
    );
}

#[test]
fn nested_task_lists() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"taskList","content":[{"type":"taskItem","content":[{"type":"paragraph","content":[{"type":"text","text":"Principale"}]},{"type":"taskList","content":[{"type":"taskItem","attrs":{"checked":true},"content":[{"type":"paragraph","content":[{"type":"text","text":"Figlia"}]},{"type":"taskList","content":[{"type":"taskItem","content":[{"type":"paragraph","content":[{"type":"text","text":"Nipote"}]}]}]}]}]}]},{"type":"taskItem","attrs":{"checked":true},"content":[{"type":"paragraph","content":[{"type":"text","text":"Seconda"}]}]}]}]}"##
        ),
        "- [ ] Principale\n\n  - [x] Figlia\n\n    - [ ] Nipote\n- [x] Seconda"
    );
}

#[test]
fn callout_with_a_bold_title_and_a_list() {
    assert_eq!(
        md(
            r##"{"type":"doc","content":[{"type":"callout","attrs":{"type":"tip"},"content":[{"type":"paragraph","content":[{"type":"text","text":"Consiglio","marks":[{"type":"bold"}]}]},{"type":"bulletList","content":[{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"uno"}]}]},{"type":"listItem","content":[{"type":"paragraph","content":[{"type":"text","text":"due"}]}]}]}]}]}"##
        ),
        "> [!tip]\n> **Consiglio**\n>\n> -   uno\n>     \n> -   due"
    );
}
