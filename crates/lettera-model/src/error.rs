//! The error of the crate.

use std::fmt;

/// Why a node does not respect the schema (see [`validate`](crate::validate())).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The node type is not in the schema.
    UnknownNodeType(String),
    /// The mark type is not in the schema.
    UnknownMarkType(String),
    /// An attribute that the type does not have. `owner` is the name of the node or mark.
    UnknownAttribute {
        /// The node or mark type.
        owner: String,
        /// The name of the attribute.
        attribute: String,
    },
    /// The child at the given index cannot be here.
    ChildNotAllowed {
        /// The index of the child.
        index: usize,
        /// Its type.
        kind: String,
    },
    /// The children end too early: some are missing.
    IncompleteContent {
        /// The content expression of the node, for example `block+`.
        expression: String,
    },
    /// A `text` node without text, or another node with text.
    InconsistentText,
    /// An empty `text` node: ProseMirror does not allow it.
    EmptyText,
    /// A mark that the parent node does not allow on its children.
    MarkNotAllowed(String),
    /// Two marks that cannot go together (or the same mark twice).
    IncompatibleMarks(String, String),
    /// The marks are not in the order of the schema.
    MarksOutOfOrder(String, String),
}

/// The error of the crate: either the JSON cannot be read, or the tree does not respect the
/// schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The text is not valid JSON, or does not have the shape of a node.
    Json {
        /// What is wrong.
        message: String,
        /// The line (from 1), or 0 if there is none.
        line: usize,
        /// The column (from 1), or 0 if there is none.
        column: usize,
    },
    /// A node does not respect the schema.
    Invalid {
        /// Where: the path, as a JSON pointer from the root (for example `/content/3/content/0`;
        /// empty for the root itself).
        path: String,
        /// Why.
        reason: Reason,
    },
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::UnknownNodeType(t) => write!(f, "unknown node type \"{t}\""),
            Reason::UnknownMarkType(t) => write!(f, "unknown mark type \"{t}\""),
            Reason::UnknownAttribute { owner, attribute } => {
                write!(f, "\"{owner}\" does not have the attribute \"{attribute}\"")
            }
            Reason::ChildNotAllowed { index, kind } => {
                write!(f, "child {index} (\"{kind}\") cannot be here")
            }
            Reason::IncompleteContent { expression } => {
                write!(f, "incomplete content: \"{expression}\" is required")
            }
            Reason::InconsistentText => {
                f.write_str("text is only allowed in \"text\" nodes, and they must have it")
            }
            Reason::EmptyText => f.write_str("a \"text\" node cannot be empty"),
            Reason::MarkNotAllowed(m) => write!(f, "the mark \"{m}\" is not allowed here"),
            Reason::IncompatibleMarks(a, b) => {
                write!(f, "the marks \"{a}\" and \"{b}\" cannot go together")
            }
            Reason::MarksOutOfOrder(a, b) => {
                write!(f, "the mark \"{a}\" must come after \"{b}\"")
            }
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Json {
                message,
                line,
                column,
            } if *line > 0 => {
                write!(f, "invalid JSON (line {line}, column {column}): {message}")
            }
            Error::Json { message, .. } => write!(f, "invalid JSON: {message}"),
            Error::Invalid { path, reason } if path.is_empty() => {
                write!(f, "invalid document: {reason}")
            }
            Error::Invalid { path, reason } => {
                write!(f, "invalid document at {path}: {reason}")
            }
        }
    }
}

impl std::error::Error for Reason {}
impl std::error::Error for Error {}
