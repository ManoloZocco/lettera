//! The error of the crate.

use std::fmt;

/// Why an operation on a document failed. The document is never changed by a failed operation.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The document contains a node or mark type that the schema does not know.
    UnknownType(String),
    /// A position outside the document (or a range that ends before it starts).
    OutOfRange(usize),
    /// A position in the middle of a character that takes two UTF-16 units.
    InsideCharacter(usize),
    /// The result would not respect the schema: the node with this name cannot hold that content.
    InvalidContent(&'static str),
    /// The two sides of a change do not fit together.
    DoesNotFit(&'static str),
    /// There is no node at the position.
    NoNode(usize),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::UnknownType(name) => write!(f, "unknown type `{name}`"),
            Error::OutOfRange(pos) => write!(f, "position {pos} out of range"),
            Error::InsideCharacter(pos) => write!(f, "position {pos} is inside a character"),
            Error::InvalidContent(name) => write!(f, "invalid content for node `{name}`"),
            Error::DoesNotFit(what) => f.write_str(what),
            Error::NoNode(pos) => write!(f, "no node at position {pos}"),
        }
    }
}

impl std::error::Error for Error {}
