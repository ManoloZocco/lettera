//! The commands of the menus that look at whole blocks: what the selected ones are, what to turn
//! them into, callouts, plain text, copies and snippets.

use lettera_model::{Attrs, NodeType, Value};

use super::lists::is_list;
use super::{
    clear_nodes, is_node_active, lift, set_node, toggle_list, toggle_node, toggle_wrap,
    update_attributes, wrap_in, Done,
};
use crate::fragment::Fragment;
use crate::map::Bias;
use crate::node::{node_def, Node};
use crate::selection::Selection;
use crate::slice::Slice;
use crate::state::Transaction;
use crate::structure::{insert_point, Markup};
use crate::Error;

/// A type of block that the selected ones can be turned into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockType {
    Paragraph,
    Heading(u8),
    BulletList,
    OrderedList,
    TaskList,
    Blockquote,
    CodeBlock,
}

/// What the selected blocks are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CurrentBlock {
    One(BlockType),
    /// Blocks of text of different types.
    Mixed,
    /// None of the types that a menu can offer.
    Unknown,
}

fn level(level: u8) -> Attrs {
    let mut attrs = Attrs::new();
    attrs.insert("level", Value::Number(f64::from(level)));
    attrs
}

impl BlockType {
    /// The type of a block, if a menu can offer it.
    pub fn of(node: &Node) -> Option<Self> {
        Some(match node.kind() {
            NodeType::Paragraph => BlockType::Paragraph,
            NodeType::Heading => match node.attrs().get("level") {
                Some(Value::Number(n)) if [1., 2., 3.].contains(n) => BlockType::Heading(*n as u8),
                _ => return None,
            },
            NodeType::BulletList => BlockType::BulletList,
            NodeType::OrderedList => BlockType::OrderedList,
            NodeType::TaskList => BlockType::TaskList,
            NodeType::Blockquote => BlockType::Blockquote,
            NodeType::CodeBlock => BlockType::CodeBlock,
            _ => return None,
        })
    }

    fn kind(self) -> NodeType {
        match self {
            BlockType::Paragraph => NodeType::Paragraph,
            BlockType::Heading(_) => NodeType::Heading,
            BlockType::BulletList => NodeType::BulletList,
            BlockType::OrderedList => NodeType::OrderedList,
            BlockType::TaskList => NodeType::TaskList,
            BlockType::Blockquote => NodeType::Blockquote,
            BlockType::CodeBlock => NodeType::CodeBlock,
        }
    }

    fn attrs(self) -> Attrs {
        match self {
            BlockType::Heading(n) => level(n),
            _ => Attrs::new(),
        }
    }
}

/// Turns the selected blocks into a type, whatever is around them, keeping their text and its
/// marks. Done again it changes nothing.
pub fn turn_into(tr: &mut Transaction, target: BlockType) -> Done {
    let def = node_def(&target.kind())?;
    // An item that is already in such a list would lose its nesting, and split the list.
    let (from, to) = tr.selection_ends()?;
    let list = from.block_range(&to, &is_list);
    if list.is_some_and(|list| list.parent().kind() == &def.kind) {
        return Ok(false);
    }
    let before = tr.doc().clone();
    tr.attempt(|tr| {
        if target != BlockType::CodeBlock {
            code_to_paragraphs(tr)?;
        }
        clear_nodes(tr)?;
        match target {
            BlockType::BulletList | BlockType::OrderedList => {
                toggle_list(tr, &Markup::new(def), node_def(&NodeType::ListItem)?)?
            }
            BlockType::TaskList => {
                toggle_list(tr, &Markup::new(def), node_def(&NodeType::TaskItem)?)?
            }
            BlockType::Blockquote => wrap_in(tr, &Markup::new(def))?,
            _ => set_node(tr, def, &target.attrs())?,
        };
        // Even if the blocks already were of this type, what was around them can be gone.
        Ok(*tr.doc() != before)
    })
}

/// Turns the selected code into paragraphs, its line breaks into real ones: as they are, a
/// paragraph would lose them when the document is saved.
fn code_to_paragraphs(tr: &mut Transaction) -> Result<(), Error> {
    let paragraph = node_def(&NodeType::Paragraph)?;
    let since = tr.steps().len();
    let mut code = Vec::new();
    for (from, to) in tr.selection().ranges(tr.doc()) {
        tr.doc().nodes_between(from, to, |node, pos, _, _| {
            if node.is_textblock() && node.def().code {
                code.push(pos + 1);
            }
            true
        });
    }
    for start in code {
        let start = tr.mapped(since, start);
        tr.set_block_type(start, start, paragraph, None)?;
    }
    Ok(())
}

/// The type of the selected blocks. What is around them counts first: a paragraph in a list is
/// the list.
pub fn current_block(tr: &Transaction) -> CurrentBlock {
    let (from, to) = tr.selection().range(tr.doc());
    let mut seen: Option<(NodeType, Option<Value>)> = None;
    let mut mixed = false;
    if from < to {
        tr.doc().nodes_between(from, to, |node, _, _, _| {
            if node.is_textblock() {
                let level = node.attrs().get("level");
                let block = (node.kind().clone(), level.cloned());
                mixed |= seen.as_ref().is_some_and(|seen| *seen != block);
                seen = Some(block);
            }
            !mixed
        });
    }
    if mixed {
        return CurrentBlock::Mixed;
    }
    let types = [
        BlockType::CodeBlock,
        BlockType::Blockquote,
        BlockType::TaskList,
        BlockType::OrderedList,
        BlockType::BulletList,
        BlockType::Heading(1),
        BlockType::Heading(2),
        BlockType::Heading(3),
        BlockType::Paragraph,
    ];
    let active =
        |t: &BlockType| node_def(&t.kind()).is_ok_and(|def| is_node_active(tr, def, &t.attrs()));
    let found = types.into_iter().find(active);
    found.map_or(CurrentBlock::Unknown, CurrentBlock::One)
}

/// The blocks that a menu turns on and off one by one: a second time they are paragraphs again, or
/// go out of the list or the quote.
pub fn toggle_block(tr: &mut Transaction, target: BlockType) -> Done {
    let def = node_def(&target.kind())?;
    match target {
        BlockType::Paragraph => set_node(tr, def, &Attrs::new()),
        BlockType::Heading(_) | BlockType::CodeBlock => toggle_node(tr, def, &target.attrs()),
        BlockType::Blockquote => toggle_wrap(tr, &Markup::new(def)),
        BlockType::BulletList | BlockType::OrderedList => {
            toggle_list(tr, &Markup::new(def), node_def(&NodeType::ListItem)?)
        }
        BlockType::TaskList => toggle_list(tr, &Markup::new(def), node_def(&NodeType::TaskItem)?),
    }
}

/// Aligns the selected paragraphs and headings: `left`, `center`, `right` or `justify`.
pub fn set_text_align(tr: &mut Transaction, align: &str) -> Done {
    let mut attrs = Attrs::new();
    attrs.insert("textAlign", Value::String(align.to_owned()));
    let mut done = false;
    for kind in [NodeType::Heading, NodeType::Paragraph] {
        done |= update_attributes(tr, node_def(&kind)?, &attrs)?;
    }
    Ok(done)
}

fn callout(kind: &str) -> Result<Markup, Error> {
    let mut attrs = Attrs::new();
    attrs.insert("type", Value::String(kind.to_owned()));
    Ok(Markup {
        attrs: Some(attrs),
        ..Markup::new(node_def(&NodeType::Callout)?)
    })
}

fn in_callout(tr: &Transaction) -> Result<bool, Error> {
    let def = node_def(&NodeType::Callout)?;
    Ok(is_node_active(tr, def, &Attrs::new()))
}

/// Puts the selected blocks in a callout of a type, or takes them out of the one they are in,
/// whatever its type.
pub fn toggle_callout(tr: &mut Transaction, kind: &str) -> Done {
    if in_callout(tr)? {
        lift(tr)
    } else {
        wrap_in(tr, &callout(kind)?)
    }
}

/// Gives a type to the callout around the selection, or puts the selection in a new one.
pub fn set_callout_type(tr: &mut Transaction, kind: &str) -> Done {
    let markup = callout(kind)?;
    if in_callout(tr)? {
        update_attributes(tr, markup.def, &markup.attrs.unwrap_or_default())
    } else {
        wrap_in(tr, &markup)
    }
}

fn joined(content: Fragment, open_start: usize, open_end: usize) -> Slice {
    Slice {
        open_start,
        open_end,
        ..Slice::closed(content)
    }
}

/// Inserts a text as it is. Every line is a paragraph, and empty lines only separate; the first
/// and the last join the text around the cursor, and all take its format. In the code the text keeps its line breaks.
pub fn insert_plain_text(tr: &mut Transaction, text: &str) -> Done {
    let (from, _) = tr.selection_ends()?;
    if from.parent().def().code {
        tr.insert_text(&text.replace("\r\n", "\n").replace('\r', "\n"))?;
        return Ok(true);
    }
    let marks = from.marks();
    let paragraph = node_def(&NodeType::Paragraph)?;
    let mut lines: Vec<&str> = text.split(['\r', '\n']).collect();
    // The empty text before the first break, or after the last, is a line too.
    let last = lines.len() - 1;
    let mut index = 0;
    lines.retain(|line| {
        index += 1;
        !line.is_empty() || index == 1 || index == last + 1
    });
    let line = |line: &&str| {
        let text = Node::new_text(*line, marks.clone());
        Node::plain(paragraph, Fragment::from_nodes(text.into_iter().collect()))
    };
    let lines = Fragment::from_nodes(lines.iter().map(line).collect());
    tr.replace_selection(&joined(lines, 1, 1))?;
    Ok(true)
}

/// Puts a copy of what is selected right after it. Not of cells: their copy inside the table
/// would change its shape.
pub fn duplicate_selection(tr: &mut Transaction) -> Done {
    let selection = tr.selection();
    if selection.is_empty(tr.doc()) || matches!(selection, Selection::Cells { .. }) {
        return Ok(false);
    }
    let (_, to) = selection.range(tr.doc());
    let copy = selection.content(tr.doc())?;
    tr.replace_range(to, to, &copy)?;
    Ok(true)
}

/// The abbreviation that ends at the cursor, as an index in `triggers`: the longest one, if it is
/// at the start of the block or after a space.
pub fn trigger_before_cursor(tr: &Transaction, triggers: &[&str]) -> Result<Option<usize>, Error> {
    let Some(cursor) = tr.cursor()?.filter(|c| c.parent().is_textblock()) else {
        return Ok(None);
    };
    let before = cursor
        .parent()
        .text_with_leaves(0, cursor.parent_offset(), "", &|_| "\u{fffc}".to_owned());
    let ends = |trigger: &str| {
        let rest = before
            .strip_suffix(trigger)
            .filter(|_| !trigger.is_empty())?;
        rest.chars()
            .next_back()
            .is_none_or(char::is_whitespace)
            .then_some(())
    };
    let found = (0..triggers.len()).filter(|&i| ends(triggers[i]).is_some());
    // Of two that are the same, the first.
    Ok(found.rev().max_by_key(|&i| triggers[i].len()))
}

/// Puts some blocks, and then a text, in place of what is between two positions. The first and
/// the last paragraph join the line around them: a few words stay inside the sentence. The cursor
/// goes to the end.
pub fn insert_blocks(
    tr: &mut Transaction,
    from: usize,
    to: usize,
    blocks: &Fragment,
    then: &str,
) -> Done {
    let since = tr.steps().len();
    let open =
        |node: Option<&Node>| usize::from(node.is_some_and(|n| n.kind() == &NodeType::Paragraph));
    let (start, end) = (open(blocks.first()), open(blocks.last()));
    tr.replace_range(from, to, &joined(blocks.clone(), start, end))?;
    let mut last = tr.doc().resolve(tr.mapped(since, to))?;
    // After a list or a heading the rest of the line is a paragraph of its own.
    if last.parent().is_textblock() && last.parent_offset() == 0 {
        last = tr.doc().resolve(last.before(last.depth()))?;
    }
    tr.set_selection(Selection::near(&last, Bias::Before))?;
    if !then.is_empty() {
        tr.insert_text(then)?;
    }
    Ok(true)
}

/// Puts a line across the page where the cursor is, in place of what is selected. The cursor goes
/// after it, in a new paragraph if there is nothing.
pub fn insert_rule(tr: &mut Transaction) -> Done {
    let rule = node_def(&NodeType::HorizontalRule)?;
    let (_, to) = tr.selection().range(tr.doc());
    let since = tr.steps().len();
    tr.replace_selection_with(Node::plain(rule, Fragment::empty()), false)?;
    if tr.steps().len() == since {
        return Ok(false);
    }
    let mut after = tr.mapped(since, to);
    let at = tr.doc().resolve(after)?;
    if at.parent().is_textblock() {
        if at.parent_offset() == 0 {
            // The second half of the paragraph that the line divided.
            tr.set_selection(Selection::cursor(after))?;
            return Ok(true);
        }
        after = at.after(at.depth()) + 1;
    }
    if tr.doc().resolve(after)?.node_after().is_none() {
        let paragraph = node_def(&NodeType::Paragraph)?;
        tr.insert(after, Node::plain(paragraph, Fragment::empty()))?;
    }
    tr.set_selection(Selection::near(&tr.doc().resolve(after)?, Bias::After))?;
    Ok(true)
}

/// The attributes of a picture, by its address.
pub fn picture(src: impl Into<String>) -> Attrs {
    let mut attrs = Attrs::new();
    attrs.insert("src", Value::String(src.into()));
    attrs
}

/// Changes some attributes of the picture that is at a position. The selection stays where it is.
pub fn change_picture(tr: &mut Transaction, pos: usize, attrs: &Attrs) -> Done {
    let old = match tr.doc().node_at(pos) {
        Some(node) if node.kind() == &NodeType::Image => node.attrs().clone(),
        _ => return Ok(false),
    };
    let mut new = old.clone();
    for (name, value) in attrs.iter() {
        if old.get(name).is_some() {
            new.insert(name, value.clone());
        }
    }
    if new != old {
        // In one step that has a place: what is written in its caption is undone together.
        let selected = tr.selection() == Selection::Node(pos);
        tr.set_node_markup(pos, None, Some(&new))?;
        if selected {
            tr.set_selection(Selection::Node(pos))?;
        }
    }
    Ok(true)
}

/// Puts some pictures, by their attributes, in place of what is between two positions, each in a block
/// of its own. If that is what is selected, the cursor goes after them.
pub fn insert_pictures(tr: &mut Transaction, from: usize, to: usize, pictures: &[Attrs]) -> Done {
    if pictures.is_empty() {
        return Ok(false);
    }
    let def = node_def(&NodeType::Image)?;
    let picture = |attrs: &Attrs| Node::new(def, Some(attrs), Fragment::empty(), Vec::new());
    let pictures = Fragment::from_nodes(pictures.iter().map(picture).collect());
    let (since, selected) = (tr.steps().len(), tr.selection().range(tr.doc()));
    let (mut start, mut end) = (from, to);
    // Beside a paragraph with a text, not in the middle of it: at its end it would leave an empty one.
    if from == to && !tr.doc().resolve(from)?.parent().content().is_empty() {
        if let Some(point) = insert_point(tr.doc(), from, &NodeType::Image)? {
            (start, end) = (point, point);
        }
    }
    tr.replace_range(start, end, &Slice::closed(pictures))?;
    if selected == (from, to) {
        let end = tr.doc().resolve(tr.mapped(since, end))?;
        tr.set_selection(Selection::near(&end, Bias::After))?;
    }
    Ok(true)
}
