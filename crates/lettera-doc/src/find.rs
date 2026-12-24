//! Finding a text in a document, and putting another one in its place.

use lettera_model::NodeType;
use regex::{Regex, RegexBuilder};

use crate::node::{utf16_len, Node};
use crate::state::Transaction;
use crate::Error;

/// What to look for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// A text, or a regular expression.
    pub text: String,
    /// If `A` is not `a`.
    pub case_sensitive: bool,
    /// Not inside a longer word.
    pub whole_word: bool,
    /// If the text is a regular expression.
    pub regex: bool,
}

/// Stands for what is not text: one for each position, so that an offset in the text is one in the
/// block.
const OBJECT: char = '\u{FFFC}';

fn block_text(block: &Node, out: &mut String) {
    for node in block.content().iter() {
        if let Some(text) = node.text() {
            out.push_str(text);
        } else if *node.kind() == NodeType::HardBreak {
            out.push('\n');
        } else if node.is_leaf() {
            out.push(OBJECT);
        } else {
            out.push(OBJECT);
            block_text(node, out);
            out.push(OBJECT);
        }
    }
}

impl Query {
    fn pattern(&self) -> Option<Regex> {
        if self.text.trim().is_empty() {
            return None;
        }
        let pattern = match (self.regex, regex::escape(&self.text)) {
            (true, _) => self.text.clone(),
            (false, text) if self.whole_word => format!(r"\b{{start-half}}{text}\b{{end-half}}"),
            (false, text) => text,
        };
        // An expression that is not finished yet finds nothing.
        RegexBuilder::new(&pattern).case_insensitive(!self.case_sensitive).multi_line(true).build().ok()
    }

    /// Where a document has it, in order. Never from a paragraph to the next one.
    pub fn find(&self, doc: &Node) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let Some(pattern) = self.pattern() else { return found };
        let mut text = String::new();
        doc.descendants(|node, pos| {
            if !node.is_textblock() {
                return true;
            }
            text.clear();
            block_text(node, &mut text);
            let (mut bytes, mut at) = (0, pos + 1);
            for one in pattern.find_iter(&text).filter(|one| !one.is_empty()) {
                at += utf16_len(&text[bytes..one.start()]);
                let end = at + utf16_len(one.as_str());
                found.push((at, end));
                (bytes, at) = (one.end(), end);
            }
            false
        });
        found
    }

    /// Of the places where a document has it, the one that has nearest the text `before` and `after`: a hit in
    /// the file, where there are also the signs of the format, brought to the document. Of those that are as
    /// good, the one after `skip` others.
    pub fn find_near(&self, doc: &Node, before: &str, after: &str, skip: usize) -> Option<(usize, usize)> {
        // Not the signs that the format has only in the file, nor the ellipsis of a cut.
        let bare = |text: &str| text.replace(['*', '_', '~', '`', '=', '[', ']', '\\', '…'], "");
        let (before, after) = (bare(before), bare(after));
        let mut best = (0, Vec::new());
        for (from, to) in self.find(doc) {
            let Ok(place) = doc.resolve(from) else { continue };
            let depth = place.depth();
            let same = |a: &mut dyn Iterator<Item = char>, b: &mut dyn Iterator<Item = char>| {
                a.zip(b).take_while(|(a, b)| a == b).count()
            };
            let left = bare(&doc.text_between(place.start(depth), from, ""));
            let right = bare(&doc.text_between(to, place.end(depth).max(to), ""));
            let score = same(&mut left.chars().rev(), &mut before.chars().rev())
                + same(&mut right.chars(), &mut after.chars());
            if score > best.0 || best.1.is_empty() {
                best = (score, Vec::new());
            }
            if score == best.0 {
                best.1.push((from, to));
            }
        }
        best.1.get(skip).or(best.1.last()).copied()
    }
}

/// Puts a text in place of each of the results, with the style of what was there.
pub fn replace(tr: &mut Transaction, found: &[(usize, usize)], text: &str) -> Result<bool, Error> {
    // From the end, so that the positions of the others stay good.
    for (from, to) in found.iter().rev() {
        if text.is_empty() {
            tr.delete(*from, *to)?;
        } else {
            tr.insert_text_at(text, *from, *to)?;
        }
    }
    Ok(!found.is_empty())
}
