//! The content automaton: what a node can hold, and what is missing.

use lettera_model::{schema, NodeDef, NodeType};

use crate::fragment::Fragment;
use crate::node::Node;

/// Do the two definitions describe the same type?
pub(crate) fn same(a: &NodeDef, b: &NodeDef) -> bool {
    std::ptr::eq(a, b)
}

pub(crate) fn is_leaf(def: &NodeDef) -> bool {
    def.states.first().is_none_or(|s| s.edges.is_empty())
}

pub(crate) fn is_textblock(def: &NodeDef) -> bool {
    !def.inline && def.inline_content
}

/// Can the content of the two types be joined?
pub(crate) fn compatible(a: &NodeDef, b: &NodeDef) -> bool {
    let (Some(first), Some(second)) = (a.states.first(), b.states.first()) else {
        return false;
    };
    same(a, b)
        || first
            .edges
            .iter()
            .any(|(t, _)| second.edges.iter().any(|(o, _)| o == t))
}

/// Can these children, with their marks, be the whole content of the type?
pub(crate) fn valid_content(def: &'static NodeDef, content: &Fragment) -> bool {
    ContentMatch::start(def)
        .match_fragment(content)
        .is_some_and(ContentMatch::valid_end)
        && content.iter().all(|n| allows_marks(def, n))
}

pub(crate) fn allows_marks(def: &NodeDef, child: &Node) -> bool {
    child.marks().iter().all(|m| def.allows_mark(m.kind()))
}

/// A state of the content automaton of a node type: the children read so far.
#[derive(Debug, Clone, Copy)]
pub struct ContentMatch {
    def: &'static NodeDef,
    state: usize,
}

impl ContentMatch {
    /// The state before the first child.
    pub fn start(def: &'static NodeDef) -> Self {
        ContentMatch { def, state: 0 }
    }

    /// True if the children can end here.
    pub fn valid_end(self) -> bool {
        self.def.valid_end(self.state)
    }

    fn edges(self) -> &'static [(NodeType, usize)] {
        self.def.states.get(self.state).map_or(&[], |s| s.edges)
    }

    /// The types that can come here, in the order in which the schema prefers them.
    pub(crate) fn types(self) -> impl Iterator<Item = &'static NodeDef> {
        self.edges()
            .iter()
            .filter_map(|(kind, _)| schema().node(kind))
    }

    /// The state after a child of the given type, or `None` if it cannot be here.
    pub fn match_type(self, kind: &NodeType) -> Option<Self> {
        self.def.step(self.state, kind).map(|state| ContentMatch {
            def: self.def,
            state,
        })
    }

    /// The state after all the children of the fragment.
    pub fn match_fragment(self, content: &Fragment) -> Option<Self> {
        self.match_nodes(content.nodes())
    }

    pub(crate) fn match_nodes(self, nodes: &[Node]) -> Option<Self> {
        nodes.iter().try_fold(self, |m, n| m.match_type(n.kind()))
    }

    /// The type to use when a new child is needed here: the first one that is not text.
    pub fn default_type(self) -> Option<&'static NodeDef> {
        self.types().find(|def| def.kind != NodeType::Text)
    }

    /// The nodes to add so that `after` can follow (and, with `to_end`, so that the content is
    /// then complete). `None` if there is no way.
    pub fn fill_before(self, after: &[Node], to_end: bool) -> Option<Fragment> {
        fn search(
            at: ContentMatch,
            after: &[Node],
            to_end: bool,
            seen: &mut Vec<usize>,
            types: &mut Vec<&'static NodeDef>,
        ) -> bool {
            let finished = at.match_nodes(after);
            if finished.is_some_and(|m| !to_end || m.valid_end()) {
                return true;
            }
            for (kind, next) in at.edges() {
                if *kind == NodeType::Text || seen.contains(next) {
                    continue;
                }
                let Some(def) = schema().node(kind) else {
                    continue;
                };
                seen.push(*next);
                types.push(def);
                let next = ContentMatch {
                    def: at.def,
                    state: *next,
                };
                if search(next, after, to_end, seen, types) {
                    return true;
                }
                types.pop();
            }
            false
        }
        let mut types = Vec::new();
        if !search(self, after, to_end, &mut vec![self.state], &mut types) {
            return None;
        }
        types
            .into_iter()
            .map(|def| Node::create_and_fill(def, None, Fragment::empty()))
            .collect::<Option<Vec<_>>>()
            .map(Fragment::from_nodes)
    }

    /// The nodes to put around the target so that it can stay here, from the outermost. Empty
    /// if it can stay as it is; `None` if there is no way.
    pub fn find_wrapping(self, target: &NodeType) -> Option<Vec<&'static NodeDef>> {
        struct Active {
            at: ContentMatch,
            kind: Option<&'static NodeDef>,
            via: usize,
        }
        let mut seen: Vec<&NodeType> = Vec::new();
        let mut active = vec![Active {
            at: self,
            kind: None,
            via: 0,
        }];
        let mut current = 0;
        while current < active.len() {
            let Active { at, kind, .. } = active[current];
            if at.match_type(target).is_some() {
                let mut result = Vec::new();
                let mut i = current;
                while let Some(kind) = active[i].kind {
                    result.push(kind);
                    i = active[i].via;
                }
                result.reverse();
                return Some(result);
            }
            for (edge, next) in at.edges() {
                let Some(def) = schema().node(edge) else {
                    continue;
                };
                if !is_leaf(def)
                    && !seen.contains(&edge)
                    && (kind.is_none() || at.def.valid_end(*next))
                {
                    active.push(Active {
                        at: ContentMatch::start(def),
                        kind: Some(def),
                        via: current,
                    });
                    seen.push(edge);
                }
            }
            current += 1;
        }
        None
    }
}

/// The content with what has to come before it, and after it too if `to_end`, to be that of a
/// node of this type.
pub(crate) fn completed(
    def: &'static NodeDef,
    content: &Fragment,
    to_end: bool,
) -> Option<Fragment> {
    let start = ContentMatch::start(def);
    let mut content = start.fill_before(content.nodes(), false)?.append(content);
    if to_end {
        let end = start.match_fragment(&content)?.fill_before(&[], true)?;
        content = content.append(&end);
    }
    Some(content)
}
