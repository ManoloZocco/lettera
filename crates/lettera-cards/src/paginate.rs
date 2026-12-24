//! A text divided into cards.

use lettera_doc::{Fragment, Node};
use lettera_model::NodeType;

use crate::Card;

/// Where the sentences of a paragraph end, as positions in its content; the last one is the end of it.
fn sentences(paragraph: &Node) -> Vec<usize> {
    let mut ends = Vec::new();
    let (mut position, mut closed, mut space) = (0, false, false);
    for child in paragraph.content().iter() {
        let Some(text) = child.text() else {
            position += child.size();
            (closed, space) = (false, false);
            continue;
        };
        for c in text.chars() {
            if space && !c.is_whitespace() {
                ends.push(position);
                (closed, space) = (false, false);
            }
            if closed && c.is_whitespace() {
                space = true;
            } else if !c.is_whitespace() {
                closed = matches!(c, '.' | '?' | '!' | '…');
            }
            position += c.len_utf16();
        }
    }
    ends.push(position);
    ends
}

/// A part of a paragraph, without the spaces around it.
fn part(paragraph: &Node, from: usize, to: usize) -> Option<Node> {
    let text = paragraph.text_between(from, to, "");
    let spaces = |text: &mut dyn Iterator<Item = char>| text.take_while(|c| c.is_whitespace()).map(char::len_utf16).sum::<usize>();
    let end = to - spaces(&mut text.chars().rev());
    let slice = paragraph.slice(from, end.max(from)).ok()?;
    Some(Node::new(paragraph.def(), Some(paragraph.attrs()), slice.content, paragraph.marks().to_vec()))
}

/// The blocks of a text in as many cards as they need: `fits` is if some of them are in one card, with the letters of
/// the deck. A paragraph that is too long for a card is divided between two sentences.
pub(crate) fn paginate(blocks: &[Node], fits: &mut dyn FnMut(&Node) -> bool) -> Vec<Node> {
    let document = |blocks: &[Node]| Card::document(Fragment::from_nodes(blocks.to_vec()));
    let mut cards = Vec::new();
    let mut now: Vec<Node> = Vec::new();
    for block in blocks {
        now.push(block.clone());
        if fits(&document(&now)) {
            continue;
        }
        now.pop();
        if !now.is_empty() {
            cards.push(document(&std::mem::take(&mut now)));
            if fits(&document(std::slice::from_ref(block))) {
                now.push(block.clone());
                continue;
            }
        }
        if *block.kind() != NodeType::Paragraph {
            now.push(block.clone());
            continue;
        }
        let (mut from, mut last) = (0, 0);
        for end in sentences(block) {
            let whole = part(block, from, end);
            if last > from && !whole.is_some_and(|part| fits(&document(&[part]))) {
                cards.extend(part(block, from, last).map(|part| document(&[part])));
                from = last;
            }
            last = end;
        }
        now.extend(part(block, from, last));
    }
    if !now.is_empty() || cards.is_empty() {
        cards.push(document(&now));
    }
    cards
}
