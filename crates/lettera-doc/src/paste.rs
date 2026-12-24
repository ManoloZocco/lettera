//! What a text from another program becomes: the signs of Markdown a format, the addresses links,
//! the LaTeX formulas.

use std::ops::Range;

use lettera_model::{Attrs, MarkType, NodeType};

use crate::autolink::link_to;
use crate::commands::{paste_cells, set_mark, Done};
use crate::content::valid_content;
use crate::fragment::push_node;
use crate::latex::find_bare_latex;
use crate::linkify::{find_addresses, is_likely};
use crate::mark::Mark;
use crate::node::{node_def, utf16_len, Node};
use crate::state::Transaction;
use crate::transform::Transform;
use crate::typing::is_space;
use crate::{Error, Fragment, Slice};

/// Stands for something that is not text, or that stays as it is.
const OBJECT: char = '\u{fffc}';

/// Pastes something in place of the selection. With `convert`, for what comes from another
/// program, the text written in Markdown or in LaTeX takes its format. An address goes on the
/// selected text as a link.
pub fn paste(tr: &mut Transaction, slice: &Slice, convert: bool) -> Done {
    if let Some(link) = link_for_selection(tr, slice)? {
        if set_mark(tr, &MarkType::Link, link.attrs())? {
            return Ok(true);
        }
    }
    if paste_cells(tr, slice)? {
        return Ok(true);
    }
    let in_code = tr.selection_ends()?.0.parent().def().code;
    if convert && !in_code {
        tr.replace_selection(&converted(slice)?)?;
    } else {
        tr.replace_selection(slice)?;
    }
    Ok(true)
}

fn link_for_selection(tr: &Transaction, slice: &Slice) -> Result<Option<Mark>, Error> {
    let (from, to) = tr.selection_ends()?;
    if from.pos() == to.pos() {
        return Ok(None);
    }
    let text: String = slice.content.iter().map(Node::text_content).collect();
    match &find_addresses(&text)[..] {
        [address] if address.range == (0..text.len()) && is_likely(&text) => {
            link_to(address, &text)
        }
        _ => Ok(None),
    }
}

/// The slice with the formats, the links and the formulas that its text has.
fn converted(slice: &Slice) -> Result<Slice, Error> {
    let inline = slice.content.first().is_some_and(Node::is_inline);
    let mut slice = slice.clone();
    if inline {
        let paragraph = Node::plain(node_def(&NodeType::Paragraph)?, slice.content);
        slice = Slice {
            content: Fragment::from(paragraph),
            open_start: 1,
            open_end: 1,
        };
    }
    let mut content = Vec::new();
    for node in slice.content.iter() {
        content.extend(convert_node(node, true)?);
    }
    let content = Fragment::from_nodes(content);
    // A formula on a line of its own does not join the text around, unlike what it replaces.
    let open = |levels: usize, next: fn(&Fragment) -> Option<&Node>| {
        let mut node = next(&content);
        let mut open = 0;
        while let Some(inner) = node.filter(|n| open < levels && n.kind() != &NodeType::MathBlock) {
            open += 1;
            node = next(inner.content());
        }
        open
    };
    Ok(Slice {
        open_start: open(slice.open_start, Fragment::first),
        open_end: open(slice.open_end, Fragment::last),
        content,
    })
}

/// What a node becomes: more than one, if there is a formula that goes on a line of its own.
fn convert_node(node: &Node, lines: bool) -> Result<Vec<Node>, Error> {
    if node.is_textblock() {
        if node.def().code {
            return Ok(vec![node.clone()]);
        }
        return convert_text(node, lines && node.kind() == &NodeType::Paragraph);
    }
    if node.is_leaf() {
        return Ok(vec![node.clone()]);
    }
    let children = |lines: bool| -> Result<Fragment, Error> {
        let mut children = Vec::new();
        for child in node.content().iter() {
            children.extend(convert_node(child, lines)?);
        }
        Ok(Fragment::from_nodes(children))
    };
    let mut content = children(true)?;
    // An item of a list starts with a paragraph: there the formula stays in it.
    if !valid_content(node.def(), &content) && valid_content(node.def(), node.content()) {
        content = children(false)?;
    }
    Ok(vec![node.copy(content)])
}

/// The text of a block, with where each piece of it is.
struct Text {
    text: String,
    /// For each piece, its first byte and its position.
    pieces: Vec<(usize, usize)>,
}

impl Text {
    /// The text without that inside these marks, which stays as it is.
    fn new(block: &Node, kept: &[MarkType]) -> Self {
        let mut all = Text {
            text: String::new(),
            pieces: Vec::new(),
        };
        let mut pos = 0;
        for node in block.content().iter() {
            all.pieces.push((all.text.len(), pos));
            let keep = node.marks().iter().any(|m| kept.contains(m.kind()));
            match node.text().filter(|_| !keep) {
                Some(text) => all.text += text,
                None => all.text.push(OBJECT),
            }
            pos += node.size();
        }
        all.pieces.push((all.text.len(), pos));
        all
    }

    /// The position of a byte.
    fn at(&self, byte: usize) -> usize {
        let after = self.pieces.partition_point(|(start, _)| *start <= byte);
        let (start, pos) = self.pieces[after.max(1) - 1];
        pos + utf16_len(&self.text[start..byte])
    }
}

/// A text between two signs: all of it, and what is inside.
type Found = (Range<usize>, Range<usize>);

const MARKS: [(&str, MarkType); 6] = [
    ("**", MarkType::Bold),
    ("__", MarkType::Bold),
    ("~~", MarkType::Strike),
    ("==", MarkType::Highlight),
    ("*", MarkType::Italic),
    ("_", MarkType::Italic),
];

fn convert_text(block: &Node, lines: bool) -> Result<Vec<Node>, Error> {
    use MarkType::{Code, Link};
    let mut change = Transform::new(block.clone());
    // The formulas that go on a line of their own: where they were, after how many steps.
    let mut alone = Vec::new();

    add_marks(&mut change, find_code, &Code)?;
    let text = Text::new(change.doc(), &[Code]);
    for (all, inside) in find_double_dollars(&text.text).into_iter().rev() {
        put_formula(&mut change, &text, all, inside, lines.then_some(&mut alone))?;
    }
    let text = Text::new(change.doc(), &[Code]);
    for (all, inside) in find_dollars(&text.text).into_iter().rev() {
        put_formula(&mut change, &text, all, inside, None)?;
    }
    for (sign, kind) in MARKS {
        add_marks(&mut change, |text| find_signed(text, sign), &kind)?;
    }
    let text = Text::new(change.doc(), &[Code, Link]);
    for address in find_addresses(&text.text) {
        let link = match &text.text[address.range.clone()] {
            own if is_likely(own) => link_to(&address, &text.text)?,
            _ => None,
        };
        if let Some(link) = link {
            let (from, to) = (text.at(address.range.start), text.at(address.range.end));
            change.add_mark(from, to, &link)?;
        }
    }
    let text = Text::new(change.doc(), &[Code, Link]);
    for all in find_bare_latex(&text.text).into_iter().rev() {
        let equation = lines && text.text[all.clone()].contains('=');
        let alone = equation.then_some(&mut alone);
        put_formula(&mut change, &text, all.clone(), all, alone)?;
    }

    let alone: Vec<usize> = alone
        .iter()
        .map(|&(n, pos)| change.mapped(n, pos))
        .collect();
    split(change.doc(), &alone)
}

/// Takes out of a paragraph the formulas at these positions.
fn split(block: &Node, alone: &[usize]) -> Result<Vec<Node>, Error> {
    if alone.is_empty() {
        return Ok(vec![block.clone()]);
    }
    let mut blocks = Vec::new();
    let mut line = Vec::new();
    let end_line = |line: &mut Vec<Node>, blocks: &mut Vec<Node>| {
        let line = std::mem::take(line);
        let blank = |n: &Node| n.text().is_some_and(|text| text.chars().all(is_space));
        if !line.iter().all(blank) {
            blocks.push(block.copy(Fragment::from_nodes(line)));
        }
    };
    let mut pos = 0;
    for node in block.content().iter() {
        if alone.contains(&pos) {
            end_line(&mut line, &mut blocks);
            let formula = node_def(&NodeType::MathBlock)?;
            blocks.push(Node::plain(formula, node.content().clone()));
        } else {
            push_node(&mut line, node.clone());
        }
        pos += node.size();
    }
    end_line(&mut line, &mut blocks);
    Ok(blocks)
}

fn add_marks(
    change: &mut Transform,
    find: impl Fn(&str) -> Vec<Found>,
    kind: &MarkType,
) -> Result<(), Error> {
    let text = Text::new(change.doc(), &[MarkType::Code]);
    let mark = Mark::new(kind, &Attrs::default())?;
    // From the last: the positions of the others stay good.
    for (all, inside) in find(&text.text).into_iter().rev() {
        let [start, from, to, end] =
            [all.start, inside.start, inside.end, all.end].map(|byte| text.at(byte));
        change.delete(to, end)?;
        change.delete(start, from)?;
        change.add_mark(start, start + (to - from), &mark)?;
    }
    Ok(())
}

fn put_formula(
    change: &mut Transform,
    text: &Text,
    all: Range<usize>,
    inside: Range<usize>,
    alone: Option<&mut Vec<(usize, usize)>>,
) -> Result<(), Error> {
    let source = &text.text[inside];
    let formula = node_def(&NodeType::MathInline)?;
    let Some(source) = Node::new_text(source, Vec::new()).filter(|_| !source.contains(OBJECT))
    else {
        return Ok(());
    };
    let (from, to) = (text.at(all.start), text.at(all.end));
    change.replace_with(from, to, Node::plain(formula, source))?;
    if let Some(alone) = alone {
        alone.push((change.steps().len(), from));
    }
    Ok(())
}

/// Looks for something at each byte where it could start, going on from where it ends.
fn find_all(text: &str, sign: &str, find: impl Fn(usize) -> Option<Found>) -> Vec<Found> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(start) = text[from..].find(sign).map(|at| from + at) {
        match find(start) {
            Some((all, inside)) => {
                from = all.end;
                found.push((all, inside));
            }
            None => from = start + text[start..].chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

/// `**like this**`, after a space.
fn find_signed(text: &str, sign: &str) -> Vec<Found> {
    let only_space = |inside: &str| inside.chars().all(is_space);
    find_all(text, sign, |start| {
        if !text[..start].chars().next_back().is_none_or(is_space) {
            return None;
        }
        let from = start + sign.len();
        let to = from + text[from..].find(&sign[..1])?;
        let end = to + sign.len();
        if !text[to..].starts_with(sign) || only_space(&text[from..to]) {
            return None;
        }
        // Another sign after some spaces: this one was not the end.
        let after = &text[end..];
        let next = after.trim_start_matches(is_space);
        let goes_on = next.len() < after.len() && next.starts_with(sign);
        (!goes_on).then_some((start..end, from..to))
    })
}

/// `` `code` ``, between single signs.
fn find_code(text: &str) -> Vec<Found> {
    find_all(text, "`", |start| {
        let from = start + 1;
        let to = from + text[from..].find('`')?;
        let single = !text[..start].ends_with('`') && !text[to + 1..].starts_with('`');
        (single && to > from).then_some((start..to + 1, from..to))
    })
}

/// `$$x$$`
fn find_double_dollars(text: &str) -> Vec<Found> {
    find_all(text, "$$", |start| {
        let from = start + 2;
        let to = from + text[from..].find("$$")?;
        let inside = text[from..to].trim_start_matches(is_space);
        let from = to - inside.len();
        let inside = from..from + inside.trim_end_matches(is_space).len();
        (!inside.is_empty()).then_some((start..to + 2, inside))
    })
}

/// `$x$`, with the rules of Pandoc: a price like «5$ today and 10$ tomorrow» is not a formula.
fn find_dollars(text: &str) -> Vec<Found> {
    find_all(text, "$", |start| {
        let from = start + 1;
        let to = from + text[from..].find(['$', '\n'])?;
        let inside = &text[from..to];
        let after = text[to..].strip_prefix('$')?;
        let good = !text[..start].ends_with(['\\', '$'])
            && !inside.is_empty()
            && !inside.starts_with(is_space)
            && !inside.ends_with(|c| is_space(c) || c == '\\')
            && !after.starts_with(|c: char| c == '$' || c.is_ascii_digit());
        good.then_some((start..to + 1, from..to))
    })
}
