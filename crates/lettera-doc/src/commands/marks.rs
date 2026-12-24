//! Commands on marks: bold, links, colours.

use lettera_model::{schema, Attrs, MarkType, Value};

use super::{includes, with_attrs, Done};
use crate::mark::Mark;
use crate::node::Node;
use crate::resolve::ResolvedPos;
use crate::selection::Selection;
use crate::state::Transaction;
use crate::transform::MarkFilter;
use crate::Error;

/// Does the selected text have a mark of this type, with these attributes? With only a cursor,
/// would the next text have it?
pub fn is_mark_active(tr: &Transaction, kind: &MarkType, wanted: &Attrs) -> Result<bool, Error> {
    let matches = |m: &Mark| m.kind() == kind && includes(m.attrs(), wanted);
    if tr.selection().is_empty(tr.doc()) {
        return Ok(tr.active_marks()?.iter().any(matches));
    }
    // The text that cannot have the mark does not count: code in a selection that is all bold.
    let (mut total, mut matched, mut excluded) = (0, 0, 0);
    for (from, to) in tr.selection().ranges(tr.doc()) {
        tr.doc().nodes_between(from, to, |node, pos, _, _| {
            if node.def().inline_content && !node.def().allows_mark(kind) {
                return false;
            }
            if node.is_text() || !node.marks().is_empty() {
                let size = (pos + node.size()).min(to) - pos.max(from);
                total += size;
                for mark in node.marks() {
                    if matches(mark) {
                        matched += size;
                    }
                    if mark.kind() != kind && mark.def().excludes.contains(kind) {
                        excluded += size;
                    }
                }
            }
            true
        });
    }
    Ok(total > 0 && matched > 0 && matched + excluded >= total)
}

/// Can some of what is selected have the mark?
fn can_set_mark(tr: &Transaction, kind: &MarkType) -> Result<bool, Error> {
    let allowed = |marks: &[Mark]| {
        marks.iter().any(|m| m.kind() == kind)
            || !marks.iter().any(|m| m.def().excludes.contains(kind))
    };
    if let Some(cursor) = tr.cursor()? {
        let marks = tr.active_marks()?;
        return Ok(cursor.parent().def().allows_mark(kind) && allowed(&marks));
    }
    let mut found = false;
    for (from, to) in tr.selection().ranges(tr.doc()) {
        tr.doc().nodes_between(from, to, |node, _, parent, _| {
            if !found && node.is_inline() {
                found = parent.def().allows_mark(kind) && allowed(node.marks());
            }
            !found
        });
    }
    Ok(found)
}

/// Gives a mark to the selected text, or to the next one if there is only a cursor. Where there
/// already is one of the same type, the attributes that are not given stay.
pub fn set_mark(tr: &mut Transaction, kind: &MarkType, attrs: &Attrs) -> Done {
    if !can_set_mark(tr, kind)? {
        return Ok(false);
    }
    let selected = tr.selection().ranges(tr.doc());
    let merged = |old: Option<&Mark>| match old {
        Some(old) => Mark::new(kind, &with_attrs(old.attrs(), attrs)),
        None => Mark::new(kind, attrs),
    };
    if tr.selection().is_empty(tr.doc()) {
        let mut marks = tr.stored_marks().unwrap_or(&[]).to_vec();
        marks.extend(tr.selection_ends()?.0.marks());
        let mark = merged(marks.iter().find(|m| m.kind() == kind))?;
        tr.add_stored_mark(&mark)?;
        return Ok(true);
    }
    // One range for all the text in a row that gets the same mark.
    let mut ranges: Vec<(usize, usize, Result<Mark, Error>)> = Vec::new();
    for (from, to) in selected {
        let first = ranges.len();
        tr.doc().nodes_between(from, to, |node, pos, _, _| {
            if node.is_inline() {
                let mark = merged(node.marks().iter().find(|m| m.kind() == kind));
                let end = (pos + node.size()).min(to);
                match ranges[first..].last_mut() {
                    Some((_, last, same)) if *same == mark => *last = end.max(*last),
                    _ => ranges.push((pos.max(from), end, mark)),
                }
            }
            true
        });
    }
    for (from, to, mark) in ranges {
        tr.add_mark(from, to, &mark?)?;
    }
    Ok(true)
}

/// Removes the marks of a type from the selected text, or from the next one.
pub fn unset_mark(tr: &mut Transaction, kind: &MarkType) -> Done {
    for (from, to) in tr.selection().ranges(tr.doc()) {
        tr.remove_mark(from, to, MarkFilter::Kind(kind))?;
    }
    tr.remove_stored_mark(kind)?;
    Ok(true)
}

/// Gives a mark to the selected text, or removes it if all of it already has it.
pub fn toggle_mark(tr: &mut Transaction, kind: &MarkType, attrs: &Attrs) -> Done {
    if is_mark_active(tr, kind, attrs)? {
        unset_mark(tr, kind)
    } else {
        set_mark(tr, kind, attrs)
    }
}

/// Removes all the marks from the selected text.
pub fn unset_all_marks(tr: &mut Transaction) -> Done {
    if tr.selection().is_empty(tr.doc()) {
        return Ok(true);
    }
    for (from, to) in tr.selection().ranges(tr.doc()) {
        for def in schema().marks() {
            tr.remove_mark(from, to, MarkFilter::Kind(&def.kind))?;
        }
    }
    Ok(true)
}

/// Removes the marks from the selected text, or from the next one if there is only a cursor. The links
/// stay: where they go is not how they look.
pub fn clear_formatting(tr: &mut Transaction) -> Done {
    if tr.selection().is_empty(tr.doc()) {
        let mut marks = tr.active_marks()?;
        marks.retain(|mark| mark.kind() == &MarkType::Link);
        tr.ensure_marks(marks)?;
        return Ok(true);
    }
    for (from, to) in tr.selection().ranges(tr.doc()) {
        for def in schema().marks().iter().filter(|def| def.kind != MarkType::Link) {
            tr.remove_mark(from, to, MarkFilter::Kind(&def.kind))?;
        }
    }
    Ok(true)
}

/// Where the link goes that the cursor is in, or that all the selected text is of.
pub fn link(tr: &Transaction) -> Result<Option<String>, Error> {
    if !is_mark_active(tr, &MarkType::Link, &Attrs::new())? {
        return Ok(None);
    }
    let is_link = |mark: &&Mark| mark.kind() == &MarkType::Link;
    let (from, to) = tr.selection().range(tr.doc());
    let mut mark = tr.active_marks()?.iter().find(is_link).cloned();
    tr.doc().nodes_between(from, to, |node, _, _, _| {
        if mark.is_none() {
            mark = node.marks().iter().find(is_link).cloned();
        }
        mark.is_none()
    });
    Ok(match mark.as_ref().and_then(|mark| mark.attrs().get("href")) {
        Some(Value::String(href)) => Some(href.clone()),
        _ => None,
    })
}

/// Gives the selected text a link, and if it is in one, changes the whole of it. An empty address takes
/// the link away. With nothing selected the text is the address.
pub fn set_link(tr: &mut Transaction, href: &str) -> Done {
    let selection = tr.selection();
    extend_mark_range(tr, &MarkType::Link)?;
    let done = if href.is_empty() {
        unset_mark(tr, &MarkType::Link)?
    } else {
        let mut attrs = Attrs::new();
        attrs.insert("href", Value::String(href.to_owned()));
        if tr.selection().is_empty(tr.doc()) {
            if !can_set_mark(tr, &MarkType::Link)? {
                return Ok(false);
            }
            let marks = Mark::new(&MarkType::Link, &attrs)?.add_to(&tr.active_marks()?);
            if let Some(text) = Node::new_text(href, marks) {
                tr.replace_selection_with(text, false)?;
            }
            return Ok(true);
        }
        set_mark(tr, &MarkType::Link, &attrs)?
    };
    tr.set_selection(selection)?;
    Ok(done)
}

/// The text around a position that has the same mark: a whole link, for example.
pub fn mark_range(pos: &ResolvedPos, kind: &MarkType) -> Option<(usize, usize)> {
    let nodes = pos.parent().content().nodes();
    let index = pos.index(pos.depth());
    let before = match pos.text_offset() {
        0 => index.checked_sub(1),
        _ => Some(index),
    };
    let find = |node: &Node| node.marks().iter().find(|m| m.kind() == kind).cloned();
    let (start, mark) = [Some(index), before]
        .into_iter()
        .flatten()
        .find_map(|i| Some((i, find(nodes.get(i)?)?)))?;
    let has = |node: &&Node| node.marks().contains(&mark);
    let first = start - nodes[..start].iter().rev().take_while(has).count();
    let last = start + nodes[start..].iter().take_while(has).count();
    let depth = pos.depth();
    Some((
        pos.pos_at_index(first, depth),
        pos.pos_at_index(last, depth),
    ))
}

/// Extends the selection to all the text around it that has the same mark.
pub fn extend_mark_range(tr: &mut Transaction, kind: &MarkType) -> Done {
    let (from, to) = tr.selection_ends()?;
    if let Some((start, end)) = mark_range(&from, kind) {
        if start <= from.pos() && end >= to.pos() {
            tr.set_selection(Selection::Text {
                anchor: start,
                head: end,
            })?;
        }
    }
    Ok(true)
}
