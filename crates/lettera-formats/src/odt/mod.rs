//! OpenDocument Text (`.odt`): [`write`] makes it from the document model and [`read`] reads it into one.
//!
//! The writer: the document model to OpenDocument Text, for LibreOffice, Collabora, OnlyOffice and any editor
//! that follows the ISO standard.
//!
//! A port of `src/lib/export-odt.ts`: the XML is composed as text and is the same, byte for byte. The
//! package has `mimetype` first and stored uncompressed, then `content.xml`, `styles.xml`, `meta.xml`, the
//! pictures and the manifest. Paragraph and text formatting go into automatic styles generated on demand,
//! one per distinct combination, as Writer itself does: the order in which the styles are asked for decides
//! their names.

mod body;
mod package;
mod parts;
mod reader;
mod styles;

use std::fmt;

use lettera_model::Node;

use crate::export::{ExportOptions, PackageError};

pub use self::reader::read;

/// Why a document cannot be written. These are the cases in which the TypeScript export fails too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A table with more cells (or a wider column span) than can be written.
    TableTooLarge,
    /// An attribute has a value that the export cannot use; the text says which.
    InvalidAttribute(&'static str),
    /// The package could not be assembled.
    Package(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TableTooLarge => f.write_str("the table is too large"),
            Error::InvalidAttribute(what) => write!(f, "invalid value of the attribute {what}"),
            Error::Package(m) => write!(f, "cannot assemble the package: {m}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<PackageError> for Error {
    fn from(e: PackageError) -> Self {
        Error::Package(e.0)
    }
}

/// Writes a document as an `.odt` package.
pub fn write(doc: &Node, options: &ExportOptions) -> Result<Vec<u8>, Error> {
    let written = body::write(doc, options)?;
    package::assemble(&written, options)
}
