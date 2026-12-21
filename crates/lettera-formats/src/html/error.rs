use std::fmt;

use crate::markdown::MarkedError;

/// Why a text cannot be read as a document.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The Markdown port (`marked`) failed, or the text was nested too deeply for it.
    Marked(MarkedError),
    /// The editor's HTML parser throws on this HTML (`TypeError` in the original).
    Parse(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Marked(e) => write!(f, "marked: {e}"),
            Error::Parse(m) => write!(f, "the HTML cannot be parsed: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<MarkedError> for Error {
    fn from(e: MarkedError) -> Self {
        Error::Marked(e)
    }
}
