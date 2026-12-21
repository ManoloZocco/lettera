//! `keepTabsInHtml` of the app (`src/lib/tab-characters.ts`): a paragraph or heading of the loaded
//! HTML that holds a tab is marked `white-space: pre-wrap`, so that the editor keeps the tab, and
//! its line breaks become spaces.

use std::collections::HashSet;

use super::css::with_pre_wrap;
use super::dom::{Data, Dom, Id, Ns};
use super::parser;
use super::serialize;
use crate::js::normalize_newlines;

/// `/\t|&#0*9;|&#x0*9;|&Tab;/i`: the HTML may hold a tab, written or as a character reference.
fn may_hold_tab(html: &str) -> bool {
    if html.contains('\t') {
        return true;
    }
    let bytes = html.as_bytes();
    let lower = |i: usize| bytes.get(i).map(u8::to_ascii_lowercase);
    for (i, _) in html.match_indices('&') {
        if lower(i + 1) == Some(b'#') {
            let mut j = i + 2;
            if lower(j) == Some(b'x') {
                j += 1;
            }
            while lower(j) == Some(b'0') {
                j += 1;
            }
            if lower(j) == Some(b'9') && lower(j + 1) == Some(b';') {
                return true;
            }
        } else if bytes.len() >= i + 5 && bytes[i + 1..i + 5].eq_ignore_ascii_case(b"tab;") {
            return true;
        }
    }
    false
}

fn html_name(dom: &Dom, id: Id) -> Option<&str> {
    dom.element(id).filter(|e| e.ns == Ns::Html).map(|e| e.name.as_str())
}

fn is_marked_block(dom: &Dom, id: Id) -> bool {
    matches!(html_name(dom, id), Some("p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"))
}

fn is_block_element(dom: &Dom, id: Id) -> bool {
    matches!(
        html_name(dom, id),
        Some(
            "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "li" | "td" | "th" | "div" | "blockquote" | "dd"
                | "dt" | "figcaption" | "ul" | "ol" | "table" | "thead" | "tbody" | "tr" | "pre" | "hr"
                | "figure" | "img" | "section"
        )
    )
}

/// `isBlock`: no node at all counts as a block (the edge of the parent).
fn is_block(dom: &Dom, node: Option<Id>) -> bool {
    node.map_or(true, |id| dom.is_element(id) && is_block_element(dom, id))
}

/// `element.matches('li[data-type="taskItem"]')`.
fn is_task_item(dom: &Dom, id: Id) -> bool {
    dom.element(id).is_some_and(|e| e.name == "li") && dom.attr(id, "data-type") == Some("taskItem")
}

/// An element that may hold its text without a paragraph.
fn wraps_bare_text(dom: &Dom, id: Id) -> bool {
    matches!(html_name(dom, id), Some("li" | "td" | "th"))
        || (html_name(dom, id) == Some("div") && dom.parent_element(id).is_some_and(|p| is_task_item(dom, p)))
}

/// `node.parentElement?.closest("pre") != null`.
fn inside_pre(dom: &Dom, node: Id) -> bool {
    dom.parent_element(node).is_some_and(|e| dom.closest(e, "pre").is_some())
}

/// The text nodes under `root`, in document order.
fn text_nodes(dom: &Dom, root: Id) -> Vec<Id> {
    dom.descendants(root).filter(|&id| dom.is_text(id)).collect()
}

/// Moves the run of inline nodes around `child` into a new paragraph.
fn wrap_in_paragraph(dom: &mut Dom, child: Id) -> Id {
    let mut first = child;
    while let Some(p) = dom.prev(first) {
        if is_block(dom, Some(p)) {
            break;
        }
        first = p;
    }
    let mut last = child;
    while let Some(n) = dom.next(last) {
        if is_block(dom, Some(n)) {
            break;
        }
        last = n;
    }
    let paragraph = dom.create_element(Ns::Html, "p", Vec::new());
    let parent = dom.parent(first);
    if let Some(parent) = parent {
        dom.insert_before(parent, paragraph, Some(first));
    }
    let mut node = Some(first);
    while let Some(n) = node {
        let next = dom.next(n);
        dom.append(paragraph, n);
        node = if n == last { None } else { next };
    }
    paragraph
}

/// The paragraph or heading to mark for a text node with a tab, if there is one.
fn block_to_mark(dom: &mut Dom, text: Id) -> Option<Id> {
    let mut child = text;
    let mut element = dom.parent_element(text);
    while let Some(e) = element {
        if is_marked_block(dom, e) {
            return Some(e);
        }
        if wraps_bare_text(dom, e) {
            return Some(wrap_in_paragraph(dom, child));
        }
        if is_block_element(dom, e) {
            return None;
        }
        child = e;
        element = dom.parent_element(e);
    }
    None
}

/// Marks every block of loaded HTML that holds a tab, so the editor keeps it.
pub(crate) fn keep_tabs_in_html(html: &str) -> String {
    if !may_hold_tab(html) {
        return html.to_owned();
    }
    let (mut dom, content) = parser::fragment(html, "template");
    let mut blocks: Vec<Id> = Vec::new();
    let mut seen: HashSet<Id> = HashSet::new();
    for text in text_nodes(&dom, content) {
        if !dom.text(text).is_some_and(|t| t.contains('\t')) || inside_pre(&dom, text) {
            continue;
        }
        if let Some(block) = block_to_mark(&mut dom, text) {
            if seen.insert(block) {
                blocks.push(block);
            }
        }
    }
    if blocks.is_empty() {
        return html.to_owned();
    }
    for block in blocks {
        let style = with_pre_wrap(dom.attr(block, "style").unwrap_or(""));
        dom.set_attr(block, "style", &style);
        for text in text_nodes(&dom, block) {
            let Some(data) = dom.text(text).map(str::to_owned) else { continue };
            if !data.contains(['\r', '\n']) || inside_pre(&dom, text) {
                continue;
            }
            let mut value: &str = &data;
            if is_block(&dom, dom.prev(text)) {
                // `/^(?:\r?\n|\r)+/`
                value = value.trim_start_matches(['\r', '\n']);
            }
            if is_block(&dom, dom.next(text)) {
                // `/(?:\r?\n|\r)+$/`
                value = value.trim_end_matches(['\r', '\n']);
            }
            let value = normalize_newlines(value).replace('\n', " ");
            if value.is_empty() {
                dom.detach(text);
            } else if let Data::Text(t) = dom.data_mut(text) {
                *t = value;
            }
        }
    }
    serialize::inner_html(&dom, content)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paragraph_with_a_tab_is_marked() {
        assert_eq!(keep_tabs_in_html("<p>a\tb\nc</p><p>d</p>"), "<p style=\"white-space: pre-wrap;\">a\tb c</p><p>d</p>");
        assert_eq!(keep_tabs_in_html("<p>a</p>"), "<p>a</p>");
        assert_eq!(keep_tabs_in_html("<pre>a\tb</pre>"), "<pre>a\tb</pre>");
        assert_eq!(keep_tabs_in_html("<ul><li>a&#9;b</li></ul>"), "<ul><li><p style=\"white-space: pre-wrap;\">a\tb</p></li></ul>");
    }

    #[test]
    fn finds_the_character_references_of_a_tab() {
        for html in ["&#9;", "&#0009;", "&#x9;", "&#X0009;", "&Tab;", "&TAB;", "\t"] {
            assert!(may_hold_tab(html), "{html}");
        }
        for html in ["&#99;", "&#x19;", "&Tabs;", "&amp;"] {
            assert!(!may_hold_tab(html), "{html}");
        }
    }
}
