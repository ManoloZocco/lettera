//! `mergeImageMetadataComments` of the app (`src/lib/markdown.ts`): the comment
//! `<!-- img:{...} -->` that the editor writes after an image becomes `data-*` attributes of the
//! `<img>` before it. It runs on the raw HTML of marked, before the sanitizer removes comments.
//!
//! The regular expression of the original is `/(<img\s[^>]*>)\s*<!--\s*img:(.*?)-->/g`; this is
//! the same search by hand, in time linear in the length of the text.

use lettera_model::Value;

use super::json;
use crate::js::{is_line_terminator, is_space, is_truthy, to_js_string, trim};

/// The first position at or after `from` where `find` finds something, remembering the last
/// answer: the questions come with growing `from`, so one answer serves many of them.
struct Next<F: Fn(&str, usize) -> Option<usize>> {
    find: F,
    from: usize,
    found: Option<usize>,
    asked: bool,
}

impl<F: Fn(&str, usize) -> Option<usize>> Next<F> {
    fn new(find: F) -> Self {
        Next { find, from: 0, found: None, asked: false }
    }

    fn at(&mut self, text: &str, from: usize) -> Option<usize> {
        let reusable = self.asked && from >= self.from && self.found.map_or(true, |p| p >= from);
        if !reusable {
            self.found = (self.find)(text, from);
            self.from = from;
            self.asked = true;
        }
        self.found
    }
}

/// Merges the image comments into the `<img>` tags.
pub(crate) fn merge_image_metadata_comments(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut copied = 0; // `html[..copied]` is already in `out`
    let mut at = 0;
    let mut gt = Next::new(|t: &str, from| t[from..].find('>').map(|p| p + from));
    let mut close = Next::new(|t: &str, from| t[from..].find("-->").map(|p| p + from));
    let mut line_end = Next::new(|t: &str, from| t[from..].find(is_line_terminator).map(|p| p + from));
    while let Some(found) = html[at..].find("<img") {
        let start = at + found;
        at = start + 1;
        let after_name = start + 4;
        if !html[after_name..].chars().next().is_some_and(is_space) {
            continue;
        }
        // `[^>]*>`: up to the first `>`; with none, no later start can match either.
        let Some(end_tag) = gt.at(html, after_name) else { break };
        let tag_end = end_tag + 1;
        let mut k = tag_end;
        k += html[k..].len() - html[k..].trim_start_matches(is_space).len();
        if !html[k..].starts_with("<!--") {
            continue;
        }
        k += 4;
        k += html[k..].len() - html[k..].trim_start_matches(is_space).len();
        if !html[k..].starts_with("img:") {
            continue;
        }
        let json_start = k + 4;
        let Some(close_at) = close.at(html, json_start) else { continue };
        if line_end.at(html, json_start).is_some_and(|l| l < close_at) {
            continue;
        }
        let tag = &html[start..tag_end];
        let json = &html[json_start..close_at];
        out.push_str(&html[copied..start]);
        out.push_str(&merged(tag, json));
        copied = close_at + 3;
        at = copied;
    }
    out.push_str(&html[copied..]);
    out
}

/// The callback of the replacement: the `<img>` tag with the attributes, or alone if something
/// throws.
fn merged(tag: &str, json: &str) -> String {
    attributes(json).map_or_else(
        || tag.to_owned(),
        |attrs| {
            // `tag.replace(/>$/, `${attrs}>`)`: the replacement string has `$` patterns.
            let before = &tag[..tag.len() - 1];
            format!("{before}{}", replacement_patterns(&format!("{attrs}>"), ">", before))
        },
    )
}

/// The attributes the metadata give; `None` if the original code throws (`JSON.parse` fails, the
/// value is `null`, or the caption is not a string).
fn attributes(json: &str) -> Option<String> {
    let meta = json::parse(trim(json))?;
    if meta == Value::Null {
        return None;
    }
    let mut attrs = String::new();
    let get = |name: &str| match &meta {
        Value::Object(members) => members.get(name),
        _ => None,
    };
    let present = |name: &str| get(name).filter(|v| **v != Value::Null);
    let truthy = |name: &str| get(name).filter(|v| is_truthy(v));
    if let Some(w) = present("width") {
        attrs.push_str(&format!(" data-width=\"{}\"", to_js_string(w)));
    }
    if let Some(p) = truthy("widthPreset") {
        attrs.push_str(&format!(" data-width-preset=\"{}\"", to_js_string(p)));
    }
    if let Some(c) = truthy("caption") {
        let Value::String(text) = c else { return None };
        attrs.push_str(&format!(" data-caption=\"{}\"", text.replace('"', "&quot;")));
    }
    if truthy("placeholder").is_some() {
        attrs.push_str(" data-placeholder=\"true\"");
        if let Some(w) = present("phWidth") {
            attrs.push_str(&format!(" data-ph-width=\"{}\"", to_js_string(w)));
        }
        if let Some(h) = present("phHeight") {
            attrs.push_str(&format!(" data-ph-height=\"{}\"", to_js_string(h)));
        }
    }
    Some(attrs)
}

/// The special patterns of the replacement string of `String.prototype.replace` for a match with no
/// groups: `$$`, `$&`, `` $` `` and `$'`; the others stay as they are.
fn replacement_patterns(replacement: &str, matched: &str, before: &str) -> String {
    let mut out = String::with_capacity(replacement.len());
    let mut chars = replacement.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        match chars.peek() {
            Some('$') => {
                chars.next();
                out.push('$');
            }
            Some('&') => {
                chars.next();
                out.push_str(matched);
            }
            Some('`') => {
                chars.next();
                out.push_str(before);
            }
            Some('\'') => {
                chars.next();
            }
            _ => out.push('$'),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_the_metadata_into_the_image() {
        assert_eq!(
            merge_image_metadata_comments("<p><img src=\"a.png\"> <!-- img:{\"width\":50,\"caption\":\"a \\\"b\\\"\"} --></p>"),
            "<p><img src=\"a.png\" data-width=\"50\" data-caption=\"a &quot;b&quot;\"></p>"
        );
        assert_eq!(merge_image_metadata_comments("<img src=x><!--img:nope-->y"), "<img src=x>y");
        assert_eq!(merge_image_metadata_comments("<img src=x><!--img:{}\n-->y"), "<img src=x><!--img:{}\n-->y");
        assert_eq!(merge_image_metadata_comments("<img src=x><!--img:null-->"), "<img src=x>");
        assert_eq!(
            merge_image_metadata_comments("<img src=x><!--img:{\"caption\":\"a$&b\"}-->"),
            "<img src=x data-caption=\"a>b\">"
        );
    }
}
