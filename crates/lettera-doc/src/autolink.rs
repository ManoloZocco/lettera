//! The addresses become links as they are written. A port to Rust of `@tiptap/extension-link`.

use lettera_model::{Attrs, MarkType, Value};

use crate::linkify::{address_of_word, Address};
use crate::map::{Bias, Mapping, StepMap};
use crate::node::{utf16_len, Node};
use crate::state::Transaction;
use crate::step::Step;
use crate::transform::MarkFilter;
use crate::{Error, Mark};

const LEAF: &str = "\u{fffc}";

fn is_space(c: char) -> bool {
    matches!(
        c,
        '\0'..=' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{180e}'
            | '\u{2000}'..='\u{2029}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

/// Only these can be opened: not `javascript:`, nor `file:`.
const PROTOCOLS: [&str; 10] = [
    "http", "https", "ftp", "ftps", "mailto", "tel", "callto", "sms", "cid", "xmpp",
];

fn is_allowed(address: &str) -> bool {
    let address = address.to_ascii_lowercase();
    let scheme = address.split_once(':').map(|(scheme, _)| scheme);
    if scheme.is_some_and(|s| PROTOCOLS.contains(&s)) {
        return true;
    }
    let mut rest = address.chars();
    if !rest.next().is_some_and(|c| c.is_ascii_lowercase()) {
        return true;
    }
    // Something that cannot be in the name of a protocol, before a colon.
    let end = rest.find(|c| !matches!(c, 'a'..='z' | '+' | '.' | '-'));
    end != Some(':')
}

/// The link to an address, if it is one that becomes a link by itself.
pub(crate) fn link_to(address: &Address, text: &str) -> Result<Option<Mark>, Error> {
    if !is_allowed(&text[address.range.clone()]) {
        return Ok(None);
    }
    let mut attrs = Attrs::default();
    attrs.insert("href", Value::String(address.href.clone()));
    Mark::new(&MarkType::Link, &attrs).map(Some)
}

fn marks_between(doc: &Node, from: usize, to: usize, kind: &MarkType) -> Vec<Mark> {
    let mut marks = Vec::new();
    doc.nodes_between(from, to, |node, _, _, _| {
        marks.extend(node.marks().iter().filter(|m| m.kind() == kind).cloned());
        true
    });
    marks
}

/// Adds the links that `change` completed, with the space or the new line after an address, and
/// takes off the link from the spaces written after it. `tr` starts from the state after `change`.
/// What is undone or done again keeps its spaces as they were.
pub(crate) fn link_addresses(
    tr: &mut Transaction,
    change: &Transaction,
    travelled: bool,
) -> Result<(), Error> {
    if !change.doc_changed() || change.before() == change.doc() {
        return Ok(());
    }
    let doc = tr.doc().clone();
    if !travelled {
        let mut inserted = inserted_ranges(change);
        // From the end: an earlier space can end a link that goes on until a later one.
        inserted.sort_by_key(|range| std::cmp::Reverse(range.1));
        for (from, to) in inserted {
            unlink_spaces(tr, from, to)?;
        }
    }
    for (from, to) in changed_ranges(change) {
        let Some((start, text)) = text_before(&doc, from, to) else {
            continue;
        };
        let Some(word) = text.split(is_space).rfind(|w| !w.is_empty()) else {
            continue;
        };
        let Some(address) = address_of_word(word) else {
            continue;
        };
        let Some(link) = link_to(&address, word)? else {
            continue;
        };
        let before = text.rfind(word).unwrap_or(0) + address.range.start;
        let from = start + utf16_len(&text[..before]);
        let to = from + utf16_len(&word[address.range]);
        let has = |kind| !marks_between(&doc, from, to, kind).is_empty();
        if !has(&MarkType::Code) && !has(&MarkType::Link) {
            tr.add_mark(from, to, &link)?;
        }
    }
    Ok(())
}

/// The text up to a space or to the end of a block that was just written, and where it starts.
fn text_before(doc: &Node, from: usize, to: usize) -> Option<(usize, String)> {
    let mut blocks = Vec::new();
    doc.nodes_between(from, to, |node, pos, _, _| {
        if node.is_textblock() {
            blocks.push((pos, node.size()));
        }
        true
    });
    let text = |from, to, separator| doc.text_with_leaves(from, to, separator, &|_| " ".into());
    let &(pos, size) = blocks.first()?;
    if blocks.len() > 1 {
        return Some((pos + 1, text(pos, pos + size, "")));
    }
    text(from, to, " ")
        .ends_with(is_space)
        .then(|| (pos + 1, text(pos, to, "")))
}

/// The ranges that got new content, in the new document.
fn inserted_ranges(change: &Transaction) -> Vec<(usize, usize)> {
    let steps = change.steps().iter().enumerate();
    steps
        .filter_map(|(i, step)| {
            let Step::Replace { from, slice, .. } = step else {
                return None;
            };
            let rest = &change.maps()[i + 1..];
            let start = rest.map(*from, Bias::After);
            let end = rest.map(from + slice.size(), Bias::Before);
            (start < end).then_some((start, end))
        })
        .collect()
}

/// The ranges that changed, in the new document, without those inside another one.
fn changed_ranges(change: &Transaction) -> Vec<(usize, usize)> {
    let maps = change.maps();
    let inverted: Vec<StepMap> = maps.iter().rev().map(StepMap::invert).collect();
    let mut changes: Vec<[usize; 4]> = Vec::new();
    for (i, (step, map)) in change.steps().iter().zip(maps).enumerate() {
        let mut ranges: Vec<_> = map.old_ranges().collect();
        if ranges.is_empty() {
            touched(step, &mut ranges);
        }
        for (from, to) in ranges {
            let from = maps[i..].map(from, Bias::Before);
            let to = maps[i..].map(to, Bias::After);
            let old_from = inverted[..].map(from, Bias::Before);
            let old_to = inverted[..].map(to, Bias::After);
            let range = [old_from, old_to, from, to];
            if !changes.contains(&range) {
                changes.push(range);
            }
        }
    }
    let inside = |a: &[usize; 4], b: &[usize; 4]| {
        a[0] >= b[0] && a[1] <= b[1] && a[2] >= b[2] && a[3] <= b[3]
    };
    let alone = |a: &&[usize; 4]| !changes.iter().any(|b| b != *a && inside(a, b));
    changes
        .iter()
        .filter(alone)
        .map(|&[_, _, from, to]| (from, to))
        .collect()
}

/// The ranges of a step that moves nothing.
fn touched(step: &Step, ranges: &mut Vec<(usize, usize)>) {
    match step {
        Step::Replace { from, to, .. }
        | Step::ReplaceAround { from, to, .. }
        | Step::AddMark { from, to, .. }
        | Step::RemoveMark { from, to, .. } => ranges.push((*from, *to)),
        Step::MarkSet(steps) => steps.iter().for_each(|s| touched(s, ranges)),
        Step::Attr { .. } => {}
    }
}

/// Takes off the link from the spaces at the end of what was just written, if it does not go on
/// after them.
fn unlink_spaces(tr: &mut Transaction, from: usize, to: usize) -> Result<(), Error> {
    let end = tr.doc().resolve(to)?;
    if !end.node_before().is_some_and(|n| n.is_text()) {
        return Ok(());
    }
    let text = tr
        .doc()
        .text_with_leaves(from, to, LEAF, &|_| LEAF.to_owned());
    let spaces = utf16_len(&text[text.trim_end_matches(is_space).len()..]);
    if spaces == 0 {
        return Ok(());
    }
    let links = marks_between(tr.doc(), to - spaces, to, &MarkType::Link);
    let after = end.node_after();
    let goes_on = after.is_some_and(|n| links.iter().any(|link| n.marks().contains(link)));
    if links.is_empty() || goes_on {
        return Ok(());
    }
    let stored = tr.stored_marks().map(<[Mark]>::to_vec);
    tr.remove_mark(to - spaces, to, MarkFilter::Kind(&MarkType::Link))?;
    tr.set_stored_marks(stored);
    if tr.cursor()?.is_some() && tr.selection().range(tr.doc()).0 == to {
        tr.remove_stored_mark(&MarkType::Link)?;
    }
    Ok(())
}
