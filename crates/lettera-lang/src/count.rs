//! Words and characters as the status bar counts them (`blockCounts` in `doc-stats.ts`, which is what TipTap's
//! `CharacterCount` does): words are the pieces between U+0020 spaces, characters are UTF-16 code units, a leaf
//! (an image, a rule, a variable, a hard break) reads as one space. A node of a type that the schema does not
//! know, which the editor could not load, counts only what is inside it.

use lettera_model::{schema, Node, NodeType};

/// The counts of a document or of one of its blocks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub words: usize,
    pub characters: usize,
}

/// How many words `doc` has.
pub fn words(doc: &Node) -> usize {
    document(doc).words
}

/// How many characters `doc` has.
pub fn characters(doc: &Node) -> usize {
    document(doc).characters
}

/// Both counts: the sum over the top-level blocks.
pub fn document(doc: &Node) -> Counts {
    doc.content.iter().map(block).fold(Counts::default(), |total, one| Counts {
        words: total.words.saturating_add(one.words),
        characters: total.characters.saturating_add(one.characters),
    })
}

/// The counts of one top-level block. It depends on the block only, so the caller can keep it.
pub fn block(node: &Node) -> Counts {
    // A top-level leaf is one character and no word, whatever it is.
    if is_leaf(node) {
        return Counts { words: 0, characters: 1 };
    }
    let mut counter = Counter::default();
    counter.children(node);
    counter.counts
}

/// The reading time in minutes that the status bar shows: 200 words a minute, rounded up, at least 1.
pub fn reading_minutes(words: usize) -> usize {
    words.div_ceil(200).max(1)
}

pub(crate) fn is_leaf(node: &Node) -> bool {
    node.kind == NodeType::Text || schema().node(&node.kind).is_some_and(|def| def.content.is_empty())
}

/// The walk of `textBetween`, counting without building the text.
#[derive(Default)]
struct Counter {
    counts: Counts,
    in_word: bool,
}

impl Counter {
    fn children(&mut self, parent: &Node) {
        for node in &parent.content {
            if node.kind == NodeType::Text {
                self.text(node.text.as_deref().unwrap_or_default());
            } else if let Some(def) = schema().node(&node.kind) {
                // The block separator is a space for the words and nothing for the characters.
                if !def.inline && def.inline_content {
                    self.in_word = false;
                }
                if def.content.is_empty() {
                    self.text(" ");
                }
            }
            self.children(node);
        }
    }

    fn text(&mut self, text: &str) {
        for c in text.chars() {
            self.counts.characters = self.counts.characters.saturating_add(c.len_utf16());
            if c == ' ' {
                self.in_word = false;
            } else if !self.in_word {
                self.in_word = true;
                self.counts.words = self.counts.words.saturating_add(1);
            }
        }
    }
}
