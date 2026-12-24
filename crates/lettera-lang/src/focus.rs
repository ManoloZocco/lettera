//! What stays lit around the cursor when the rest is dimmed (`FocusScope.ts`).

use std::ops::Range;

use lettera_doc::Node;
use lettera_model::js::is_space;

use crate::{block_text, Units};

/// The sentence of a block with the cursor at `at`, a position in its content. Right after a full stop, with no space
/// yet, it is still the sentence that it ends.
pub fn sentence(block: &Node, at: usize) -> Option<Range<usize>> {
    let text = Units::new(&block_text(block));
    let chars = &text.chars;
    let mut start = 0;
    let mut i = 0;
    while i < chars.len() {
        if !matches!(chars[i], '.' | '!' | '?' | '…') {
            i += 1;
            continue;
        }
        let run = |from: usize, is: fn(char) -> bool| (from..chars.len()).find(|&k| !is(chars[k])).unwrap_or(chars.len());
        let stops = run(i, |c| matches!(c, '.' | '!' | '?' | '…'));
        let closed = run(stops, |c| matches!(c, '"' | '\'' | '”' | '’' | ')' | ']'));
        let end = run(closed, is_space);
        // `3.14`, `lettera.app`: the sentence goes on.
        if end > closed || end == chars.len() {
            let passed = text.at(end) < at || (text.at(end) == at && end > closed);
            if !passed {
                return Some(text.at(start)..text.at(end));
            }
            start = end;
        }
        i = closed;
    }
    (start < chars.len()).then(|| text.at(start)..text.at(chars.len()))
}

/// The line of a block with the cursor at `at`, between two line breaks.
pub fn line(block: &Node, at: usize) -> Option<Range<usize>> {
    let text = Units::new(&block_text(block));
    let mut start = 0;
    for (i, _) in text.chars.iter().enumerate().filter(|(_, &c)| c == '\n') {
        if at <= text.at(i) {
            return (start < i).then(|| text.at(start)..text.at(i));
        }
        start = i + 1;
    }
    (start < text.chars.len()).then(|| text.at(start)..text.at(text.chars.len()))
}
