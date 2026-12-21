//! The schema as the parser needs it: node types with their flags, and the content automaton of
//! each one. The automata come with the model's schema, which takes them from the editor; here are
//! the questions that `ContentMatch` of `prosemirror-model/src/content.ts` answers with them.
//!
//! Types are numbers (the index in the schema's list of nodes, which is also the order of
//! `schema.nodes` in ProseMirror) and states of the automaton are numbers too: ProseMirror compares
//! both by identity.

use std::sync::OnceLock;

use lettera_model::{schema, Attrs, Mark, MarkType, Node, NodeType};

/// A state of an automaton (`ContentMatch`): the states of all the nodes are in one list.
pub(super) type State = usize;

#[derive(Debug)]
pub(super) struct NodeInfo {
    pub(super) kind: NodeType,
    pub(super) name: &'static str,
    pub(super) is_inline: bool,
    pub(super) is_text: bool,
    pub(super) is_leaf: bool,
    pub(super) inline_content: bool,
    /// `whitespace == "pre"`.
    pub(super) whitespace_pre: bool,
    /// `markSet`: the marks allowed on the children, or `None` for all of them.
    pub(super) mark_set: Option<&'static [MarkType]>,
    pub(super) content_match: State,
}

#[derive(Debug)]
pub(super) struct MatchState {
    /// True when this state represents a valid end of the node.
    pub(super) valid_end: bool,
    /// The outgoing edges: node type and next state.
    pub(super) next: Vec<(usize, State)>,
}

#[derive(Debug)]
pub(super) struct Types {
    pub(super) nodes: Vec<NodeInfo>,
    states: Vec<MatchState>,
    /// `findWrapping` for every state and target type (ProseMirror caches it the same way, one
    /// answer per question).
    wrapping: Vec<Vec<Option<Vec<usize>>>>,
    /// `schema.linebreakReplacement`: the node that stands for a line break in text.
    pub(super) linebreak_replacement: Option<usize>,
}

/// The types of the schema, built once.
pub(super) fn types() -> &'static Types {
    static TYPES: OnceLock<Types> = OnceLock::new();
    TYPES.get_or_init(Types::build)
}

impl Types {
    fn build() -> Types {
        let defs = schema().nodes();
        let index_of = |kind: &NodeType| defs.iter().position(|d| d.kind == *kind);
        let mut types = Types {
            nodes: Vec::new(),
            states: Vec::new(),
            wrapping: Vec::new(),
            linebreak_replacement: index_of(&NodeType::HardBreak),
        };
        for def in defs {
            let start = types.states.len();
            types.nodes.push(NodeInfo {
                kind: def.kind.clone(),
                name: def.name,
                is_inline: def.inline,
                is_text: def.kind == NodeType::Text,
                is_leaf: def.content.is_empty(),
                inline_content: def.inline_content,
                whitespace_pre: def.code,
                mark_set: def.marks,
                content_match: start,
            });
            types.states.extend(def.states.iter().map(|state| MatchState {
                valid_end: state.valid_end,
                next: state.edges.iter().filter_map(|(kind, next)| Some((index_of(kind)?, start + next))).collect(),
            }));
        }
        for state in 0..types.states.len() {
            let row = (0..types.nodes.len()).map(|target| types.compute_wrapping(state, target)).collect();
            types.wrapping.push(row);
        }
        types
    }

    pub(super) fn index_of(&self, kind: &NodeType) -> Option<usize> {
        self.nodes.iter().position(|n| n.kind == *kind)
    }

    pub(super) fn index_of_name(&self, name: &str) -> Option<usize> {
        self.nodes.iter().position(|n| n.name == name)
    }

    /// `ContentMatch.matchType`.
    pub(super) fn match_type(&self, state: State, ty: usize) -> Option<State> {
        self.states[state].next.iter().find(|(t, _)| *t == ty).map(|&(_, next)| next)
    }

    /// `ContentMatch.matchFragment` for a list of types.
    pub(super) fn match_fragment(&self, state: State, types: &[usize]) -> Option<State> {
        types.iter().try_fold(state, |state, &ty| self.match_type(state, ty))
    }

    fn valid_end(&self, state: State) -> bool {
        self.states[state].valid_end
    }

    /// `ContentMatch.fillBefore(after, toEnd, startIndex = 0)`: the types of the nodes to insert
    /// (each one is then made with `create_and_fill`), or `None`.
    pub(super) fn fill_before(&self, state: State, after: &[usize], to_end: bool) -> Option<Vec<usize>> {
        let mut seen = vec![state];
        self.fill_search(state, &[], after, to_end, &mut seen)
    }

    fn fill_search(
        &self,
        state: State,
        found: &[usize],
        after: &[usize],
        to_end: bool,
        seen: &mut Vec<State>,
    ) -> Option<Vec<usize>> {
        if let Some(finished) = self.match_fragment(state, after) {
            if !to_end || self.valid_end(finished) {
                return Some(found.to_vec());
            }
        }
        for &(ty, next) in &self.states[state].next {
            // `type.isText || type.hasRequiredAttrs()`: no attribute of the schema lacks a default.
            if !self.nodes[ty].is_text && !seen.contains(&next) {
                seen.push(next);
                let mut with = found.to_vec();
                with.push(ty);
                if let Some(result) = self.fill_search(next, &with, after, to_end, seen) {
                    return Some(result);
                }
            }
        }
        None
    }

    /// `ContentMatch.findWrapping`.
    pub(super) fn find_wrapping(&self, state: State, target: usize) -> Option<&[usize]> {
        self.wrapping[state][target].as_deref()
    }

    fn compute_wrapping(&self, state: State, target: usize) -> Option<Vec<usize>> {
        struct Active {
            state: State,
            ty: Option<usize>,
            via: Option<usize>,
        }
        let mut seen = vec![false; self.nodes.len()];
        let mut active = vec![Active { state, ty: None, via: None }];
        let mut head = 0;
        while head < active.len() {
            let (current_state, current_type) = (active[head].state, active[head].ty);
            if self.match_type(current_state, target).is_some() {
                let mut result = Vec::new();
                let mut at = Some(head);
                while let Some(i) = at {
                    if let Some(t) = active[i].ty {
                        result.push(t);
                    }
                    at = active[i].via;
                }
                result.reverse();
                return Some(result);
            }
            for &(ty, next) in &self.states[current_state].next {
                if !self.nodes[ty].is_leaf && !seen[ty] && (current_type.is_none() || self.valid_end(next)) {
                    active.push(Active { state: self.nodes[ty].content_match, ty: Some(ty), via: Some(head) });
                    seen[ty] = true;
                }
            }
            head += 1;
        }
        None
    }

    /// `NodeType.computeAttrs`: the attributes the type declares, in its order, with the given
    /// value or the default.
    pub(super) fn compute_node_attrs(&self, ty: usize, given: Option<&Attrs>) -> Attrs {
        let mut attrs = Attrs::new();
        let Some(def) = schema().node(&self.nodes[ty].kind) else { return attrs };
        for attr in def.attrs {
            let value = given.and_then(|g| g.get(attr.name)).cloned().unwrap_or_else(|| attr.default.to_value());
            attrs.insert(attr.name, value);
        }
        attrs
    }

    /// `NodeType.create(attrs, content, marks)`.
    pub(super) fn create(&self, ty: usize, attrs: Option<&Attrs>, content: Vec<Node>, marks: &[Mark]) -> Node {
        Node {
            kind: self.nodes[ty].kind.clone(),
            attrs: self.compute_node_attrs(ty, attrs),
            content: from_array(content),
            marks: set_from(marks),
            text: None,
        }
    }

    /// `NodeType.createAndFill()` with no attributes, content or marks.
    pub(super) fn create_and_fill(&self, ty: usize) -> Option<Node> {
        let start = self.nodes[ty].content_match;
        let after = self.fill_before(start, &[], true)?;
        let content = after.iter().map(|&t| self.create_and_fill(t)).collect::<Option<Vec<_>>>()?;
        Some(self.create(ty, None, content, &[]))
    }

    /// `NodeType.allowsMarkType`.
    pub(super) fn allows_mark_type(&self, ty: usize, mark: &MarkType) -> bool {
        self.nodes[ty].mark_set.map_or(true, |allowed| allowed.contains(mark))
    }
}

/// `Fragment.fromArray`: adjacent text nodes with the same marks are joined.
pub(super) fn from_array(nodes: Vec<Node>) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::with_capacity(nodes.len());
    for node in nodes {
        match out.last_mut() {
            Some(last) if node.kind == NodeType::Text && same_markup(last, &node) => {
                if let (Some(a), Some(b)) = (last.text.as_mut(), node.text.as_deref()) {
                    a.push_str(b);
                }
            }
            _ => out.push(node),
        }
    }
    out
}

/// `Fragment.append`.
pub(super) fn append(mut first: Vec<Node>, second: Vec<Node>) -> Vec<Node> {
    if second.is_empty() {
        return first;
    }
    if first.is_empty() {
        return second;
    }
    let mut rest = second.into_iter();
    if let (Some(last), Some(head)) = (first.last_mut(), rest.next()) {
        if last.kind == NodeType::Text && same_markup(last, &head) {
            if let (Some(a), Some(b)) = (last.text.as_mut(), head.text.as_deref()) {
                a.push_str(b);
            }
        } else {
            first.push(head);
        }
    }
    first.extend(rest);
    first
}

/// `Node.sameMarkup`.
fn same_markup(a: &Node, b: &Node) -> bool {
    a.kind == b.kind && a.attrs == b.attrs && a.marks == b.marks
}

/// The rank of a mark type: its position in the schema.
fn rank(kind: &MarkType) -> usize {
    schema().marks().iter().position(|d| d.kind == *kind).unwrap_or(usize::MAX)
}

/// `Mark.setFrom` for an array: the marks sorted by rank.
fn set_from(marks: &[Mark]) -> Vec<Mark> {
    let mut copy = marks.to_vec();
    if copy.len() > 1 {
        copy.sort_by_key(|m| rank(&m.kind));
    }
    copy
}

/// `MarkType.excludes`.
fn excludes(mark: &MarkType, other: &MarkType) -> bool {
    schema().mark(mark).is_some_and(|d| d.excludes.contains(other))
}

/// `Mark.addToSet`.
pub(super) fn add_to_set(mark: &Mark, set: &[Mark]) -> Vec<Mark> {
    let mut copy: Option<Vec<Mark>> = None;
    let mut placed = false;
    for (i, other) in set.iter().enumerate() {
        if mark == other {
            return set.to_vec();
        }
        if excludes(&mark.kind, &other.kind) {
            if copy.is_none() {
                copy = Some(set[..i].to_vec());
            }
        } else if excludes(&other.kind, &mark.kind) {
            return set.to_vec();
        } else {
            if !placed && rank(&other.kind) > rank(&mark.kind) {
                let c = copy.get_or_insert_with(|| set[..i].to_vec());
                c.push(mark.clone());
                placed = true;
            }
            if let Some(c) = copy.as_mut() {
                c.push(other.clone());
            }
        }
    }
    let mut copy = copy.unwrap_or_else(|| set.to_vec());
    if !placed {
        copy.push(mark.clone());
    }
    copy
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_automata_of_the_schema_are_joined() {
        let types = types();
        let doc = types.index_of_name("doc").expect("doc");
        let paragraph = types.index_of_name("paragraph").expect("paragraph");
        let text = types.index_of_name("text").expect("text");
        assert!(types.match_type(types.nodes[doc].content_match, paragraph).is_some());
        assert!(types.nodes[paragraph].inline_content);
        assert!(types.match_type(types.nodes[paragraph].content_match, text).is_some());
        assert!(types.nodes[types.index_of_name("hardBreak").expect("hardBreak")].is_leaf);
        let joined: usize = types.states.iter().map(|s| s.next.len()).sum();
        let in_schema: usize = schema().nodes().iter().flat_map(|def| def.states).map(|s| s.edges.len()).sum();
        assert_eq!(joined, in_schema);
        // A table row is wrapped around a cell, a table around a row.
        let cell = types.index_of_name("tableCell").expect("tableCell");
        let wrapping = types.find_wrapping(types.nodes[doc].content_match, cell);
        let names: Vec<_> = wrapping.unwrap_or_default().iter().map(|&t| types.nodes[t].name).collect();
        assert_eq!(names, ["table", "tableRow"]);
    }

    #[test]
    fn nodes_are_made_and_filled() {
        let types = types();
        let cell = types.index_of_name("tableCell").expect("tableCell");
        let filled = types.create_and_fill(cell).expect("a cell has a default content");
        assert_eq!(filled.content.len(), 1);
        assert_eq!(filled.content[0].kind, NodeType::Paragraph);
    }
}
