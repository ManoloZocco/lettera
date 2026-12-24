//! The `innerHTML` serialization. No recursion, so a very deep tree does not use up the stack.

use super::dom::{Data, Dom, Id, Ns};

/// Elements with no content and no end tag.
pub(super) const VOID: &[&str] = &[
    "area", "base", "basefont", "bgsound", "br", "col", "embed", "frame", "hr", "img", "input", "keygen", "link",
    "meta", "param", "source", "track", "wbr",
];

/// Elements whose text is not protected with entities.
const RAW_TEXT: &[&str] = &["style", "script", "xmp", "iframe", "noembed", "noframes", "plaintext"];

fn is_void(dom: &Dom, id: Id) -> bool {
    dom.element(id).is_some_and(|e| e.ns == Ns::Html && VOID.contains(&e.name.as_str()))
}

pub(super) fn escape_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
}

pub(super) fn escape_attribute(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
}

/// `element.innerHTML`: the children of `id` (for a `<template>`, those of its content).
pub(crate) fn inner_html(dom: &Dom, id: Id) -> String {
    if is_void(dom, id) {
        return String::new();
    }
    let container = match dom.element(id) {
        Some(e) if e.ns == Ns::Html && e.name == "template" => e.content.unwrap_or(id),
        _ => id,
    };
    let mut html = String::new();
    // Stack of (next child to visit, element to close).
    let mut stack: Vec<(Option<Id>, Id)> = Vec::new();
    let mut current = dom.first_child(container);
    loop {
        match current {
            Some(node) => {
                current = dom.next(node);
                match dom.data(node) {
                    Data::Element(e) => {
                        html.push('<');
                        html.push_str(&e.name);
                        for a in &e.attrs {
                            html.push(' ');
                            html.push_str(&a.qualified());
                            html.push_str("=\"");
                            escape_attribute(&a.value, &mut html);
                            html.push('"');
                        }
                        html.push('>');
                        if !(e.ns == Ns::Html && VOID.contains(&e.name.as_str())) {
                            let kids = if e.ns == Ns::Html && e.name == "template" {
                                e.content.and_then(|c| dom.first_child(c))
                            } else {
                                dom.first_child(node)
                            };
                            stack.push((current, node));
                            current = kids;
                        }
                    }
                    Data::Text(t) => {
                        let raw = dom.parent(node).and_then(|p| dom.element(p)).is_some_and(|p| {
                            p.ns == Ns::Html && RAW_TEXT.contains(&p.name.as_str())
                        });
                        if raw {
                            html.push_str(t);
                        } else {
                            escape_text(t, &mut html);
                        }
                    }
                    Data::Comment(c) => {
                        html.push_str("<!--");
                        html.push_str(c);
                        html.push_str("-->");
                    }
                    Data::Document | Data::Fragment => {}
                }
            }
            None => match stack.pop() {
                Some((after, element)) => {
                    html.push_str("</");
                    html.push_str(dom.element_name(element).unwrap_or_default());
                    html.push('>');
                    current = after;
                }
                None => return html,
            },
        }
    }
}
