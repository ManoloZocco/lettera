//! The core of turndown 7.2.5 (`node_modules/turndown/lib/turndown.browser.es.js`), ported to the
//! tree of `tree.rs`: whitespace collapsing, flanking whitespace, blank blocks, escaping, joining
//! and post-processing. The rules that turn single elements are in `rules.rs`.
//!
//! The line number after each function refers to version 7.2.5 of the file above.

use crate::js;
use super::tree::{Id, Tag, Tree, NONE};

pub(super) struct Converter {
    pub(super) tree: Tree,
    /// The root turndown is working with: the `x-turndown` element at first, a table cell or the
    /// text of a footnote when a rule calls turndown again on its `innerHTML`.
    /// Its children have "the root" as parent, not the real element.
    pub(super) root: Id,
}

/// `collapseWhitespace` (turndown.browser.es.js:330-420, adapted from collapse-whitespace).
pub(super) fn collapse_whitespace(tree: &mut Tree, element: Id) {
    if tree.first_child(element) == NONE || tree.tag(element) == Some(Tag::Pre) {
        return;
    }
    let mut prev_text = NONE;
    let mut keep_leading_space = false;
    let mut prev = NONE;
    let mut node = next(tree, prev, element);
    while node != element {
        if tree.is_text(node) {
            let mut text = squeeze_ascii_spaces(tree.data(node));
            if (prev_text == NONE || tree.data(prev_text).ends_with(' '))
                && !keep_leading_space
                && text.starts_with(' ')
            {
                text.remove(0);
            }
            if text.is_empty() {
                node = remove(tree, node);
                continue;
            }
            tree.set_data(node, text);
            prev_text = node;
        } else {
            let tag = tree.tag(node);
            if tag.is_some_and(|t| t.is_block()) || tag == Some(Tag::Br) {
                if prev_text != NONE {
                    trim_one_trailing_space(tree, prev_text);
                }
                prev_text = NONE;
                keep_leading_space = false;
            } else if tag.is_some_and(|t| t.is_void()) || tag == Some(Tag::Pre) {
                prev_text = NONE;
                keep_leading_space = true;
            } else if prev_text != NONE {
                keep_leading_space = false;
            }
        }
        let following = next(tree, prev, node);
        prev = node;
        node = following;
    }
    if prev_text != NONE {
        trim_one_trailing_space(tree, prev_text);
        if tree.data(prev_text).is_empty() {
            remove(tree, prev_text);
        }
    }
}

/// `data.replace(/[ \r\n\t]+/g, ' ')`.
fn squeeze_ascii_spaces(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_space = false;
    for c in s.chars() {
        if js::is_ascii_space(c) {
            if !in_space {
                out.push(' ');
            }
            in_space = true;
        } else {
            out.push(c);
            in_space = false;
        }
    }
    out
}

/// `data.replace(/ $/, '')`.
fn trim_one_trailing_space(tree: &mut Tree, id: Id) {
    tree.update_data(id, |t| {
        if t.ends_with(' ') {
            t.pop();
        }
    });
}

/// `remove(node)` (turndown.browser.es.js:424): removes the node and returns the next one.
fn remove(tree: &mut Tree, id: Id) -> Id {
    let next_sibling = tree.next_sibling(id);
    let after = if next_sibling != NONE {
        next_sibling
    } else {
        tree.parent(id)
    };
    tree.remove(id);
    after
}

/// `next(prev, current, isPre)` (turndown.browser.es.js:441).
fn next(tree: &Tree, prev: Id, current: Id) -> Id {
    let is_pre = tree.tag(current) == Some(Tag::Pre);
    if (prev != NONE && tree.parent(prev) == current) || is_pre {
        let s = tree.next_sibling(current);
        return if s != NONE { s } else { tree.parent(current) };
    }
    let p = tree.first_child(current);
    if p != NONE {
        return p;
    }
    let s = tree.next_sibling(current);
    if s != NONE {
        return s;
    }
    tree.parent(current)
}

/// Empty texts do not exist after `innerHTML` and a new parse: turndown calls itself on the
/// `innerHTML` of a cell or a footnote, so the texts that collapsing left empty disappear.
pub(super) fn remove_empty_texts(tree: &mut Tree, root: Id) {
    let to_remove: Vec<Id> = tree
        .descendants(root)
        .into_iter()
        .filter(|&d| tree.is_text(d) && tree.data(d).is_empty())
        .collect();
    for d in to_remove {
        tree.remove(d);
    }
}

/// Whether `c`, with what comes `after` it, would be read as a tag or an entity: `/<(?=[a-zA-Z/!?])/` and
/// `/&(?=#?[a-zA-Z0-9]+;)/`.
pub(super) fn starts_html(c: char, after: &str) -> bool {
    match c {
        '<' => after.starts_with(|n: char| n.is_ascii_alphabetic() || matches!(n, '/' | '!' | '?')),
        '&' => {
            let name = after.strip_prefix('#').unwrap_or(after);
            let end = name.trim_start_matches(|n: char| n.is_ascii_alphanumeric());
            end.len() < name.len() && end.starts_with(';')
        }
        _ => false,
    }
}

/// A backslash that the text of an address needs only inside a link (`LINK_ESCAPE` of `markdown.ts`): marked takes an
/// address as it is written, and a backslash in it would end up in the link.
pub(super) const LINK_ESCAPE: char = '\u{FDD3}';
/// Where a link begins (`LINK_START`): after a `!` it would be an image.
pub(super) const LINK_START: char = '\u{FDD4}';

/// `resolveMarks`: puts what the two marks stand for, outside links.
pub(super) fn resolve_marks(markdown: String) -> String {
    if !markdown.contains([LINK_ESCAPE, LINK_START]) {
        return markdown;
    }
    markdown.replace("!\u{FDD4}", "\\!").replace([LINK_ESCAPE, LINK_START], "")
}

/// The end of the web address that starts at the beginning of `s`, if there is one.
fn web_address(s: &str) -> Option<usize> {
    ["https://", "http://", "www."]
        .iter()
        .find_map(|p| s.strip_prefix(p))
        .filter(|r| r.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-'))?;
    Some(s.find(|c| js::is_space(c) || c == '<').unwrap_or(s.len()))
}

/// The end of the mail address that starts at the beginning of `s`: `[\w.+-]+@[\w-]+(\.[\w-]+)+`.
fn mail_address(s: &str) -> Option<usize> {
    let word = |s: &str, more: &str| {
        s.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_') || more.contains(c))).unwrap_or(s.len())
    };
    let name = word(s, ".+");
    if name == 0 || !s[name..].starts_with('@') {
        return None;
    }
    let host = name + 1;
    let mut end = host + word(&s[host..], "");
    let first = end;
    if first == host {
        return None;
    }
    while s[end..].starts_with('.') {
        let label = word(&s[end + 1..], "");
        if label == 0 {
            break;
        }
        end += 1 + label;
    }
    (end > first).then_some(end)
}

/// The addresses of a text (`ADDRESS` of `markdown.ts`), as ranges of bytes.
fn addresses(text: &str) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    if !text.contains("://") && !text.contains("www.") && !text.contains('@') {
        return found;
    }
    let mail = text.contains('@');
    // The characters before this one belong to a word that is not a mail address.
    let mut tried = 0;
    let mut i = 0;
    while i < text.len() {
        let rest = &text[i..];
        let mut end = web_address(rest);
        if end.is_none() && mail && i >= tried {
            end = mail_address(rest);
            if end.is_none() {
                let word = rest.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+')));
                tried = i + word.unwrap_or(rest.len());
            }
        }
        match end {
            Some(end) => {
                found.push((i, i + end));
                i += end;
            }
            None => i += rest.chars().next().map_or(1, char::len_utf8),
        }
    }
    found
}

/// `turndown.escape` of `markdown.ts`. `escapeMarkdown` (turndown.browser.es.js:61): the twelve replacements of `markdownEscapes`,
/// one after the other. Those anchored at the start (`^`) exclude each other and do not depend
/// on the others, so they reduce to a single scan. Then the ones of the app: tags, entities, the markers of a list or
/// of a heading with nothing after them, and [`LINK_ESCAPE`] for the escapes inside an address.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut rest = text;
    let b = text.as_bytes();
    // The replacements anchored at the start of the text.
    if b.first() == Some(&b'-') {
        out.push_str("\\-");
        rest = &text[1..];
    } else if text == "+" || text.starts_with("+ ") {
        out.push_str("\\+");
        rest = &text[1..];
    } else if b.first() == Some(&b'=') {
        let n = b.iter().take_while(|&&c| c == b'=').count();
        out.push('\\');
        out.push_str(&text[..n]);
        rest = &text[n..];
    } else if b.first() == Some(&b'#') {
        let n = b.iter().take_while(|&&c| c == b'#').count();
        if (1..=6).contains(&n) && matches!(b.get(n), Some(b' ') | None) {
            out.push('\\');
            out.push_str(&text[..n]);
            rest = &text[n..];
        }
    } else if let Some(after) = text.strip_prefix("~~~") {
        out.push_str("\\~~~");
        rest = after;
    } else if b.first() == Some(&b'>') {
        out.push_str("\\>");
        rest = &text[1..];
    } else if b.first().is_some_and(u8::is_ascii_digit) {
        let n = b.iter().take_while(|c| c.is_ascii_digit()).count();
        if matches!(b.get(n), Some(b'.' | b')')) && matches!(b.get(n + 1), Some(b' ') | None) {
            out.push_str(&text[..n]);
            out.push('\\');
            rest = &text[n..];
        }
    }
    let start = text.len() - rest.len();
    let addresses = addresses(text);
    let mut next_address = addresses.iter().peekable();
    for (i, c) in rest.char_indices() {
        let at = start + i;
        while next_address.next_if(|a| a.1 <= at).is_some() {}
        let in_address = next_address.peek().is_some_and(|a| a.0 <= at);
        if matches!(c, '\\' | '*' | '`' | '[' | ']' | '_') {
            out.push(if in_address { LINK_ESCAPE } else { '\\' });
        } else if starts_html(c, &rest[i + c.len_utf8()..]) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// `trimLeadingNewlines` and `trimTrailingNewlines` (turndown.browser.es.js:12-20).
fn trim_leading_newlines(s: &str) -> &str {
    s.trim_start_matches('\n')
}
fn trim_trailing_newlines(s: &str) -> &str {
    s.trim_end_matches('\n')
}
pub(super) fn trim_newlines(s: &str) -> &str {
    trim_trailing_newlines(trim_leading_newlines(s))
}

/// `join(output, replacement)` (turndown.browser.es.js:727). The original keeps an array of
/// pieces and looks at the last one; with a single string the effect is the same, because the
/// last piece is never made only of newlines preceded by other newlines.
pub(super) fn join(output: &mut String, replacement: &str) {
    let without_tail = trim_trailing_newlines(output).len();
    let tail_newlines = output.len() - without_tail;
    let s2 = trim_leading_newlines(replacement);
    let new_newlines = replacement.len() - s2.len();
    let n = tail_newlines.max(new_newlines).min(2);
    output.truncate(without_tail);
    for _ in 0..n {
        output.push('\n');
    }
    output.push_str(s2);
}

/// `postProcess` (turndown.browser.es.js:660): removes `[\t\r\n]+` at the start and
/// `[\t\r\n\s]+` at the end.
pub(super) fn post_process(output: &str) -> String {
    let start = output.trim_start_matches(['\t', '\r', '\n']);
    start
        .trim_end_matches(|c: char| js::is_space(c) || matches!(c, '\t' | '\r' | '\n'))
        .to_owned()
}

/// The whitespace at the edges of a string: `edgeWhitespace` (turndown.browser.es.js:603).
pub(super) struct Edges<'a> {
    pub(super) leading: &'a str,
    pub(super) leading_ascii: &'a str,
    pub(super) leading_non_ascii: &'a str,
    pub(super) trailing: &'a str,
    pub(super) trailing_non_ascii: &'a str,
    pub(super) trailing_ascii: &'a str,
}

pub(super) fn edges(s: &str) -> Edges<'_> {
    let ascii_end = s
        .char_indices()
        .find(|&(_, c)| !js::is_ascii_space(c))
        .map_or(s.len(), |(i, _)| i);
    let spaces_end = s
        .char_indices()
        .find(|&(_, c)| !js::is_space(c))
        .map_or(s.len(), |(i, _)| i);
    if spaces_end == s.len() {
        // Empty or only spaces: the whole string is "leading"; the trailing part is empty.
        return Edges {
            leading: s,
            leading_ascii: &s[..ascii_end],
            leading_non_ascii: &s[ascii_end..],
            trailing: "",
            trailing_non_ascii: "",
            trailing_ascii: "",
        };
    }
    let trailing_start = s
        .char_indices()
        .rev()
        .find(|&(_, c)| !js::is_space(c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    let tail = &s[trailing_start..];
    let ascii_start = tail
        .char_indices()
        .rev()
        .find(|&(_, c)| !js::is_ascii_space(c))
        .map_or(0, |(i, c)| i + c.len_utf8());
    Edges {
        leading: &s[..spaces_end],
        leading_ascii: &s[..ascii_end],
        leading_non_ascii: &s[ascii_end..spaces_end],
        trailing: tail,
        trailing_non_ascii: &tail[..ascii_start],
        trailing_ascii: &tail[ascii_start..],
    }
}

/// True if the last character of a sibling's text is an ASCII space (`/ $/`) or the first one
/// (`/^ /`).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Side {
    Left,
    Right,
}

impl Converter {
    /// `isBlank` (turndown.browser.es.js:589).
    pub(super) fn is_blank(&self, id: Id) -> bool {
        let Some(tag) = self.tree.tag(id) else {
            return false;
        };
        if tag.is_void() || tag.is_meaningful_when_blank() {
            return false;
        }
        !self.tree.has_descendant(id, &|a, d| match a.tag(d) {
            None => a.data(d).chars().any(|c| !js::is_space(c)),
            Some(t) => t.is_void() || t.is_meaningful_when_blank(),
        })
    }

    /// `isFlankedByWhitespace` (turndown.browser.es.js:633).
    fn is_flanked_by_whitespace(&self, side: Side, id: Id) -> bool {
        let sibling = if side == Side::Left {
            self.tree.prev_sibling(id)
        } else {
            self.tree.next_sibling(id)
        };
        if sibling == NONE {
            return false;
        }
        let check = |t: &str| {
            if side == Side::Left {
                t.ends_with(' ')
            } else {
                t.starts_with(' ')
            }
        };
        if self.tree.is_text(sibling) {
            check(self.tree.data(sibling))
        } else if self.tree.tag(sibling).is_some_and(|t| !t.is_block()) {
            check(&self.tree.text_content(sibling))
        } else {
            false
        }
    }

    /// `flankingWhitespace` (turndown.browser.es.js:597): the spaces that stay outside the
    /// delimiter of an inline element.
    pub(super) fn flanking_whitespace(&self, id: Id) -> (String, String) {
        if self.tree.tag(id).is_some_and(|t| t.is_block()) {
            return (String::new(), String::new());
        }
        let text = self.tree.text_content(id);
        let b = edges(&text);
        let mut leading = b.leading;
        let mut trailing = b.trailing;
        if !b.leading_ascii.is_empty() && self.is_flanked_by_whitespace(Side::Left, id) {
            leading = b.leading_non_ascii;
        }
        if !b.trailing_ascii.is_empty() && self.is_flanked_by_whitespace(Side::Right, id) {
            trailing = b.trailing_non_ascii;
        }
        (leading.to_owned(), trailing.to_owned())
    }

    /// `node.isCode`: inside a `<code>`, up to the root.
    fn is_inside_code(&self, id: Id) -> bool {
        let mut g = self.tree.parent(id);
        while g != NONE && g != self.root {
            if self.tree.tag(g) == Some(Tag::Code) {
                return true;
            }
            g = self.tree.parent(g);
        }
        false
    }

    /// `process` (turndown.browser.es.js:595-620): converts the children of a node.
    pub(super) fn process(&mut self, parent: Id) -> String {
        let mut output = String::new();
        let mut child = self.tree.first_child(parent);
        while child != NONE {
            let replacement = if self.tree.is_text(child) {
                let value = self.tree.data(child);
                if self.is_inside_code(child) || self.tree.tag(parent) == Some(Tag::Code) {
                    value.to_owned()
                } else {
                    escape(value)
                }
            } else {
                self.replacement_for_node(child)
            };
            join(&mut output, &replacement);
            child = self.tree.next_sibling(child);
        }
        output
    }

    /// Calls turndown again on the `innerHTML` of an element (the table and footnote rules do:
    /// `turndown.turndown(cell.innerHTML)`): a conversion with a new root.
    pub(super) fn convert_children(&mut self, element: Id) -> String {
        remove_empty_texts(&mut self.tree, element);
        if self.tree.first_child(element) == NONE {
            return String::new();
        }
        let saved = self.root;
        self.root = element;
        let output = self.process(element);
        self.root = saved;
        post_process(&output)
    }
}

/// `TurndownService.turndown` on an already built tree: whitespace collapsing, conversion of the
/// root's children and post-processing.
pub(super) fn convert(tree: Tree, root: Id) -> String {
    let mut tree = tree;
    collapse_whitespace(&mut tree, root);
    let mut converter = Converter { tree, root };
    let output = converter.process(root);
    post_process(&output)
}
