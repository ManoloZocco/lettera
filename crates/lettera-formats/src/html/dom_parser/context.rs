//! `NodeContext` and `ParseContext` of `prosemirror-model/src/from_dom.ts`, with the same names.
//!
//! What the editor never uses is left out: parsing a slice (`isOpen`, `parseSlice`), the options
//! `topNode`, `topMatch`, `context`, `findPositions`, `from`, `to`, `ruleFromNode` and `topOpen`,
//! and the rule fields `ignore`, `skip`, `closeParent`, `namespace` and `context`. The editor calls
//! `parse(element)` with no options on the root, and no rule has those fields (a test of the rules
//! table checks it). Without a slice, the context at the bottom always has a type, so the parts of
//! ProseMirror that handle a missing type (`needsBlock`, `textblockFromContext`, `markMayApply`)
//! cannot run and are left out.

use lettera_model::{Attrs, Mark, MarkType, Node, NodeType, Value};

use super::content::{add_to_set, append, from_array, types, State, Types};
use super::rules::{parser, Matcher, Parser, Target, Whitespace};
use super::tiptap::{self, Outcome};
use crate::html::css::Style;
use crate::html::dom::{Data, Dom, Id};
use crate::html::error::Error;
use crate::js::{is_space, normalize_newlines};

const OPT_PRESERVE_WS: u8 = 1;
const OPT_PRESERVE_WS_FULL: u8 = 2;

const BLOCK_TAGS: &[&str] = &[
    "address", "article", "aside", "blockquote", "body", "canvas", "dd", "div", "dl", "fieldset", "figcaption", "figure",
    "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "hr", "li", "noscript", "ol", "output", "p",
    "pre", "section", "table", "tfoot", "ul",
];

const IGNORE_TAGS: &[&str] = &["head", "noscript", "object", "script", "style", "title"];

fn is_list_tag(name: &str) -> bool {
    name == "ol" || name == "ul"
}

/// `[ \t\r\n\u000c]`.
fn is_ws(c: char) -> bool {
    c.is_ascii_whitespace()
}

/// `/\S/`: a character that is not white space in JavaScript's sense.
fn has_non_space(s: &str) -> bool {
    s.chars().any(|c| !is_space(c))
}

/// How whitespace is handled in a node: `wsOptionsFor`.
fn ws_options_for(types: &Types, ty: Option<usize>, preserve: Option<Whitespace>, base: u8) -> u8 {
    match preserve {
        Some(Whitespace::Preserve) => OPT_PRESERVE_WS,
        Some(Whitespace::Full) => OPT_PRESERVE_WS | OPT_PRESERVE_WS_FULL,
        None => match ty {
            Some(t) if types.nodes[t].whitespace_pre => OPT_PRESERVE_WS | OPT_PRESERVE_WS_FULL,
            _ => base,
        },
    }
}

struct NodeContext {
    /// ProseMirror compares these objects by identity; this number does the same.
    uid: u64,
    ty: usize,
    attrs: Option<Attrs>,
    /// Marks of the node itself.
    marks: Vec<Mark>,
    solid: bool,
    match_: Option<State>,
    options: u8,
    content: Vec<Node>,
}

impl NodeContext {
    /// `new NodeContext(type, attrs, marks, solid, null, options)`, with the identity and the types.
    fn new(types: &Types, uid: u64, ty: usize, attrs: Option<Attrs>, marks: Vec<Mark>, solid: bool, options: u8) -> Self {
        let match_ = Some(types.nodes[ty].content_match);
        NodeContext { uid, ty, attrs, marks, solid, match_, options, content: Vec::new() }
    }

    /// `NodeContext.findWrapping`.
    fn find_wrapping(&mut self, types: &Types, ty: usize) -> Option<Vec<usize>> {
        let state = match self.match_ {
            Some(state) => state,
            None => {
                let start = types.nodes[self.ty].content_match;
                let state = match types.fill_before(start, &[ty], false) {
                    Some(fill) => types.match_fragment(start, &fill)?,
                    None => {
                        types.find_wrapping(start, ty)?;
                        start
                    }
                };
                self.match_ = Some(state);
                state
            }
        };
        types.find_wrapping(state, ty).map(<[usize]>::to_vec)
    }

    /// `NodeContext.finish`.
    fn finish(mut self, types: &Types) -> Node {
        if self.options & OPT_PRESERVE_WS == 0 {
            // Strip trailing whitespace.
            if let Some(last) = self.content.last_mut() {
                if last.kind == NodeType::Text {
                    if let Some(text) = last.text.as_mut() {
                        let kept = text.trim_end_matches(is_ws).len();
                        if kept == 0 {
                            self.content.pop();
                        } else {
                            text.truncate(kept);
                        }
                    }
                }
            }
        }
        let mut content = from_array(self.content);
        if let Some(state) = self.match_ {
            // The original asserts that there is a way to the end of the content: ProseMirror
            // refuses a schema where there is none.
            let fill = types.fill_before(state, &[], true).unwrap_or_default();
            let nodes = fill.iter().filter_map(|&t| types.create_and_fill(t)).collect();
            content = append(content, nodes);
        }
        types.create(self.ty, self.attrs.as_ref(), content, &self.marks)
    }

    /// `NodeContext.inlineContext`.
    fn inline_context(&self, types: &Types) -> bool {
        types.nodes[self.ty].inline_content
    }
}

pub(super) struct ParseContext<'a> {
    dom: &'a mut Dom,
    parser: &'static Parser,
    types: &'static Types,
    open: usize,
    nodes: Vec<NodeContext>,
    local_preserve_ws: bool,
    next_uid: u64,
    cache: tiptap::Cache,
}

/// A rule that matched an element: its index in the table and the attributes it computed.
struct Matched {
    rule: usize,
    attrs: Attrs,
}

impl<'a> ParseContext<'a> {
    pub(super) fn new(dom: &'a mut Dom) -> Result<Self, Error> {
        let types = types();
        let parser = parser().map_err(Error::Parse)?;
        let top_options = ws_options_for(types, None, None, 0);
        let doc = types.index_of(&NodeType::Doc).ok_or_else(|| Error::Parse("the schema has no doc".to_owned()))?;
        let top = NodeContext::new(types, 0, doc, None, Vec::new(), true, top_options);
        let cache = tiptap::Cache::default();
        Ok(ParseContext { dom, parser, types, open: 0, nodes: vec![top], local_preserve_ws: false, next_uid: 1, cache })
    }

    fn top(&self) -> &NodeContext {
        &self.nodes[self.open]
    }

    fn new_context(&mut self, ty: usize, attrs: Option<Attrs>, marks: Vec<Mark>, solid: bool, options: u8) -> NodeContext {
        let uid = self.next_uid;
        self.next_uid += 1;
        NodeContext::new(self.types, uid, ty, attrs, marks, solid, options)
    }

    /// `addDOM`.
    fn add_dom(&mut self, id: Id, marks: &[Mark]) -> Result<(), Error> {
        match self.dom.data(id) {
            Data::Text(value) => {
                let value = value.clone();
                let before_is_br = self.dom.prev(id).is_some_and(|p| self.dom.is_html(p, "br"));
                self.add_text_node(value, before_is_br, marks);
                Ok(())
            }
            Data::Element(_) => self.add_element(id, marks, None),
            _ => Ok(()),
        }
    }

    /// `addTextNode`. `value` is the text; `previous_is_br` stands for
    /// `dom.previousSibling.nodeName == "BR"`.
    fn add_text_node(&mut self, mut value: String, previous_is_br: bool, marks: &[Mark]) {
        let types = self.types;
        let top = self.top();
        let full = top.options & OPT_PRESERVE_WS_FULL != 0;
        let preserve = !full && (self.local_preserve_ws || top.options & OPT_PRESERVE_WS != 0);
        if full || top.inline_context(types) || value.chars().any(|c| !is_ws(c)) {
            if !full && !preserve {
                value = collapse_whitespace(&value);
                // If this starts with whitespace, and there is no node before it, or a hard break, or
                // a text node that ends with whitespace, strip the leading space.
                if value.starts_with(is_ws) && self.open == self.nodes.len() - 1 {
                    let node_before = self.top().content.last();
                    let strip = match node_before {
                        None => true,
                        Some(n) => previous_is_br || (n.kind == NodeType::Text && n.text.as_deref().is_some_and(|t| t.ends_with(is_ws))),
                    };
                    if strip {
                        value.remove(0);
                    }
                }
            } else if full {
                value = normalize_newlines(&value);
            } else if let Some(hard_break) = self.break_replacement_for(&value) {
                for (i, line) in normalize_newlines(&value).split('\n').enumerate() {
                    if i > 0 {
                        self.insert_node(self.types.create(hard_break, None, Vec::new(), &[]), marks, true);
                    }
                    if !line.is_empty() {
                        self.insert_node(Node::text(line), marks, !has_non_space(line));
                    }
                }
                value.clear();
            } else {
                value = normalize_newlines(&value).replace('\n', " ");
            }
            if !value.is_empty() {
                let cautious = !has_non_space(&value);
                self.insert_node(Node::text(value), marks, cautious);
            }
        }
    }

    /// `schema.linebreakReplacement && /[\r\n]/.test(value) && this.top.findWrapping(...)`: the type
    /// to put between lines of preserved text, if there is one.
    fn break_replacement_for(&mut self, value: &str) -> Option<usize> {
        let hard_break = self.types.linebreak_replacement?;
        if !value.contains(['\r', '\n']) {
            return None;
        }
        let types = self.types;
        self.nodes[self.open].find_wrapping(types, hard_break).map(|_| hard_break)
    }

    /// `addElement`.
    fn add_element(&mut self, id: Id, marks: &[Mark], match_after: Option<usize>) -> Result<(), Error> {
        let outer_ws = self.local_preserve_ws;
        let mut top_uid = self.top().uid;
        let name = node_name_lower(self.dom, id);
        let style = self.cache.style(self.dom, id);
        if self.dom.is_html(id, "pre") || style.get("white-space").contains("pre") {
            self.local_preserve_ws = true;
        }
        if is_list_tag(&name) {
            normalize_list(self.dom, id);
        }
        match self.match_tag(id, match_after) {
            None if IGNORE_TAGS.contains(&name.as_str()) => self.ignore_fallback(id, marks),
            None => {
                let mut sync = false;
                if BLOCK_TAGS.contains(&name.as_str()) {
                    let top = self.top();
                    if top.content.first().is_some_and(|n| self.node_is_inline(n)) && self.open > 0 {
                        self.open -= 1;
                        top_uid = self.top().uid;
                    }
                    sync = true;
                } else if self.dom.first_child(id).is_none() {
                    self.leaf_fallback(id, marks);
                    self.local_preserve_ws = outer_ws;
                    return Ok(());
                }
                let inner = self.read_styles(&style, marks);
                self.add_all(id, &inner)?;
                if sync {
                    self.sync(top_uid);
                }
            }
            Some(matched) => {
                let inner = self.read_styles(&style, marks);
                let consuming = self.parser.rules[matched.rule].rule.consuming;
                let continue_after = if consuming { None } else { Some(matched.rule) };
                self.add_element_by_rule(id, &matched, inner, continue_after)?;
            }
        }
        self.local_preserve_ws = outer_ws;
        Ok(())
    }

    fn node_is_inline(&self, node: &Node) -> bool {
        self.types.index_of(&node.kind).is_some_and(|t| self.types.nodes[t].is_inline)
    }

    /// `leafFallback`: called for leaf DOM nodes that would otherwise be ignored.
    fn leaf_fallback(&mut self, id: Id, marks: &[Mark]) {
        if self.dom.is_html(id, "br") && self.top().inline_context(self.types) {
            self.add_text_node("\n".to_owned(), false, marks);
        }
    }

    /// `ignoreFallback`: called for ignored nodes.
    fn ignore_fallback(&mut self, id: Id, marks: &[Mark]) {
        // Ignored BR nodes should at least create an inline context.
        if self.dom.is_html(id, "br") && !self.top().inline_context(self.types) {
            if let Some(text) = self.types.index_of(&NodeType::Text) {
                self.find_place(text, marks, true);
            }
        }
    }

    /// `readStyles`: the marks, updated by the rules for the node's styles.
    fn read_styles(&self, style: &Style, marks: &[Mark]) -> Vec<Mark> {
        let mut marks = marks.to_vec();
        for &name in &self.parser.matched_styles {
            let value = style.get(name);
            if value.is_empty() {
                continue;
            }
            let mut after: Option<usize> = None;
            while let Some(rule_index) = self.match_style(name, &value, after) {
                let rule = self.parser.rules[rule_index].rule;
                match rule.target {
                    Target::Clears(mark_name) => marks.retain(|m| m.kind.name() != mark_name),
                    Target::Mark(mark_name) => marks.push(create_mark(mark_name, None)),
                    Target::Node(_) => {}
                }
                if rule.consuming {
                    break;
                }
                after = Some(rule_index);
            }
        }
        marks
    }

    /// `DOMParser.matchTag`.
    fn match_tag(&mut self, id: Id, after: Option<usize>) -> Option<Matched> {
        let parser = self.parser;
        let start = after.and_then(|a| parser.tags.iter().position(|&t| t == a)).map_or(0, |p| p + 1);
        for &index in &parser.tags[start..] {
            let prepared = &parser.rules[index];
            let Some(selector) = &prepared.selector else { continue };
            if !selector_matches(self.dom, id, selector) {
                continue;
            }
            let mut attrs = Attrs::new();
            if let Some((name, value)) = prepared.rule.attrs {
                attrs.insert(name, Value::Number(value as f64));
            }
            if let Some(f) = prepared.rule.get_attrs {
                match f.run(self.dom, id, &mut self.cache) {
                    Outcome::No => continue,
                    Outcome::Attrs(a) => attrs = a,
                }
            }
            // `injectExtensionAttributesToParseRule`
            let type_name = match prepared.rule.target {
                Target::Node(n) | Target::Mark(n) | Target::Clears(n) => n,
            };
            for &name in &prepared.attr_names {
                if let Some(value) = tiptap::parse_html(self.dom, id, type_name, name, &mut self.cache) {
                    attrs.insert(name, value);
                }
            }
            return Some(Matched { rule: index, attrs });
        }
        None
    }

    /// `DOMParser.matchStyle`.
    fn match_style(&self, prop: &str, value: &str, after: Option<usize>) -> Option<usize> {
        let parser = self.parser;
        let start = after.and_then(|a| parser.styles.iter().position(|&s| s == a)).map_or(0, |p| p + 1);
        for &index in &parser.styles[start..] {
            let rule = &parser.rules[index].rule;
            let Matcher::Style(style) = rule.matcher else { continue };
            if !style.starts_with(prop) {
                continue;
            }
            // The style string either precisely matches the prop, or has an '=' sign after the
            // prop, followed by the given value.
            if style.len() > prop.len() && (style.as_bytes()[prop.len()] != b'=' || &style[prop.len() + 1..] != value) {
                continue;
            }
            if rule.style_get_attrs.map_or(true, |f| f.accepts(value)) {
                return Some(index);
            }
        }
        None
    }

    /// `addElementByRule`.
    fn add_element_by_rule(&mut self, id: Id, matched: &Matched, marks: Vec<Mark>, continue_after: Option<usize>) -> Result<(), Error> {
        let rule = self.parser.rules[matched.rule].rule;
        let mut marks = marks;
        let mut sync = false;
        let mut node_is_leaf = false;
        match rule.target {
            Target::Node(name) => {
                let ty = self.types.index_of_name(name).ok_or_else(|| Error::Parse(format!("no node type {name}")))?;
                if !self.types.nodes[ty].is_leaf {
                    if let Some(inner) = self.enter(ty, Some(matched.attrs.clone()), &marks, rule.preserve_whitespace) {
                        sync = true;
                        marks = inner;
                    }
                } else {
                    node_is_leaf = true;
                    let node = self.types.create(ty, Some(&matched.attrs), Vec::new(), &[]);
                    if !self.insert_node(node, &marks, self.dom.is_html(id, "br")) {
                        self.leaf_fallback(id, &marks);
                    }
                }
            }
            Target::Mark(name) => {
                marks.push(create_mark(name, Some(&matched.attrs)));
            }
            Target::Clears(_) => {}
        }
        let start_in = self.top().uid;
        if node_is_leaf {
            // `findInside`: only for finding positions.
        } else if let Some(after) = continue_after {
            self.add_element(id, &marks, Some(after))?;
        } else if let Some(get_content) = rule.get_content {
            for node in get_content.run(self.dom, id)? {
                self.insert_node(node, &marks, false);
            }
        } else {
            let content_dom = match rule.content_element {
                Some(super::rules::ContentElement::Selector(sel)) => tiptap::query_selector(self.dom, id, sel),
                Some(super::rules::ContentElement::DivOrSelf) => Some(tiptap::query_selector(self.dom, id, "div").unwrap_or(id)),
                None => Some(id),
            };
            let Some(content_dom) = content_dom else {
                return Err(Error::Parse("Cannot read properties of null (reading 'firstChild')".to_owned()));
            };
            self.add_all(content_dom, &marks)?;
        }
        if sync && self.sync(start_in) {
            self.open -= 1;
        }
        Ok(())
    }

    /// `addAll`: add all child nodes of `parent`, in order.
    pub(super) fn add_all(&mut self, parent: Id, marks: &[Mark]) -> Result<(), Error> {
        let mut dom = self.dom.first_child(parent);
        while let Some(node) = dom {
            self.add_dom(node, marks)?;
            dom = self.dom.next(node);
        }
        Ok(())
    }

    /// `findPlace`: try to find a way to fit the given node type into the current context. May add
    /// intermediate wrappers and/or leave non-solid nodes that we're in.
    fn find_place(&mut self, ty: usize, marks: &[Mark], cautious: bool) -> Option<Vec<Mark>> {
        let types = self.types;
        let mut route: Option<Vec<usize>> = None;
        let mut sync: Option<u64> = None;
        let mut penalty = 0;
        for depth in (0..=self.open).rev() {
            let cx = &mut self.nodes[depth];
            let found = cx.find_wrapping(types, ty);
            if let Some(found) = found {
                if route.as_ref().map_or(true, |r| r.len() > found.len() + penalty) {
                    let empty = found.is_empty();
                    route = Some(found);
                    sync = Some(cx.uid);
                    if empty {
                        break;
                    }
                }
            }
            if cx.solid {
                if cautious {
                    break;
                }
                penalty += 2;
            }
        }
        let route = route?;
        if let Some(uid) = sync {
            self.sync(uid);
        }
        let mut marks = marks.to_vec();
        for t in route {
            marks = self.enter_inner(t, None, marks, false, None);
        }
        Some(marks)
    }

    /// `insertNode`: try to insert the given node, adjusting the context when needed.
    fn insert_node(&mut self, node: Node, marks: &[Mark], cautious: bool) -> bool {
        let Some(ty) = self.types.index_of(&node.kind) else { return false };
        let Some(inner_marks) = self.find_place(ty, marks, cautious) else { return false };
        self.close_extra();
        let types = self.types;
        let top = &mut self.nodes[self.open];
        if let Some(m) = top.match_ {
            top.match_ = types.match_type(m, ty);
        }
        let mut node_marks: Vec<Mark> = Vec::new();
        for m in inner_marks.iter().chain(node.marks.iter()) {
            if types.allows_mark_type(top.ty, &m.kind) {
                node_marks = add_to_set(m, &node_marks);
            }
        }
        let mut node = node;
        node.marks = node_marks;
        top.content.push(node);
        true
    }

    /// `enter`: try to start a node of the given type, adjusting the context when necessary.
    fn enter(&mut self, ty: usize, attrs: Option<Attrs>, marks: &[Mark], preserve_ws: Option<Whitespace>) -> Option<Vec<Mark>> {
        self.find_place(ty, marks, false)?;
        Some(self.enter_inner(ty, attrs, marks.to_vec(), true, preserve_ws))
    }

    /// `enterInner`: open a node of the given type.
    fn enter_inner(&mut self, ty: usize, attrs: Option<Attrs>, marks: Vec<Mark>, solid: bool, preserve_ws: Option<Whitespace>) -> Vec<Mark> {
        self.close_extra();
        let types = self.types;
        let top_options;
        let top_type;
        {
            let top = &mut self.nodes[self.open];
            top.match_ = top.match_.and_then(|m| types.match_type(m, ty));
            top_options = top.options;
            top_type = top.ty;
        }
        let options = ws_options_for(types, Some(ty), preserve_ws, top_options);
        let mut apply_marks: Vec<Mark> = Vec::new();
        let mut rest = Vec::new();
        for m in marks {
            if types.allows_mark_type(top_type, &m.kind) {
                apply_marks = add_to_set(&m, &apply_marks);
            } else {
                rest.push(m);
            }
        }
        let context = self.new_context(ty, attrs, apply_marks, solid, options);
        self.nodes.push(context);
        self.open += 1;
        rest
    }

    /// `closeExtra`: make sure all nodes above `open` are finished and added to their parents.
    fn close_extra(&mut self) {
        while self.nodes.len() - 1 > self.open {
            if let Some(last) = self.nodes.pop() {
                let node = last.finish(self.types);
                if let Some(parent) = self.nodes.last_mut() {
                    parent.content.push(node);
                }
            }
        }
    }

    /// `finish`.
    pub(super) fn finish(mut self) -> Node {
        self.open = 0;
        self.close_extra();
        let types = self.types;
        match self.nodes.into_iter().next() {
            Some(top) => top.finish(types),
            None => Node::text(String::new()),
        }
    }

    /// `sync`: make the context that has this identity the current one, if it is open.
    fn sync(&mut self, to: u64) -> bool {
        for i in (0..=self.open).rev() {
            if self.nodes[i].uid == to {
                self.open = i;
                return true;
            } else if self.local_preserve_ws {
                self.nodes[i].options |= OPT_PRESERVE_WS;
            }
        }
        false
    }
}

/// `value.replace(/[ \t\r\n\u000c]+/g, " ")`.
fn collapse_whitespace(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut in_run = false;
    for c in value.chars() {
        if is_ws(c) {
            if !in_run {
                out.push(' ');
                in_run = true;
            }
        } else {
            out.push(c);
            in_run = false;
        }
    }
    out
}

/// `dom.nodeName.toLowerCase()`.
fn node_name_lower(dom: &Dom, id: Id) -> String {
    dom.element_name(id).map(str::to_lowercase).unwrap_or_default()
}

/// `matches(dom, rule.tag)`.
fn selector_matches(dom: &Dom, id: Id, selector: &super::rules::Selector) -> bool {
    use super::rules::AttrOp;
    if dom.element_name(id) != Some(selector.name.as_str()) {
        return false;
    }
    match &selector.attr {
        None => true,
        Some(test) => match (dom.attr(id, &test.name), &test.test) {
            (None, _) => false,
            (Some(_), AttrOp::Exists) => true,
            (Some(v), AttrOp::Equals(want)) => v == want,
            (Some(v), AttrOp::Contains(want)) => !want.is_empty() && v.contains(want.as_str()),
        },
    }
}

/// `normalizeList`: a kludge to work around directly nested list nodes produced by some tools and
/// allowed by browsers to mean that the nested list is actually part of the list item above it.
fn normalize_list(dom: &mut Dom, list: Id) {
    let mut child = dom.first_child(list);
    let mut prev_item: Option<Id> = None;
    while let Some(c) = child {
        let name = dom.is_element(c).then(|| node_name_lower(dom, c));
        let mut current = c;
        match name.as_deref() {
            Some(n) if is_list_tag(n) && prev_item.is_some() => {
                if let Some(item) = prev_item {
                    dom.append(item, c);
                    current = item;
                }
            }
            Some("li") => prev_item = Some(c),
            Some(_) => prev_item = None,
            None => {}
        }
        child = dom.next(current);
    }
}

/// `MarkType.create(attrs)`.
fn create_mark(name: &str, given: Option<&Attrs>) -> Mark {
    let kind = MarkType::from_name(name);
    let mut attrs = Attrs::new();
    if let Some(def) = lettera_model::schema().mark(&kind) {
        for attr in def.attrs {
            let value = given.and_then(|g| g.get(attr.name)).cloned().unwrap_or_else(|| attr.default.to_value());
            attrs.insert(attr.name, value);
        }
    }
    Mark { kind, attrs }
}
