//! Where the cursor goes, when it does not depend on how the text is drawn.

use lettera_doc::{Bias, Error, Node, Selection};
use lettera_model::NodeType;
use unicode_segmentation::UnicodeSegmentation;

use crate::inline::{Inline, Look};
use crate::style::Style;

/// How far the cursor goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Character,
    Word,
}

/// On Windows a step to the right goes past the spaces too, to the start of the next word.
const TO_THE_NEXT_WORD: bool = cfg!(target_os = "windows");

fn spaces(text: &str) -> usize {
    text.len() - text.trim_start().len()
}

fn boundary(
    inline: &Inline,
    byte: usize,
    forward: bool,
    step: Step,
    to_the_next: bool,
) -> Option<usize> {
    let text = inline.text.as_ref();
    let next = match (step, forward) {
        (Step::Character, true) => text[byte..].graphemes(true).next().map(|g| byte + g.len()),
        (Step::Character, false) => text[..byte]
            .graphemes(true)
            .next_back()
            .map(|g| byte - g.len()),
        // The end of the next word, or the start of the one before.
        (Step::Word, true) => text
            .unicode_word_indices()
            .map(|(i, w)| i + w.len())
            .find(|end| *end > byte)
            .map(|end| {
                if to_the_next {
                    end + spaces(&text[end..])
                } else {
                    end
                }
            }),
        (Step::Word, false) => text
            .unicode_word_indices()
            .map(|(i, _)| i)
            .rfind(|start| *start < byte),
    };
    let edge = if forward { text.len() } else { 0 };
    let next = next.or((byte != edge).then_some(edge))?;
    // A node is crossed in one go.
    Some(match inline.atom_at(next) {
        Some(atom) if forward => atom.bytes.end,
        Some(atom) => atom.bytes.start,
        None => next,
    })
}

/// The position after a step from `pos` inside its block of text. `None` at the edge of the block.
pub(crate) fn inside(
    doc: &Node,
    pos: usize,
    forward: bool,
    step: Step,
) -> Result<Option<usize>, Error> {
    let here = doc.resolve(pos)?;
    if !here.parent().is_textblock() {
        return Ok(None);
    }
    let style = Style::default();
    let inline = Inline::new(here.parent(), &Look::text(&style), &style);
    let byte = inline.byte(here.parent_offset());
    let start = here.start(here.depth());
    Ok(boundary(&inline, byte, forward, step, TO_THE_NEXT_WORD)
        .map(|byte| start + inline.unit(byte)))
}

/// What is selected past the edge of the block where a position is.
fn beyond(doc: &Node, pos: usize, side: Bias, text: bool) -> Result<Option<Selection>, Error> {
    let here = doc.resolve(pos)?;
    let depth = here.depth();
    if depth == 0 {
        return Ok(None);
    }
    let edge = match side {
        Bias::After => here.after(depth),
        Bias::Before => here.before(depth),
    };
    Ok(Selection::find_from(&doc.resolve(edge)?, side, text))
}

/// On a Mac the words go on from a block to the next; elsewhere they stop between the two.
fn words_cross_blocks(step: Step) -> bool {
    cfg!(target_os = "macos") && step == Step::Word
}

/// The end of the first word from the edge of a block, past the blocks that are empty.
fn next_word(doc: &Node, mut pos: usize, side: Bias, text: bool) -> Result<usize, Error> {
    loop {
        if let Some(to) = inside(doc, pos, side == Bias::After, Step::Word)? {
            return Ok(to);
        }
        match beyond(doc, pos, side, text)? {
            Some(Selection::Text { head, .. }) => pos = head,
            _ => return Ok(pos),
        }
    }
}

/// The selection after a step to the left or to the right.
pub(crate) fn horizontal(
    doc: &Node,
    selection: Selection,
    forward: bool,
    step: Step,
    extend: bool,
) -> Result<Option<Selection>, Error> {
    let side = if forward { Bias::After } else { Bias::Before };
    if let Selection::Text { anchor, head } = selection {
        if anchor != head && !extend && step == Step::Character {
            let end = if forward {
                anchor.max(head)
            } else {
                anchor.min(head)
            };
            return Ok(Some(Selection::cursor(end)));
        }
        let to = match inside(doc, head, forward, step)? {
            Some(to) => to,
            None => match beyond(doc, head, side, extend)? {
                Some(Selection::Text { head, .. }) if words_cross_blocks(step) => {
                    next_word(doc, head, side, extend)?
                }
                Some(Selection::Text { head, .. }) => head,
                other => return Ok(other.filter(|_| !extend)),
            },
        };
        return Ok(Some(Selection::Text {
            anchor: if extend { anchor } else { to },
            head: to,
        }));
    }
    let (from, to) = selection.range(doc);
    let edge = doc.resolve(if forward { to } else { from })?;
    if edge.parent().is_textblock() {
        return Ok(Some(Selection::cursor(edge.pos())));
    }
    Ok(
        Selection::find_from(&edge, side, false).or(match selection {
            Selection::All if forward => Some(Selection::at_end(doc)),
            Selection::All => Some(Selection::at_start(doc)),
            _ => None,
        }),
    )
}

/// The word around a position.
pub(crate) fn word(doc: &Node, pos: usize) -> Result<Selection, Error> {
    let here = doc.resolve(pos)?;
    if !here.parent().is_textblock() {
        return Ok(Selection::near(&here, Bias::After));
    }
    let style = Style::default();
    let inline = Inline::new(here.parent(), &Look::text(&style), &style);
    let byte = inline.byte(here.parent_offset());
    let start = here.start(here.depth());
    let mut words = inline
        .text
        .split_word_bound_indices()
        .map(|(i, w)| (i, i + w.len()))
        .peekable();
    let found = words
        .by_ref()
        .find(|(_, to)| byte < *to || *to == inline.text.len());
    let (from, to) = found.unwrap_or((byte, byte));
    Ok(Selection::Text {
        anchor: start + inline.unit(from),
        head: start + inline.unit(to),
    })
}

/// The selection by dragging between two positions of the text: whole cells, if they are in
/// different cells of the same table.
pub(crate) fn drag(doc: &Node, anchor: usize, head: usize) -> Result<Selection, Error> {
    let (a, b) = (doc.resolve(anchor)?, doc.resolve(head)?);
    let shared = a.shared_depth(head);
    let table = (1..=shared)
        .rev()
        .find(|d| a.node(*d).kind() == &NodeType::Table);
    if let Some(cell) = table.map(|d| d + 2)
        && a.depth() >= cell
        && b.depth() >= cell
        && a.before(cell) != b.before(cell)
    {
        return Ok(Selection::Cells {
            anchor: a.before(cell),
            head: b.before(cell),
        });
    }
    Ok(Selection::Text { anchor, head })
}

/// The text of a range as the system sees it: one UTF-16 unit for each position, so that the
/// positions of the document are also those of the text. The edges of the nodes are line breaks.
pub(crate) fn flat_text(doc: &Node, from: usize, to: usize) -> String {
    fn walk(node: &Node, mut pos: usize, from: usize, to: usize, out: &mut String) {
        for child in node.content().iter() {
            let end = pos + child.size();
            if end > from && pos < to {
                if let Some(text) = child.text() {
                    let mut at = pos;
                    for c in text.chars() {
                        if at >= from && at < to {
                            out.push(c);
                        }
                        at += c.len_utf16();
                    }
                } else if child.is_leaf() {
                    out.push(if child.kind() == &NodeType::HardBreak {
                        '\n'
                    } else {
                        '\u{fffc}'
                    });
                } else {
                    if pos >= from {
                        out.push('\n');
                    }
                    walk(child, pos + 1, from, to, out);
                    if end > from && end <= to {
                        out.push('\n');
                    }
                }
            }
            if pos >= to {
                break;
            }
            pos = end;
        }
    }
    let mut out = String::new();
    walk(doc, 0, from, to, &mut out);
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use lettera_formats::markdown;

    use super::*;

    #[test]
    fn a_word_to_the_right_ends_where_the_system_wants() {
        let doc = markdown::read("uno, due tre", None).unwrap();
        let doc = Node::from_model(&doc).unwrap();
        let style = Style::default();
        let inline = Inline::new(doc.child(0).unwrap(), &Look::text(&style), &style);
        let steps = |to_the_next: bool| {
            let next = |byte: &usize| boundary(&inline, *byte, true, Step::Word, to_the_next);
            std::iter::successors(Some(0), next).collect::<Vec<_>>()
        };
        assert_eq!(steps(false), [0, 3, 8, 12]);
        assert_eq!(steps(true), [0, 3, 9, 12]);
    }
}
