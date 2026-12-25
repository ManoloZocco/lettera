//! What typing changes by itself: Markdown shortcuts, typographic signs, pairs of brackets.
//!
//! Each rule looks at the text of the line up to the cursor, after the last character was typed,
//! and answers whether it changed something, like a command.

use lettera_model::{Attrs, MarkType, NodeType, Value};

use crate::commands::{find_ancestor, split_list_item, toggle_list, update_attributes, Done};
use crate::mark::Mark;
use crate::node::{node_def, utf16_len, Node};
use crate::resolve::ResolvedPos;
use crate::selection::Selection;
use crate::state::{State, Transaction};
use crate::structure::{can_join, find_wrapping, Markup};
use crate::Error;

/// What the user wants typing to do, besides the Markdown shortcuts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Typing {
    /// Curly quotes, dashes, arrows, fractions.
    pub typography: bool,
    /// An open bracket brings its closing one.
    pub close_brackets: bool,
}

/// What came after the text of the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// Nothing: the last character of the line was just typed.
    Typed,
    /// Enter, not yet done: it counts as a space.
    Enter,
}

/// What a text typed now does.
#[derive(Debug, Clone)]
pub(crate) struct Typed {
    /// The text, as it was typed.
    pub(crate) text: Transaction,
    /// What it became, from the state after `text`.
    pub(crate) conversion: Option<Transaction>,
}

impl Typed {
    fn plain(text: Transaction) -> Self {
        Typed {
            text,
            conversion: None,
        }
    }
}

/// The text of the block up to the cursor, from the last thing that is not text.
struct Line {
    text: String,
    /// The position of the start of the text.
    start: usize,
    /// What comes before: `None` at the start of the block, a line break, or [`OBJECT`].
    lead: Option<char>,
    end: End,
}

/// Stands for something that is not text.
const OBJECT: char = '\u{fffc}';

type Rule = fn(&mut Transaction, &Line) -> Done;

/// The shortcuts that come before the brackets.
const FIRST: [Rule; 4] = [highlight, code_block, task, image];
const LAST: [Rule; 9] = [
    strike,
    ordered_list,
    italic,
    horizontal_rule,
    heading,
    code,
    bullet_list,
    quote,
    bold,
];

/// The spaces of JavaScript, as the rules of the app see them.
pub(crate) fn is_space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}

impl Line {
    fn new(cursor: &ResolvedPos, end: End) -> Self {
        let mut line = Line {
            text: String::new(),
            start: cursor.pos() - cursor.parent_offset(),
            lead: None,
            end,
        };
        let mut pos = line.start;
        for node in cursor.parent().content().iter() {
            if pos >= cursor.pos() {
                break;
            }
            match node.text() {
                Some(_) if pos + node.size() > cursor.pos() => {
                    line.text += node.cut_text(0, cursor.pos() - pos).text().unwrap_or("");
                }
                Some(text) => line.text += text,
                None => {
                    line.text.clear();
                    line.start = pos + node.size();
                    let line_break = node.kind() == &NodeType::HardBreak;
                    line.lead = Some(if line_break { '\n' } else { OBJECT });
                }
            }
            pos += node.size();
        }
        // A line break of the file, kept in the text, is one too.
        if let Some(end) = line.text.rfind('\n') {
            line.start = line.at(end + 1);
            line.lead = Some('\n');
            line.text.drain(..=end);
        }
        line
    }

    /// The position of a byte of the text.
    fn at(&self, byte: usize) -> usize {
        self.start + utf16_len(&self.text[..byte])
    }

    fn cursor(&self) -> usize {
        self.at(self.text.len())
    }

    /// The character before a byte.
    fn before(&self, byte: usize) -> Option<char> {
        self.text[..byte].chars().next_back().or(self.lead)
    }

    fn after_space(&self, byte: usize) -> bool {
        self.before(byte).is_none_or(is_space)
    }

    /// The whole block without the space that ends it, for the shortcuts at the start of a block.
    fn whole(&self) -> Option<&str> {
        if self.lead.is_some() {
            return None;
        }
        match self.end {
            End::Enter => Some(&self.text),
            End::Typed => self.text.strip_suffix(is_space),
        }
    }

    /// The whole line, without the spaces at its start.
    fn marker(&self) -> Option<&str> {
        self.whole().map(|text| text.trim_start_matches(is_space))
    }
}

/// Types a text in place of the selection.
pub(crate) fn type_text(state: &State, text: &str, typing: Typing) -> Result<Typed, Error> {
    let plain = || {
        let mut plain = state.transaction();
        plain.insert_text(text).map(|_| plain)
    };
    let (from, to) = state.selection().ends(state.doc())?;
    let in_text = matches!(state.selection(), Selection::Text { .. });
    if !in_text || !from.parent().def().inline_content {
        return Ok(Typed::plain(plain()?));
    }
    let mut at_range = state.transaction();
    at_range.insert_text_at(text, from.pos(), to.pos())?;
    let literal = is_literal(&from);
    let typed = state.apply(&at_range);
    let end = typed.doc().resolve(from.pos() + utf16_len(text))?;
    let line = (!literal).then(|| Line::new(&end, End::Typed));
    let convert = |rules: &[Rule]| match &line {
        Some(line) => first(&typed, line, rules),
        None => Ok(None),
    };
    let mut conversion = convert(&FIRST)?;
    if conversion.is_none() && typing.close_brackets {
        if let Some(pair) = bracket(state, text, &from, &to)? {
            return Ok(Typed::plain(pair));
        }
    }
    if conversion.is_none() && typing.typography {
        conversion = convert(&[typography])?;
    }
    if conversion.is_none() {
        conversion = convert(&LAST)?;
    }
    let within = conversion.is_some() || from.same_parent(&to);
    Ok(Typed {
        text: if within { at_range } else { plain()? },
        conversion,
    })
}

/// The abbreviation that ends at the cursor becomes what it stands for. A sign after it, just typed
/// or Enter, says that it is finished.
pub(crate) fn expand(
    state: &State,
    short: &[(String, String)],
    end: End,
) -> Result<Option<Transaction>, Error> {
    let mut tr = state.transaction();
    let Some(cursor) = tr.cursor()?.filter(|_| !short.is_empty()) else {
        return Ok(None);
    };
    if !cursor.parent().def().inline_content || is_literal(&cursor) {
        return Ok(None);
    }
    let line = Line::new(&cursor, end);
    let ends_word = |c: &char| !c.is_alphanumeric() && !"'’-_".contains(*c);
    let sign = match end {
        End::Enter => "",
        End::Typed => match line.text.chars().next_back().filter(ends_word) {
            Some(c) => &line.text[line.text.len() - c.len_utf8()..],
            None => return Ok(None),
        },
    };
    let word = &line.text[..line.text.len() - sign.len()];
    // The sign can come just after some code.
    if is_literal(&state.doc().resolve(line.at(word.len()))?) {
        return Ok(None);
    }
    let is_whole = |typed: &str| {
        let start = word.len() - typed.len();
        !typed.is_empty() && line.before(start).is_none_or(|c| ends_word(&c))
    };
    let found = short
        .iter()
        .filter_map(|(typed, long)| {
            if word.ends_with(typed.as_str()) {
                return Some((typed.len(), long.clone()));
            }
            // At the start of a sentence it has a capital, and so has what it stands for.
            let capital = capitalized(typed);
            let size = capital.len();
            word.ends_with(&capital).then(|| (size, capitalized(long)))
        })
        .filter(|(size, _)| is_whole(&word[word.len() - size..]))
        .max_by_key(|(size, _)| *size);
    let Some((size, long)) = found else {
        return Ok(None);
    };
    let from = line.at(word.len() - size);
    tr.insert_text_at(&format!("{long}{sign}"), from, line.cursor())?;
    Ok(Some(tr))
}

fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).collect()
}

/// The shortcuts that Enter completes, instead of starting a new block.
pub(crate) fn convert_on_enter(state: &State) -> Result<Option<Transaction>, Error> {
    let Some(cursor) = state.transaction().cursor()? else {
        return Ok(None);
    };
    if !cursor.parent().def().inline_content || is_literal(&cursor) {
        return Ok(None);
    }
    let line = Line::new(&cursor, End::Enter);
    let block = [horizontal_rule, heading, bullet_list, quote];
    let mut rules: Vec<Rule> = vec![code_block];
    // In an item of a list Enter starts the next one, and comes before some of them.
    let item = cursor.depth().checked_sub(1).map(|d| cursor.node(d).def());
    let item = item.filter(|def| matches!(def.kind, NodeType::TaskItem | NodeType::ListItem));
    let lists: [Rule; 2] = [task, ordered_list];
    let in_list_item = item.is_some_and(|def| def.kind == NodeType::ListItem);
    if in_list_item {
        rules.extend(lists);
    }
    if let Some(item) = item {
        let converted = first(state, &line, &rules)?;
        if converted.is_some() || split_list_item(&mut state.transaction(), item)? {
            return Ok(converted);
        }
        rules.clear();
    }
    if !in_list_item {
        rules.extend(lists);
    }
    rules.extend(block);
    first(state, &line, &rules)
}

/// The shortcuts in a text that is already there: the one that an input method just composed.
pub(crate) fn convert_composed(
    state: &State,
    typing: Typing,
) -> Result<Option<Transaction>, Error> {
    let Some(cursor) = state.transaction().cursor()? else {
        return Ok(None);
    };
    if !cursor.parent().def().inline_content || is_literal(&cursor) {
        return Ok(None);
    }
    let line = Line::new(&cursor, End::Typed);
    let typography: &[Rule] = if typing.typography {
        &[typography]
    } else {
        &[]
    };
    first(state, &line, &[&FIRST, typography, &LAST].concat())
}

/// Backspace inside an empty pair of brackets deletes both.
pub(crate) fn delete_pair(tr: &mut Transaction) -> Done {
    let Some(cursor) = tr.cursor()? else {
        return Ok(false);
    };
    let before = cursor.node_before();
    let before = before.and_then(|n| n.text()?.chars().next_back());
    let close = before.and_then(closer);
    if close.is_none() || close != next_char(&cursor) {
        return Ok(false);
    }
    tr.delete(cursor.pos() - 1, cursor.pos() + 1)?;
    Ok(true)
}

fn first(state: &State, line: &Line, rules: &[Rule]) -> Result<Option<Transaction>, Error> {
    for rule in rules {
        let mut tr = state.transaction();
        if rule(&mut tr, line)? && !tr.steps().is_empty() {
            return Ok(Some(tr));
        }
    }
    Ok(None)
}

/// Is the text there code, where nothing changes by itself?
fn is_literal(pos: &ResolvedPos) -> bool {
    let near = pos.node_before().or_else(|| pos.node_after());
    pos.parent().def().code
        || near.is_some_and(|n| n.marks().iter().any(|m| m.kind() == &MarkType::Code))
}

// Brackets.

fn closer(open: char) -> Option<char> {
    match open {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    }
}

fn next_char(pos: &ResolvedPos) -> Option<char> {
    pos.node_after()?.text()?.chars().next()
}

fn bracket(
    state: &State,
    text: &str,
    from: &ResolvedPos,
    to: &ResolvedPos,
) -> Result<Option<Transaction>, Error> {
    let mut chars = text.chars();
    let (Some(typed), None) = (chars.next(), chars.next()) else {
        return Ok(None);
    };
    let mut tr = state.transaction();
    let (start, end) = (from.pos(), to.pos());
    let next = next_char(to);
    if matches!(typed, ')' | ']' | '}') && start == end && next == Some(typed) {
        tr.set_selection(Selection::cursor(end + 1))?;
        return Ok(Some(tr));
    }
    let Some(close) = closer(typed) else {
        return Ok(None);
    };
    if start != end {
        tr.insert_text_at(&close.to_string(), end, end)?;
        tr.insert_text_at(text, start, start)?;
        tr.set_selection(Selection::Text {
            anchor: start + 1,
            head: end + 1,
        })?;
        return Ok(Some(tr));
    }
    // Before a word, the bracket is for the word.
    if next.is_some_and(|c| !is_space(c) && !")]}.,;:!?".contains(c)) {
        return Ok(None);
    }
    tr.insert_text_at(&format!("{typed}{close}"), start, end)?;
    tr.set_selection(Selection::cursor(start + 1))?;
    Ok(Some(tr))
}

// Typographic signs.

/// What is typed, and what it becomes.
const SIGNS: [(&str, &str); 14] = [
    ("--", "—"),
    ("...", "…"),
    ("<-", "←"),
    ("->", "→"),
    ("(c)", "©"),
    ("(tm)", "™"),
    ("(sm)", "℠"),
    ("(r)", "®"),
    ("+/-", "±"),
    ("!=", "≠"),
    ("<<", "«"),
    (">>", "»"),
    ("^2", "²"),
    ("^3", "³"),
];

const FRACTIONS: [(&str, &str); 3] = [("1/2", "½"), ("1/4", "¼"), ("3/4", "¾")];

fn typography(tr: &mut Transaction, line: &Line) -> Done {
    let text = &line.text;
    let len = text.len();
    let mut put = |from: usize, to: usize, sign: &str| {
        tr.insert_text_at(sign, line.at(from), line.at(to))?;
        Ok(true)
    };
    if text.ends_with('"') {
        return put(len - 1, len, double_quote(line, len - 1));
    }
    if text.ends_with('\'') {
        let opens = opens_after(line.before(len - 1));
        return put(len - 1, len, if opens { "‘" } else { "’" });
    }
    if let Some((typed, sign)) = SIGNS.iter().find(|(typed, _)| text.ends_with(typed)) {
        return put(len - typed.len(), len, sign);
    }
    if let Some(rest) = text.strip_suffix(is_space) {
        let found = FRACTIONS.iter().find(|(typed, _)| {
            rest.strip_suffix(typed)
                .is_some_and(|before| line.after_space(before.len()))
        });
        if let Some((typed, sign)) = found {
            // The space stays, but it is written again with the sign.
            let sign = format!("{sign}{}", &text[rest.len()..]);
            return put(rest.len() - typed.len(), len, &sign);
        }
    }
    if let Some(by) = multiplication(text) {
        let rest = format!("×{}", &text[by + 1..]);
        return put(by, len, &rest);
    }
    Ok(false)
}

/// After these a quote always opens.
fn opens_after(before: Option<char>) -> bool {
    before.is_none_or(|c| is_space(c) || "{[(<'\"‘“«".contains(c))
}

/// The double quote after an apostrophe, a dash or a sign of Markdown opens only if none is open:
/// `l'"arco"`, but `"'ciao'"`.
fn double_quote(line: &Line, byte: usize) -> &'static str {
    let before = line.before(byte);
    if opens_after(before) {
        return "“";
    }
    if !before.is_some_and(|c| "’*_~=/—–-".contains(c)) {
        return "”";
    }
    let count = |quote| line.text[..byte].matches(quote).count();
    if count('“') > count('”') {
        "”"
    } else {
        "“"
    }
}

/// Where the sign is in a multiplication at the end of the text: `3 x 4`, `3*4`.
fn multiplication(text: &str) -> Option<usize> {
    let is_digit = |c: char| c.is_ascii_digit();
    let one_space = |text: &'_ str| text.strip_suffix(is_space).map_or(text.len(), str::len);
    let left = text.trim_end_matches(is_digit);
    if left.len() == text.len() {
        return None;
    }
    let left = &left[..one_space(left)];
    let left = left.strip_suffix(['*', 'x'])?;
    left[..one_space(left)]
        .ends_with(is_digit)
        .then_some(left.len())
}

// Marks.

/// A mark written with a sign on each side, like `**bold**`.
fn signed(tr: &mut Transaction, line: &Line, sign: &str, kind: &MarkType) -> Done {
    let Some(rest) = line.text.strip_suffix(sign) else {
        return Ok(false);
    };
    let Some(c) = sign.chars().next() else {
        return Ok(false);
    };
    let Some(open) = rest.rfind(c).map(|at| at + c.len_utf8()) else {
        return Ok(false);
    };
    let inner = &rest[open..];
    let Some(before) = rest[..open].strip_suffix(sign) else {
        return Ok(false);
    };
    if inner.is_empty() || inner.chars().all(is_space) || !line.after_space(before.len()) {
        return Ok(false);
    }
    set_mark(tr, line, (before.len(), open, rest.len()), kind)
}

/// Gives a mark to the text between `start` and `end`, and deletes the signs around it, the first
/// of which is at `open`.
fn set_mark(
    tr: &mut Transaction,
    line: &Line,
    (open, start, end): (usize, usize, usize),
    kind: &MarkType,
) -> Done {
    let mut excluded = false;
    tr.doc()
        .nodes_between(line.at(start), line.cursor(), |node, _, _, _| {
            let mut others = node.marks().iter().filter(|m| m.kind() != kind);
            excluded |= others.any(|m| m.def().excludes.contains(kind));
            true
        });
    if excluded {
        return Ok(false);
    }
    let mark = Mark::new(kind, &Attrs::new())?;
    let size = line.at(end) - line.at(start);
    tr.delete(line.at(end), line.cursor())?;
    tr.delete(line.at(open), line.at(start))?;
    tr.add_mark(line.at(open), line.at(open) + size, &mark)?;
    tr.remove_stored_mark(kind)?;
    Ok(true)
}

fn highlight(tr: &mut Transaction, line: &Line) -> Done {
    signed(tr, line, "==", &MarkType::Highlight)
}

fn strike(tr: &mut Transaction, line: &Line) -> Done {
    signed(tr, line, "~~", &MarkType::Strike)
}

fn italic(tr: &mut Transaction, line: &Line) -> Done {
    Ok(signed(tr, line, "*", &MarkType::Italic)? || signed(tr, line, "_", &MarkType::Italic)?)
}

fn quote(tr: &mut Transaction, line: &Line) -> Done {
    if line.marker() != Some(">") {
        return Ok(false);
    }
    wrap(tr, line, NodeType::Blockquote, &Attrs::new(), |_| true)
}

fn bold(tr: &mut Transaction, line: &Line) -> Done {
    Ok(signed(tr, line, "**", &MarkType::Bold)? || signed(tr, line, "__", &MarkType::Bold)?)
}

fn code(tr: &mut Transaction, line: &Line) -> Done {
    let Some(rest) = line.text.strip_suffix('`') else {
        return Ok(false);
    };
    match rest.rfind('`') {
        Some(open) if open + 1 < rest.len() && line.before(open) != Some('`') => {
            set_mark(tr, line, (open, open + 1, rest.len()), &MarkType::Code)
        }
        _ => Ok(false),
    }
}

// Blocks.

/// Turns the block into another type, without the text of the shortcut.
fn set_block(tr: &mut Transaction, line: &Line, kind: NodeType, attrs: &Attrs) -> Done {
    let start = tr.doc().resolve(line.start)?;
    let Some(above) = start.depth().checked_sub(1) else {
        return Ok(false);
    };
    let (index, after) = (start.index(above), start.index_after(above));
    if !start.node(above).can_replace_with(index, after, &kind) {
        return Ok(false);
    }
    tr.delete(line.start, line.cursor())?;
    tr.set_block_type(line.start, line.start, node_def(&kind)?, Some(attrs))?;
    Ok(true)
}

fn heading(tr: &mut Transaction, line: &Line) -> Done {
    let level = match line.whole() {
        Some(text) if text.chars().all(|c| c == '#') => text.len(),
        _ => return Ok(false),
    };
    if !(1..=6).contains(&level) {
        return Ok(false);
    }
    let attrs = one("level", Value::Number(level as f64));
    set_block(tr, line, NodeType::Heading, &attrs)
}

fn code_block(tr: &mut Transaction, line: &Line) -> Done {
    let whole = line.whole().unwrap_or_default();
    let fence = whole
        .strip_prefix("```")
        .or_else(|| whole.strip_prefix("~~~"));
    let Some(language) = fence.filter(|l| l.chars().all(|c| c.is_ascii_lowercase())) else {
        return Ok(false);
    };
    let attrs = match language {
        "" => Attrs::new(),
        language => one("language", Value::String(language.to_owned())),
    };
    set_block(tr, line, NodeType::CodeBlock, &attrs)
}

fn horizontal_rule(tr: &mut Transaction, line: &Line) -> Done {
    let at_once = line.end == End::Typed && line.lead.is_none();
    let found = match line.whole() {
        Some("___" | "***") => true,
        _ => at_once && matches!(line.text.as_str(), "---" | "—-"),
    };
    if !found {
        return Ok(false);
    }
    let rule = Node::plain(
        node_def(&NodeType::HorizontalRule)?,
        crate::Fragment::empty(),
    );
    let since = tr.steps().len();
    tr.insert(line.start - 1, rule)?;
    if tr.steps().len() == since {
        return Ok(false);
    }
    let (from, to) = (
        tr.mapped(since, line.start),
        tr.mapped(since, line.cursor()),
    );
    tr.delete(from, to)?;
    Ok(true)
}

/// Puts the block inside a new one, without the text of the shortcut. If the block before is of
/// the same type and `joins` accepts it, they become one.
fn wrap(
    tr: &mut Transaction,
    line: &Line,
    kind: NodeType,
    attrs: &Attrs,
    joins: impl Fn(&Node) -> bool,
) -> Done {
    tr.delete(line.start, line.cursor())?;
    let start = tr.doc().resolve(line.start)?;
    let Some(range) = start.block_range(&start, &|_| true) else {
        return Ok(false);
    };
    let markup = Markup {
        attrs: Some(attrs.clone()),
        ..Markup::new(node_def(&kind)?)
    };
    let Some(wrappers) = find_wrapping(&range, markup, &range) else {
        return Ok(false);
    };
    tr.wrap(&range, &wrappers)?;
    let edge = line.start - 1;
    let before = tr.doc().resolve(edge)?.node_before();
    if before.is_some_and(|n| n.kind() == &kind && joins(&n)) && can_join(tr.doc(), edge)? {
        tr.join(edge, 1)?;
    }
    Ok(true)
}

fn bullet_list(tr: &mut Transaction, line: &Line) -> Done {
    match line.marker() {
        Some("-" | "+" | "*") => wrap(tr, line, NodeType::BulletList, &Attrs::new(), |_| true),
        _ => Ok(false),
    }
}

fn ordered_list(tr: &mut Transaction, line: &Line) -> Done {
    let digits = line.whole().and_then(|w| w.strip_suffix('.'));
    let digits = digits.filter(|d| d.chars().all(|c| c.is_ascii_digit()));
    let Some(number) = digits.and_then(|d| d.parse::<f64>().ok()) else {
        return Ok(false);
    };
    let attrs = one("start", Value::Number(number));
    // A list goes on if this is its next number.
    wrap(tr, line, NodeType::OrderedList, &attrs, |list| {
        let start = match list.attrs().get("start") {
            Some(Value::Number(n)) => *n,
            _ => 1.0,
        };
        let numbers = match list.attrs().get("type") {
            Some(Value::String(kind)) => kind == "1" || kind.is_empty(),
            _ => true,
        };
        numbers && start + list.child_count() as f64 == number
    })
}

fn task(tr: &mut Transaction, line: &Line) -> Done {
    let whole = line.marker().unwrap_or_default();
    let inside = whole.strip_prefix('[').and_then(|w| w.strip_suffix(']'));
    let Some(inside @ ("" | " " | "x" | "(" | "|")) = inside else {
        return Ok(false);
    };
    let attrs = one("checked", Value::Bool(inside == "x"));
    if tr.attempt(|tr| wrap(tr, line, NodeType::TaskItem, &attrs, |_| true))? {
        return Ok(true);
    }
    // `- [ ] `: the dash already made a list, and its item has to become a task. Only if it is
    // alone, because the others would too.
    let cursor = tr.doc().resolve(line.start)?;
    let item = find_ancestor(&cursor, |n| n.kind() == &NodeType::ListItem);
    let alone = item.is_some_and(|depth| {
        depth + 1 == cursor.depth()
            && cursor.index(depth) == 0
            && cursor.node(depth - 1).child_count() == 1
    });
    if !alone || matches!(inside, "(" | "|") {
        return Ok(false);
    }
    tr.delete(line.start, line.cursor())?;
    let list = Markup::new(node_def(&NodeType::TaskList)?);
    let item = node_def(&NodeType::TaskItem)?;
    Ok(toggle_list(tr, &list, item)? && (inside != "x" || update_attributes(tr, item, &attrs)?))
}

/// `![alt](address "title")`.
fn image(tr: &mut Transaction, line: &Line) -> Done {
    let Some(text) = line.text.strip_suffix(')') else {
        return Ok(false);
    };
    let starts = text.match_indices("![").map(|(at, _)| at);
    for start in starts.filter(|&at| line.after_space(at)) {
        let inside = &text[start + 2..];
        // The address starts after the last `](` that leaves a valid one.
        let ends = inside.rmatch_indices("](").map(|(at, _)| at);
        let mut found = ends.filter_map(|end| Some((&inside[..end], address(&inside[end + 2..])?)));
        let Some((alt, (src, title))) = found.next() else {
            continue;
        };
        let mut attrs = one("src", Value::String(src.to_owned()));
        attrs.insert("alt", Value::String(alt.to_owned()));
        if let Some(title) = title {
            attrs.insert("title", Value::String(title.to_owned()));
        }
        let def = node_def(&NodeType::Image)?;
        let image = Node::new(def, Some(&attrs), crate::Fragment::empty(), Vec::new());
        tr.replace_with(line.at(start), line.cursor(), image)?;
        return Ok(true);
    }
    Ok(false)
}

/// The address of an image and its title, a single word between quotes.
fn address(text: &str) -> Option<(&str, Option<&str>)> {
    let Some(end) = text.find(is_space) else {
        return (!text.is_empty()).then_some((text, None));
    };
    let (src, rest) = text.split_at(end);
    let title = rest.trim_start_matches(is_space);
    let title = title.strip_prefix(['"', '\''])?.strip_suffix(['"', '\''])?;
    let valid = !src.is_empty() && !title.is_empty() && !title.contains(is_space);
    valid.then_some((src, Some(title)))
}

fn one(name: &str, value: Value) -> Attrs {
    let mut attrs = Attrs::new();
    attrs.insert(name, value);
    attrs
}
