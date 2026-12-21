//! DOMPurify 3.5.0 with the configuration of the app (`src/lib/sanitize.ts`), ported from the
//! sources (`src/purify.ts`, `src/regexp.ts`, `src/tags.ts`) with the same names, for the one way
//! the app calls it: `DOMPurify.sanitize(html, config)` on a string, returning a string.
//!
//! What the configuration fixes (everything else is DOMPurify's default): `ALLOWED_TAGS` and
//! `ALLOWED_ATTR` are the lists below, plus `#text` (because `KEEP_CONTENT`) and `tbody` (because
//! `table` is allowed); `KEEP_CONTENT`, `SAFE_FOR_XML`, `SANITIZE_DOM`, `ALLOW_DATA_ATTR`,
//! `ALLOW_ARIA_ATTR` and `ALLOW_SELF_CLOSE_IN_ATTR` are on; there are no hooks and no custom
//! elements, `WHOLE_DOCUMENT`, `RETURN_DOM`, `IN_PLACE`, `SAFE_FOR_TEMPLATES` and
//! `SANITIZE_NAMED_PROPS` are off. So the code of the branches that those options switch on is not
//! ported.
//!
//! Foreign (`svg`, `math`) elements are not entered: their roots are never allowed, so the whole
//! subtree goes away.

use super::dom::{Data, Dom, Id, Ns};
use super::generated::{DOCUMENT_PROPERTIES, FORM_PROPERTIES};
use super::parser;
use super::purify_tags::{MATHML_TAGS, SVG_TAGS};
use super::serialize::{inner_html, VOID};
use crate::js;
use crate::link::is_ignored_space;

const ALLOWED_TAGS: &[&str] = &[
    "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "p", "a", "ul", "ol", "nl", "li", "b", "i", "strong", "em",
    "strike", "code", "hr", "br", "div", "pre", "span", "mark", "sup", "sub", "u", "s", "del", "input", "label",
    "table", "thead", "caption", "tbody", "tr", "th", "td", "colgroup", "col", "img", "figure", "figcaption",
];

const ALLOWED_ATTR: &[&str] = &[
    "href", "name", "target", "src", "alt", "title", "class", "style", "data-type", "data-key", "data-callout-type",
    "data-footnote-ref", "data-footnote-id", "data-footnote-content", "data-width", "data-width-preset", "data-caption",
    "data-relative-src", "data-placeholder", "data-ph-width", "data-ph-height", "start", "type", "checked",
    "data-checked", "colspan", "rowspan", "colwidth", "data-border-style", "data-text-align", "data-color",
    "data-language",
];

/// `DEFAULT_FORBID_CONTENTS`: the tags whose content goes away with them (`KEEP_CONTENT`).
const FORBID_CONTENTS: &[&str] = &[
    "annotation-xml", "audio", "colgroup", "desc", "foreignobject", "head", "iframe", "math", "mi", "mn", "mo", "ms",
    "mtext", "noembed", "noframes", "noscript", "plaintext", "script", "selectedcontent", "style", "svg", "template",
    "thead", "title", "video", "xmp",
];

/// `DEFAULT_URI_SAFE_ATTRIBUTES`.
const URI_SAFE_ATTRIBUTES: &[&str] = &[
    "alt", "class", "for", "id", "label", "name", "pattern", "placeholder", "role", "summary", "title", "value", "style",
    "xmlns",
];

/// `DEFAULT_DATA_URI_TAGS`.
const DATA_URI_TAGS: &[&str] = &["audio", "video", "img", "source", "image", "track"];

/// `COMMON_SVG_AND_HTML_ELEMENTS`.
const COMMON_SVG_AND_HTML_ELEMENTS: &[&str] = &["title", "style", "font", "a", "script"];

/// `DEFAULT_MATHML_TEXT_INTEGRATION_POINTS`.
const MATHML_TEXT_INTEGRATION_POINTS: &[&str] = &["mi", "mo", "mn", "ms", "mtext"];

/// `DEFAULT_HTML_INTEGRATION_POINTS`.
const HTML_INTEGRATION_POINTS: &[&str] = &["annotation-xml"];

const LITERAL_TEXT_ELEMENTS: &[&str] = &["style", "script", "xmp", "iframe", "noembed", "noframes", "plaintext", "noscript"];
const ESCAPABLE_TEXT_ELEMENTS: &[&str] = &["textarea", "title"];

fn contains(list: &[&str], name: &str) -> bool {
    list.contains(&name)
}

/// `ELEMENT_MARKUP_PROBE`: `/<[/\w!]/`.
fn element_markup_probe(s: &str) -> bool {
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        if c == '<' {
            if let Some(&n) = it.peek() {
                if n == '/' || n == '!' || js::is_word_char(n) {
                    return true;
                }
            }
        }
    }
    false
}

/// `ATTR_VALUE_BREAKOUT`: `/((--!?|])>)|<\/(style|script|title|xmp|textarea|noscript|iframe|noembed|noframes)/i`.
fn attr_value_breakout(s: &str) -> bool {
    if s.contains("-->") || s.contains("--!>") || s.contains("]>") {
        return true;
    }
    const NAMES: &[&str] = &["style", "script", "title", "xmp", "textarea", "noscript", "iframe", "noembed", "noframes"];
    let lower = s.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find("</") {
        let rest = &lower[from + i + 2..];
        if NAMES.iter().any(|n| rest.starts_with(n)) {
            return true;
        }
        from += i + 2;
    }
    false
}

/// `IS_ALLOWED_URI`:
/// `/^(?:(?:(?:f|ht)tps?|mailto|tel|callto|sms|cid|xmpp|matrix):|[^a-z]|[a-z+.\-]+(?:[^a-z+.\-:]|$))/i`.
/// The `i` flag folds only ASCII letters here (a non-ASCII letter never matches `[a-z]`).
fn is_allowed_uri(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    for scheme in ["ftp:", "ftps:", "http:", "https:", "mailto:", "tel:", "callto:", "sms:", "cid:", "xmpp:", "matrix:"] {
        if lower.starts_with(scheme) {
            return true;
        }
    }
    let mut chars = lower.chars();
    let Some(first) = chars.next() else { return false };
    if !first.is_ascii_lowercase() {
        return true;
    }
    // A run of [a-z+.-] (greedy), then anything that is not [a-z+.\-:], or the end. Backtracking
    // cannot help: a shorter run is followed by a character of the class.
    let is_run = |c: char| c.is_ascii_lowercase() || c == '+' || c == '.' || c == '-';
    for c in chars {
        if is_run(c) {
            continue;
        }
        return c != ':';
    }
    true
}

/// `DATA_ATTR`: `/^data-[\-\w.\u00B7-\uFFFF]+$/`.
fn is_data_attr(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("data-") else { return false };
    !rest.is_empty() && rest.chars().all(|c| c == '-' || c == '.' || js::is_word_char(c) || c >= '\u{b7}')
}

/// `ARIA_ATTR`: `/^aria-[\-\w]+$/`.
fn is_aria_attr(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("aria-") else { return false };
    !rest.is_empty() && rest.chars().all(|c| c == '-' || js::is_word_char(c))
}

/// `_isUnsafeAttributeValue`.
fn is_unsafe_attribute_value(name: &str, value: &str) -> bool {
    attr_value_breakout(value) || (name.to_lowercase() == "attributename" && value.contains("href"))
}

/// `_isPatchLinkageAttribute`.
fn is_patch_linkage_attribute(lc_name: &str, lc_tag: &str) -> bool {
    lc_name == "patchsrc" || (lc_name == "for" && lc_tag != "label" && lc_tag != "output")
}

/// `_isValidAttribute`.
fn is_valid_attribute(lc_tag: &str, lc_name: &str, value: &str) -> bool {
    if is_patch_linkage_attribute(lc_name, lc_tag) {
        return false;
    }
    if (lc_name == "id" || lc_name == "name")
        && (DOCUMENT_PROPERTIES.binary_search(&value).is_ok() || FORM_PROPERTIES.binary_search(&value).is_ok())
    {
        return false;
    }
    let name_is_permitted = contains(ALLOWED_ATTR, lc_name);
    if is_data_attr(lc_name) || is_aria_attr(lc_name) {
        return true;
    }
    if !name_is_permitted {
        return false;
    }
    if contains(URI_SAFE_ATTRIBUTES, lc_name) {
        return true;
    }
    // `ATTR_WHITESPACE`
    let compact: String = value.chars().filter(|&c| !is_ignored_space(c)).collect();
    if is_allowed_uri(&compact) {
        return true;
    }
    if (lc_name == "src" || lc_name == "xlink:href" || lc_name == "href")
        && lc_tag != "script"
        && value.starts_with("data:")
        && contains(DATA_URI_TAGS, lc_tag)
    {
        return true;
    }
    value.is_empty()
}

/// The element's name as DOMPurify reads it: `transformCaseFunc(element.nodeName)`.
fn node_name(dom: &Dom, id: Id) -> String {
    dom.element(id).map(|e| e.name.to_lowercase()).unwrap_or_default()
}

fn namespace_of(dom: &Dom, id: Id) -> Option<Ns> {
    dom.element(id).map(|e| e.ns)
}

/// `_checkSvgNamespace`.
fn check_svg_namespace(tag: &str, parent_ns: Ns, parent_tag: &str) -> bool {
    match parent_ns {
        Ns::Html => tag == "svg",
        Ns::MathMl => tag == "svg" && (parent_tag == "annotation-xml" || contains(MATHML_TEXT_INTEGRATION_POINTS, parent_tag)),
        Ns::Svg => SVG_TAGS.binary_search(&tag).is_ok(),
    }
}

/// `_checkMathMlNamespace`.
fn check_mathml_namespace(tag: &str, parent_ns: Ns, parent_tag: &str) -> bool {
    match parent_ns {
        Ns::Html => tag == "math",
        Ns::Svg => tag == "math" && contains(HTML_INTEGRATION_POINTS, parent_tag),
        Ns::MathMl => MATHML_TAGS.binary_search(&tag).is_ok(),
    }
}

/// `_checkHtmlNamespace`.
fn check_html_namespace(tag: &str, parent_ns: Ns, parent_tag: &str) -> bool {
    if parent_ns == Ns::Svg && !contains(HTML_INTEGRATION_POINTS, parent_tag) {
        return false;
    }
    if parent_ns == Ns::MathMl && !contains(MATHML_TEXT_INTEGRATION_POINTS, parent_tag) {
        return false;
    }
    MATHML_TAGS.binary_search(&tag).is_err()
        && (contains(COMMON_SVG_AND_HTML_ELEMENTS, tag) || SVG_TAGS.binary_search(&tag).is_err())
}

/// `_checkValidNamespace`.
fn check_valid_namespace(dom: &Dom, id: Id, tag: &str) -> bool {
    let Some(ns) = namespace_of(dom, id) else { return false };
    // Without an element parent the parent is taken as an HTML `template`.
    let (parent_ns, parent_tag) = match dom.parent_element(id) {
        Some(p) => (namespace_of(dom, p).unwrap_or(Ns::Html), node_name(dom, p)),
        None => (Ns::Html, "template".to_owned()),
    };
    match ns {
        Ns::Svg => check_svg_namespace(tag, parent_ns, &parent_tag),
        Ns::MathMl => check_mathml_namespace(tag, parent_ns, &parent_tag),
        Ns::Html => check_html_namespace(tag, parent_ns, &parent_tag),
    }
}

/// `_isClobbered`: a `form` with a field (or an image) named as one of the DOM properties that
/// DOMPurify needs, which then gives that field. A field counts for the form around it; one that
/// belongs to a form by its `form` attribute, or because of misplaced tags, does not.
fn is_clobbered(dom: &Dom, id: Id) -> bool {
    const NEEDED: &[&str] = &[
        "nodeName", "textContent", "removeChild", "attributes", "removeAttribute", "removeAttributeNode",
        "getAttributeNode", "setAttribute", "namespaceURI", "insertBefore", "hasChildNodes", "nodeType", "childNodes",
    ];
    const FIELDS: &[&str] = &["button", "fieldset", "img", "input", "object", "output", "select", "textarea"];
    if !dom.is_html(id, "form") {
        return false;
    }
    dom.descendants(id).any(|node| {
        let named = ["id", "name"].iter().any(|a| dom.attr(node, a).is_some_and(|v| NEEDED.contains(&v)));
        let image_button = || dom.attr(node, "type").is_some_and(|t| t.eq_ignore_ascii_case("image"));
        named && FIELDS.iter().any(|f| dom.is_html(node, f)) && !(dom.is_html(node, "input") && image_button())
    })
}

/// `_isMalformedElement`.
fn is_malformed_element(dom: &Dom, id: Id, tag: &str) -> bool {
    let is_void = contains(VOID, tag);
    let literal = contains(LITERAL_TEXT_ELEMENTS, tag);
    if !is_void && !literal && !contains(ESCAPABLE_TEXT_ELEMENTS, tag) {
        return false;
    }
    if namespace_of(dom, id) != Some(Ns::Html) {
        return false;
    }
    if is_void {
        return dom.has_children(id);
    }
    if dom.first_element_child(id).is_some() {
        return true;
    }
    literal && element_markup_probe(&dom.text_content(id))
}

/// `_isUnsafeNode`, for an element (comments are removed anyway, further down).
fn is_unsafe_node(dom: &Dom, id: Id, tag: &str) -> bool {
    if dom.has_children(id) && dom.first_element_child(id).is_none() {
        let text = dom.text_content(id);
        if element_markup_probe(&text) && element_markup_probe(&inner_html(dom, id)) {
            return true;
        }
    }
    is_malformed_element(dom, id, tag)
}

/// What happened to a node: still in place, or removed and the iterator goes on from `next`.
enum Outcome {
    Kept,
    Removed(Option<Id>),
}

/// `_sanitizeDisallowedNode` followed by `_forceRemove`: the children move up in the place of the
/// node (unless the tag forbids its content), then the node goes. Returns where the iterator goes
/// on: the first node after the place of the removed one.
fn remove_node(dom: &mut Dom, id: Id, tag: &str, root: Id, keep_content: bool) -> Option<Id> {
    let parent = dom.parent(id);
    let mut next = dom.next(id);
    if keep_content && !contains(FORBID_CONTENTS, tag) {
        if let Some(p) = parent {
            let kids = dom.children(id);
            let after = dom.next(id);
            for &k in &kids {
                dom.insert_before(p, k, after);
            }
            if let Some(&first) = kids.first() {
                next = Some(first);
            }
        }
    }
    dom.detach(id);
    match next {
        Some(n) => Some(n),
        None => parent.and_then(|p| dom.following_skip_children(p, root)),
    }
}

/// The `Name` production of XML, which `setAttribute` checks.
fn is_xml_name(name: &str) -> bool {
    fn start(c: char) -> bool {
        matches!(c, ':' | 'A'..='Z' | '_' | 'a'..='z'
            | '\u{c0}'..='\u{d6}' | '\u{d8}'..='\u{f6}' | '\u{f8}'..='\u{2ff}' | '\u{370}'..='\u{37d}'
            | '\u{37f}'..='\u{1fff}' | '\u{200c}'..='\u{200d}' | '\u{2070}'..='\u{218f}' | '\u{2c00}'..='\u{2fef}'
            | '\u{3001}'..='\u{d7ff}' | '\u{f900}'..='\u{fdcf}' | '\u{fdf0}'..='\u{fffd}' | '\u{10000}'..='\u{effff}')
    }
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if start(c) => {}
        _ => return false,
    }
    chars.all(|c| start(c) || matches!(c, '-' | '.' | '0'..='9' | '\u{b7}' | '\u{300}'..='\u{36f}' | '\u{203f}'..='\u{2040}'))
}

/// `_sanitizeAttributes`, for an element that stays.
fn sanitize_attributes(dom: &mut Dom, id: Id, lc_tag: &str) {
    let Some(count) = dom.element(id).map(|e| e.attrs.len()) else { return };
    let mut l = count;
    let mut is_attribute_dropped = false;
    while l > 0 {
        l -= 1;
        let Some(attr) = dom.element(id).and_then(|e| e.attrs.get(l)).cloned() else { continue };
        let name = attr.qualified();
        let lc_name = name.to_lowercase();
        let init_value = attr.value.clone();
        let value = if name == "value" { init_value.clone() } else { js::trim(&init_value).to_owned() };
        let remove = is_unsafe_attribute_value(&name, &value) || !is_valid_attribute(lc_tag, &lc_name, &value);
        if remove {
            if let Some(e) = dom.element_mut(id) {
                e.attrs.remove(l);
            }
            if name == "is" {
                is_attribute_dropped = true;
            }
            continue;
        }
        if value != init_value {
            // `setAttribute` throws when the name is not a valid XML name: the attribute goes.
            if is_xml_name(&name) {
                if let Some(a) = dom.element_mut(id).and_then(|e| e.attrs.get_mut(l)) {
                    a.value = value;
                }
            } else if let Some(e) = dom.element_mut(id) {
                e.attrs.remove(l);
            }
        }
    }
    if is_attribute_dropped {
        // `_removeAttribute`: an `is` attribute that is dropped comes back empty.
        dom.set_attr(id, "is", "");
    }
}

/// `_sanitizeElements` and `_sanitizeAttributes` for one node of the walk.
fn sanitize_node(dom: &mut Dom, id: Id, root: Id) -> Outcome {
    match dom.data(id) {
        Data::Text(_) => return Outcome::Kept,
        Data::Comment(_) => return Outcome::Removed(remove_node(dom, id, "#comment", root, true)),
        Data::Element(_) => {}
        _ => return Outcome::Kept,
    }
    let tag = node_name(dom, id);
    if is_clobbered(dom, id) || is_unsafe_node(dom, id, &tag) {
        return Outcome::Removed(remove_node(dom, id, &tag, root, false));
    }
    if !contains(ALLOWED_TAGS, &tag) {
        return Outcome::Removed(remove_node(dom, id, &tag, root, true));
    }
    if !check_valid_namespace(dom, id, &tag) {
        return Outcome::Removed(remove_node(dom, id, &tag, root, false));
    }
    sanitize_attributes(dom, id, &tag);
    Outcome::Kept
}

/// `DOMPurify.sanitize(html, config)`.
pub(crate) fn sanitize(html: &str) -> String {
    // With no markup the text comes back as it is, entities and all.
    if !html.contains('<') {
        return html.to_owned();
    }
    let (mut dom, doc) = parser::document(html);
    // `_initDocument`: the leading whitespace that the parser drops is put back.
    let leading: String = html.chars().take_while(|c| matches!(c, '\r' | '\n' | '\t' | ' ')).collect();
    let holder = dom.body(doc).or_else(|| dom.first_element_child(doc));
    if let (Some(h), false) = (holder, leading.is_empty()) {
        let text = dom.create_text(leading);
        let first = dom.first_child(h);
        dom.insert_before(h, text, first);
    }
    // `getElementsByTagName('body')[0]`: with a `frameset` there is none, and the result is empty.
    let Some(body) = dom.first_by_name(doc, "body") else { return String::new() };
    // The first node of the iterator is the root itself. It is not allowed, so DOMPurify removes
    // it (after copying its children somewhere nobody looks); the walk goes on inside it.
    let mut current = dom.first_child(body);
    while let Some(node) = current {
        current = match sanitize_node(&mut dom, node, body) {
            Outcome::Kept => dom.following(node, body),
            Outcome::Removed(next) => next,
        };
    }
    inner_html(&dom, body)
}
