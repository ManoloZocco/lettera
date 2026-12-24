//! What stays bright while the rest of the document fades, for who writes.

use std::{fmt, ops::Range, rc::Rc};

use lettera_doc::Node;

/// Finds some parts of the content of a block of text, as positions from its start.
pub type FindParts = Rc<dyn Fn(&Node) -> Vec<Range<usize>>>;

/// Finds the part of a block of text with the cursor, that is at a position of its content.
pub type FindAround = Rc<dyn Fn(&Node, usize) -> Option<Range<usize>>>;

/// What does not fade.
#[derive(Clone)]
pub enum Lit {
    /// The block with the cursor.
    Block,
    /// Some of the text around the cursor, such as a sentence.
    Around(FindAround),
    /// Some parts of every block of text, wherever the cursor is.
    Parts(FindParts),
}

impl fmt::Debug for Lit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Lit::Block => "Block",
            Lit::Around(_) => "Around",
            Lit::Parts(_) => "Parts",
        })
    }
}

/// Fades a document, except for a part of it.
#[derive(Debug, Clone)]
pub struct Fade {
    /// What does not fade.
    pub lit: Lit,
    /// How much is left of the rest: from 0, nothing, to 1.
    pub opacity: f32,
}

/// Keeps the line with the cursor at the same height, like a typewriter.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typewriter {
    /// Where the line is, as a part of the height of the editor.
    pub position: f32,
    /// Also after a click.
    pub on_click: bool,
}

/// The parts of a block, as positions from the start of the block.
pub(crate) fn parts(block: &Node, find: &FindParts) -> Vec<Range<usize>> {
    if block.is_textblock() {
        let moved = |r: Range<usize>| r.start + 1..r.end + 1;
        return find(block).into_iter().map(moved).collect();
    }
    let mut found = Vec::new();
    block.descendants(|node, pos| {
        if node.is_textblock() {
            // The start of the block, and the one of this node.
            found.extend(
                find(node)
                    .into_iter()
                    .map(|r| pos + 2 + r.start..pos + 2 + r.end),
            );
        }
        !node.is_textblock()
    });
    found
}
