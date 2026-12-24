//! Words and writing statistics of Lettera, without I/O: no file, clock or time zone. The date of today and the
//! current instant are arguments.
//!
//! - [`count`]: words and characters of a document, reading time (`doc-stats.ts`, `StatusBarDocument.tsx`);
//! - [`frequency`]: the most used words (`word-frequency.ts`);
//! - [`stats`]: the daily records, streaks, retention and merge (`writing-stats.ts`);
//! - [`language`]: the language of a document, for the spell checker (`language-detect.ts`);
//! - [`session`]: the words and the active time of the current session (`useSessionStats.ts`);
//! - [`dialogue`]: what the characters say, for the mode that dims the narration (`DialogueFocus.ts`);
//! - [`focus`]: the sentence or the line with the cursor (`FocusScope.ts`);
//! - [`synonym`]: the word to look up in the thesaurus, and its replacement (`thesaurus.ts`);
//! - [`date`]: civil days.
//!
//! The results are those of the app, defects included, except where a module says otherwise.

pub mod count;
pub mod date;
pub mod dialogue;
pub mod focus;
pub mod frequency;
pub mod language;
pub mod pomodoro;
pub mod session;
pub mod stats;
pub mod synonym;

use lettera_doc::Node;
use lettera_model::NodeType;

/// The text of a block with a character for each position, so that the offsets in one are the positions in the other: a
/// line break is a `\n`.
fn block_text(block: &Node) -> String {
    block_text_with(block, "\n")
}

fn block_text_with(block: &Node, line_break: &str) -> String {
    block.text_with_leaves(0, block.content().size(), "", &|leaf| {
        if *leaf.kind() == NodeType::HardBreak { line_break } else { "\u{fffc}" }.to_owned()
    })
}

/// The characters of a text, and where each of them is in UTF-16 units.
struct Units {
    chars: Vec<char>,
    /// For each character, and for the end.
    starts: Vec<usize>,
}

impl Units {
    fn new(text: &str) -> Self {
        let chars: Vec<char> = text.chars().collect();
        let mut starts = Vec::with_capacity(chars.len() + 1);
        let mut at = 0;
        starts.push(at);
        starts.extend(chars.iter().map(|c| {
            at += c.len_utf16();
            at
        }));
        Units { chars, starts }
    }

    fn at(&self, index: usize) -> usize {
        self.starts[index]
    }

    /// The byte of a position in UTF-16 units.
    fn byte(&self, position: usize) -> usize {
        let index = self.starts.partition_point(|&start| start < position).min(self.chars.len());
        self.chars[..index].iter().map(|c| c.len_utf8()).sum()
    }
}
