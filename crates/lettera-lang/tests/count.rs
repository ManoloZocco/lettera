//! `doc-stats.test.ts`, the cases of `countWords` / `countCharacters`; those of the cursor position stay in
//! TypeScript (they need ProseMirror positions).

#![allow(clippy::unwrap_used)] // Tests.

use lettera_formats::html::to_document;
use lettera_lang::count::{self, Counts};
use lettera_model::{Node, NodeType};

fn make(html: &str) -> Node {
    to_document(html).unwrap()
}

/// `textBetween(0, size, block, leaf)` of the whole document, to check the sum over the blocks against.
fn text_between(doc: &Node, block_separator: &str, leaf: &str) -> String {
    fn walk(node: &Node, block_separator: &str, leaf: &str, first: &mut bool, out: &mut String) {
        for child in &node.content {
            let def = lettera_model::schema().node(&child.kind).unwrap();
            if child.kind == NodeType::Text {
                out.push_str(child.text.as_deref().unwrap());
                continue;
            }
            let text = if def.content.is_empty() { leaf } else { "" };
            let textblock = !def.inline && def.inline_content;
            let block_leaf = !def.inline && !text.is_empty();
            if (textblock || block_leaf) && !block_separator.is_empty() {
                if *first {
                    *first = false;
                } else {
                    out.push_str(block_separator);
                }
            }
            out.push_str(text);
            walk(child, block_separator, leaf, first, out);
        }
    }
    let mut out = String::new();
    walk(doc, block_separator, leaf, &mut true, &mut out);
    out
}

fn whole(doc: &Node) -> Counts {
    Counts {
        words: text_between(doc, " ", " ").split(' ').filter(|w| !w.is_empty()).count(),
        characters: text_between(doc, "", " ").encode_utf16().count(),
    }
}

#[test]
fn counts_like_the_whole_text_nested_blocks_and_leaves_included() {
    let doc = make(concat!(
        "<h1>Titolo  doppio</h1><p>uno <strong>due</strong>tre<br>quattro</p><hr>",
        "<ul><li><p>cinque sei</p><ul><li><p>sette</p></li></ul></li></ul>",
        "<blockquote><p>otto</p><p></p></blockquote><pre><code>nove dieci\nundici</code></pre><p></p>",
    ));
    assert_eq!(count::document(&doc), whole(&doc));
    assert_eq!((count::words(&doc), count::characters(&doc)), (whole(&doc).words, whole(&doc).characters));
}

#[test]
fn stays_right_while_typing() {
    // The documents before and after the two insertions of the vitest case.
    let doc = make("<p>uno e mezzo due</p><p>tre</p><p>quattro cinque</p>");
    assert_eq!(count::document(&doc), whole(&doc));
    assert_eq!(count::words(&doc), 7);
}

#[test]
fn a_top_level_leaf_is_one_character_and_no_word() {
    let doc = make("<p>a</p><hr><img src=\"x.png\">");
    assert_eq!(count::document(&doc), Counts { words: 1, characters: 3 });
    // A variable inside a line is a space between words.
    let doc = make("<p>prima<span data-type=\"variable\" data-key=\"titolo\"></span>dopo 🙂</p>");
    assert_eq!(count::document(&doc), Counts { words: 3, characters: 13 });
}

#[test]
fn reading_time_is_at_least_a_minute_and_rounds_up() {
    assert_eq!([0, 1, 200, 201, 1000].map(count::reading_minutes), [1, 1, 1, 2, 5]);
}
