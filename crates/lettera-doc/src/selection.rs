//! What is selected.

use crate::map::{Bias, Mapping};
use crate::node::Node;
use crate::resolve::ResolvedPos;
use crate::slice::Slice;
use crate::Error;

/// A selection, as positions in a document. The positions make sense only with that document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Selection {
    /// Text, or only a cursor if the two positions are equal. Both are in blocks of text.
    Text {
        /// The side that stays still when the selection is extended.
        anchor: usize,
        /// The side that moves.
        head: usize,
    },
    /// The node that starts at the position.
    Node(usize),
    /// The whole document.
    All,
}

impl Selection {
    /// A cursor.
    pub fn cursor(pos: usize) -> Self {
        Selection::Text {
            anchor: pos,
            head: pos,
        }
    }

    /// Is it possible to select this node as a whole?
    pub fn is_selectable(node: &Node) -> bool {
        !node.is_text() && node.def().selectable
    }

    /// Where the selection starts and ends.
    pub fn range(&self, doc: &Node) -> (usize, usize) {
        match *self {
            Selection::Text { anchor, head } => (anchor.min(head), anchor.max(head)),
            Selection::Node(pos) => (pos, pos + doc.node_at(pos).map_or(0, Node::size)),
            Selection::All => (0, doc.content().size()),
        }
    }

    /// The side that stays still and the side that moves.
    pub fn anchor_head(&self, doc: &Node) -> (usize, usize) {
        match *self {
            Selection::Text { anchor, head } => (anchor, head),
            _ => self.range(doc),
        }
    }

    /// The start and the end, resolved.
    pub fn ends(&self, doc: &Node) -> Result<(ResolvedPos, ResolvedPos), Error> {
        let (from, to) = self.range(doc);
        Ok((doc.resolve(from)?, doc.resolve(to)?))
    }

    /// True if nothing is selected.
    pub fn is_empty(&self, doc: &Node) -> bool {
        let (from, to) = self.range(doc);
        from == to
    }

    /// The position of the cursor, if the selection is only that.
    pub fn cursor_pos(&self) -> Option<usize> {
        match *self {
            Selection::Text { anchor, head } if anchor == head => Some(head),
            _ => None,
        }
    }

    /// The selected content, to copy it. For a text it contains all the ancestors.
    pub fn content(&self, doc: &Node) -> Result<Slice, Error> {
        if let Selection::Node(pos) = *self {
            let node = doc.node_at(pos).ok_or(Error::NoNode(pos))?;
            return Ok(Slice::closed(node.clone()));
        }
        let (from, to) = self.range(doc);
        doc.slice_from(from, to, true)
    }

    /// The selection after a change; `doc` is the document after it.
    pub fn map<M: Mapping + ?Sized>(&self, doc: &Node, mapping: &M) -> Selection {
        let resolve = |pos| doc.resolve(pos).ok();
        let near = |pos| resolve(pos).map_or(Selection::All, |p| Self::near(&p, Bias::After));
        match *self {
            Selection::Text { anchor, head } => {
                let head = mapping.map(head, Bias::After);
                let in_text = |pos| resolve(pos).is_some_and(|p| p.parent().def().inline_content);
                if !in_text(head) {
                    return near(head);
                }
                let anchor = mapping.map(anchor, Bias::After);
                Selection::Text {
                    anchor: if in_text(anchor) { anchor } else { head },
                    head,
                }
            }
            Selection::Node(pos) => {
                let mapped = mapping.map_result(pos, Bias::After);
                let node = resolve(mapped.pos).and_then(|p| p.node_after());
                if mapped.deleted || node.is_none() {
                    near(mapped.pos)
                } else {
                    Selection::Node(mapped.pos)
                }
            }
            Selection::All => Selection::All,
        }
    }

    /// The first valid selection from a position in one direction; the position itself, if it is
    /// in a text.
    pub fn find_from(pos: &ResolvedPos, side: Bias, text_only: bool) -> Option<Selection> {
        let inner = pos.depth();
        if pos.parent().def().inline_content {
            return Some(Self::cursor(pos.pos()));
        }
        let index = pos.index(inner);
        if let Some(found) = find_in(pos.parent(), pos.pos(), index, side, text_only) {
            return Some(found);
        }
        (0..inner).rev().find_map(|depth| {
            let (start, index) = match side {
                Bias::Before => (pos.before(depth + 1), pos.index(depth)),
                Bias::After => (pos.after(depth + 1), pos.index(depth) + 1),
            };
            find_in(pos.node(depth), start, index, side, text_only)
        })
    }

    /// The nearest valid selection, looking first in the given direction.
    pub fn near(pos: &ResolvedPos, side: Bias) -> Selection {
        Self::find_from(pos, side, false)
            .or_else(|| Self::find_from(pos, side.opposite(), false))
            .unwrap_or(Selection::All)
    }

    /// The first valid selection of a document.
    pub fn at_start(doc: &Node) -> Selection {
        find_in(doc, 0, 0, Bias::After, false).unwrap_or(Selection::All)
    }

    /// The last valid selection of a document.
    pub fn at_end(doc: &Node) -> Selection {
        let (size, count) = (doc.content().size(), doc.child_count());
        find_in(doc, size, count, Bias::Before, false).unwrap_or(Selection::All)
    }

    /// A text selection between two positions, moving to the nearest text those that are not in
    /// one.
    pub fn between(anchor: &ResolvedPos, head: &ResolvedPos) -> Selection {
        let backward = anchor.pos() >= head.pos();
        let side = if backward { Bias::After } else { Bias::Before };
        let nearest_text = |pos: &ResolvedPos, side: Bias| {
            if pos.parent().def().inline_content {
                return Some(pos.pos());
            }
            Self::find_from(pos, side, true)
                .or_else(|| Self::find_from(pos, side.opposite(), true))
                .and_then(|s| s.cursor_pos())
        };
        let Some(new_head) = nearest_text(head, side) else {
            return Self::near(head, side);
        };
        let mut new_anchor = new_head;
        if anchor.pos() != head.pos() || anchor.parent().def().inline_content {
            let found = nearest_text(anchor, side.opposite());
            let in_text = anchor.parent().def().inline_content;
            new_anchor = found
                .filter(|&a| in_text || (a < new_head) == (anchor.pos() < head.pos()))
                .unwrap_or(new_head);
        }
        Selection::Text {
            anchor: new_anchor,
            head: new_head,
        }
    }
}

/// Looks for a selection among the children of `node`, from the given index.
fn find_in(
    node: &Node,
    mut pos: usize,
    index: usize,
    side: Bias,
    text_only: bool,
) -> Option<Selection> {
    if node.def().inline_content {
        return Some(Selection::cursor(pos));
    }
    let nodes = node.content().nodes();
    let forward = side == Bias::After;
    let mut children: Box<dyn Iterator<Item = &Node>> = if forward {
        Box::new(nodes.get(index..)?.iter())
    } else {
        Box::new(nodes.get(..index)?.iter().rev())
    };
    children.find_map(|child| {
        let found = if !child.is_atom() {
            let (inner, index) = if forward {
                (pos + 1, 0)
            } else {
                (pos - 1, child.child_count())
            };
            find_in(child, inner, index, side, text_only)
        } else if !text_only && Selection::is_selectable(child) {
            Some(Selection::Node(if forward {
                pos
            } else {
                pos - child.size()
            }))
        } else {
            None
        };
        pos = if forward {
            pos + child.size()
        } else {
            pos - child.size()
        };
        found
    })
}

/// A selection kept while the document changes, without looking at the document until it is
/// needed again: the history keeps those of before each change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bookmark(Selection);

impl Bookmark {
    pub(crate) fn new(selection: Selection) -> Self {
        Bookmark(selection)
    }

    pub(crate) fn map<M: Mapping + ?Sized>(self, mapping: &M) -> Self {
        Bookmark(match self.0 {
            Selection::Text { anchor, head } => Selection::Text {
                anchor: mapping.map(anchor, Bias::After),
                head: mapping.map(head, Bias::After),
            },
            Selection::Node(pos) => {
                let mapped = mapping.map_result(pos, Bias::After);
                if mapped.deleted {
                    Selection::cursor(mapped.pos)
                } else {
                    Selection::Node(mapped.pos)
                }
            }
            Selection::All => Selection::All,
        })
    }

    pub(crate) fn resolve(self, doc: &Node) -> Result<Selection, Error> {
        Ok(match self.0 {
            Selection::Text { anchor, head } => {
                Selection::between(&doc.resolve(anchor)?, &doc.resolve(head)?)
            }
            Selection::Node(pos) => {
                let resolved = doc.resolve(pos)?;
                match resolved.node_after() {
                    Some(node) if Selection::is_selectable(&node) => self.0,
                    _ => Selection::near(&resolved, Bias::After),
                }
            }
            Selection::All => Selection::All,
        })
    }
}

/// On which side of an insertion the cursor goes: right after what was inserted if it ends with
/// something inline, otherwise in the first place that comes next.
pub(crate) fn side_after(content: &Slice) -> Bias {
    let mut last = content.content.last();
    let mut parent = None;
    for _ in 0..content.open_end {
        parent = last;
        last = last.and_then(|n| n.content().last());
    }
    let inline = match last {
        Some(node) => node.is_inline(),
        None => parent.is_some_and(Node::is_textblock),
    };
    if inline {
        Bias::Before
    } else {
        Bias::After
    }
}
