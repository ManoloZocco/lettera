//! The document schema, as data.
//!
//! The tables live in `schema_generated.rs`, which the script `scripts/modello/schema.run.ts`
//! derives from the real editor (`createDocumentExtensions`): they are not written by hand.

use crate::schema_generated::{LINEBREAK_NODE, MARKS, NODES, ROOT_NODE};
use crate::value::{Attrs, Value};
use crate::{MarkType, NodeType};

/// The schema: which nodes and marks exist, with which attributes and where they can go.
#[derive(Debug)]
pub struct Schema {
    root: NodeType,
    linebreak: NodeType,
    nodes: &'static [NodeDef],
    marks: &'static [MarkDef],
}

static SCHEMA: Schema = Schema {
    root: ROOT_NODE,
    linebreak: LINEBREAK_NODE,
    nodes: NODES,
    marks: MARKS,
};

/// The schema of the Lettera editor.
pub fn schema() -> &'static Schema {
    &SCHEMA
}

impl Schema {
    /// The type of the root node (`doc`).
    pub fn root(&self) -> &NodeType {
        &self.root
    }

    /// The type of the node that stands for a newline where the text cannot contain one
    /// (`hardBreak`): it becomes `\n` when a paragraph turns into a code block, and back.
    pub fn linebreak(&self) -> &NodeType {
        &self.linebreak
    }

    /// All the node types, in the order of the ProseMirror schema.
    pub fn nodes(&self) -> &'static [NodeDef] {
        self.nodes
    }

    /// All the mark types, in the order of the schema (which is the order in which they appear
    /// on a node).
    pub fn marks(&self) -> &'static [MarkDef] {
        self.marks
    }

    /// The definition of a node type; `None` for `Other`.
    pub fn node(&self, kind: &NodeType) -> Option<&'static NodeDef> {
        self.nodes.iter().find(|d| d.kind == *kind)
    }

    /// The definition of a mark type; `None` for `Other`.
    pub fn mark(&self, kind: &MarkType) -> Option<&'static MarkDef> {
        self.marks.iter().find(|d| d.kind == *kind)
    }

    /// The position of a mark in the schema: the marks of a node are in this order.
    pub fn mark_rank(&self, kind: &MarkType) -> Option<usize> {
        self.marks.iter().position(|d| d.kind == *kind)
    }
}

/// The definition of a node type.
#[derive(Debug)]
#[non_exhaustive]
pub struct NodeDef {
    /// The type.
    pub kind: NodeType,
    /// The name in the JSON.
    pub name: &'static str,
    /// The groups it belongs to (`block`, `inline`, `list`, ...).
    pub groups: &'static [&'static str],
    /// The ProseMirror content expression, for example `block+`. Empty for leaves.
    pub content: &'static str,
    /// True if the content is inline (text and inline nodes).
    pub inline_content: bool,
    /// True if the node sits inside a line of text.
    pub inline: bool,
    /// True if it is a leaf that cannot be edited inside.
    pub atom: bool,
    /// True if it contains code (no marks, no formatting).
    pub code: bool,
    /// True if the cursor does not cross it (table cells).
    pub isolating: bool,
    /// True if it keeps its own shape when the content is replaced.
    pub defining: bool,
    /// True if the node can be selected as a whole.
    pub selectable: bool,
    /// The marks allowed on the children; `None` if all.
    pub marks: Option<&'static [MarkType]>,
    /// The attributes, in the order in which TipTap writes them.
    pub attrs: &'static [AttrDef],
    /// The content automaton; state 0 is the start.
    pub states: &'static [ContentState],
}

/// The definition of a mark type.
#[derive(Debug)]
#[non_exhaustive]
pub struct MarkDef {
    /// The type.
    pub kind: MarkType,
    /// The name in the JSON.
    pub name: &'static str,
    /// The marks that this one excludes. It includes itself, unless the schema says otherwise.
    pub excludes: &'static [MarkType],
    /// True if text typed at the end of the mark carries it too.
    pub inclusive: bool,
    /// True if it continues in the block that Enter starts.
    pub keep_on_split: bool,
    /// The attributes, in the order in which TipTap writes them.
    pub attrs: &'static [AttrDef],
}

/// An attribute of a node or a mark.
#[derive(Debug)]
#[non_exhaustive]
pub struct AttrDef {
    /// The name.
    pub name: &'static str,
    /// The default value.
    pub default: DefaultValue,
    /// True if a node that is split passes it to the new one.
    pub keep_on_split: bool,
}

/// The default value of an attribute. Only simple values are allowed: the script that
/// generates the schema stops at a default that is not one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DefaultValue {
    /// `null`.
    Null,
    /// A boolean.
    Bool(bool),
    /// An integer.
    Integer(i64),
    /// A number with a decimal part.
    Decimal(f64),
    /// A string.
    Text(&'static str),
}

/// A state of the content automaton: ProseMirror derives it from the content expression.
#[derive(Debug)]
#[non_exhaustive]
pub struct ContentState {
    /// True if the children can end here.
    pub valid_end: bool,
    /// For each child type allowed in this state, the state it moves to. The order counts:
    /// ProseMirror tries the types in this order when it fills or wraps a node.
    pub edges: &'static [(NodeType, usize)],
}

impl DefaultValue {
    /// The value as a `Value`.
    pub fn to_value(&self) -> Value {
        match *self {
            DefaultValue::Null => Value::Null,
            DefaultValue::Bool(b) => Value::Bool(b),
            DefaultValue::Integer(n) => Value::Number(n as f64),
            DefaultValue::Decimal(n) => Value::Number(n),
            DefaultValue::Text(t) => Value::String(t.to_owned()),
        }
    }
}

fn defaults(attrs: &[AttrDef]) -> Attrs {
    let mut map = Attrs::new();
    for a in attrs {
        map.insert(a.name, a.default.to_value());
    }
    map
}

impl NodeDef {
    /// All the attributes at their defaults, in the order in which TipTap writes them.
    pub fn default_attrs(&self) -> Attrs {
        defaults(self.attrs)
    }

    /// The automaton state reached by reading a child, or `None` if it cannot be here.
    pub fn step(&self, state: usize, child: &NodeType) -> Option<usize> {
        let s = self.states.get(state)?;
        s.edges
            .iter()
            .find(|(t, _)| t == child)
            .map(|&(_, next)| next)
    }

    /// True if the children can end in the given state.
    pub fn valid_end(&self, state: usize) -> bool {
        self.states.get(state).is_some_and(|s| s.valid_end)
    }

    /// Does the node allow this mark on its children?
    pub fn allows_mark(&self, kind: &MarkType) -> bool {
        self.marks.map_or(true, |allowed| allowed.contains(kind))
    }

    /// True if the node belongs to the group.
    pub fn in_group(&self, group: &str) -> bool {
        self.groups.contains(&group)
    }
}

impl MarkDef {
    /// All the attributes at their defaults, in the order in which TipTap writes them.
    pub fn default_attrs(&self) -> Attrs {
        defaults(self.attrs)
    }
}
