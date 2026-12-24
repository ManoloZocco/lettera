//! Lines, as a reader of the text counts them: one for each block of text, and one after each line
//! break. The ones on the screen depend on its width, and are not here.

use lettera_model::NodeType;

use crate::node::{utf16_len, Node};
use crate::state::State;

/// Where the lines of a node start, in order, until `found` answers yes.
fn starts(doc: &Node, mut found: impl FnMut(usize) -> bool) {
    let mut done = false;
    doc.descendants(|node, pos| {
        if done {
            return false;
        }
        if node.is_textblock() || *node.kind() == NodeType::HardBreak {
            done = found(pos + 1);
        } else if let Some(text) = node.text().filter(|text| text.contains('\n')) {
            let mut at = pos;
            for part in text.split_inclusive('\n').filter(|part| part.ends_with('\n')) {
                at += utf16_len(part);
                done = done || found(at);
            }
        }
        !done
    });
}

impl State {
    /// The line and the column of the start of the selection, both from 1. The column counts
    /// UTF-16 units, without the leaves such as an image.
    pub fn line_and_column(&self) -> (usize, usize) {
        let (at, _) = self.selection().range(self.doc());
        let mut line = 0;
        let mut start = 0;
        starts(self.doc(), |pos| {
            if pos <= at {
                line += 1;
                start = pos;
            }
            pos > at
        });
        let before = self.doc().text_between(start, at, "");
        (line.max(1), utf16_len(&before) + 1)
    }
}

impl Node {
    /// Where a line starts, counting from 1: the last one, if there are fewer.
    pub fn position_of_line(&self, line: usize) -> usize {
        let mut last = 1;
        let mut left = line.max(1);
        starts(self, |pos| {
            last = pos;
            left -= 1;
            left == 0
        });
        last
    }
}
