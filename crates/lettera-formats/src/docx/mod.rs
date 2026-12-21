//! Word (`.docx`): [`write`] makes it from the document model and [`read`] makes a document from it.
//!
//! The writer is a port of `src/lib/export-docx.ts` together with what the `docx` library (9.16.1) does with
//! it: the XML is composed as text and is the same, byte for byte. Only two things differ, both on purpose,
//! because the library keeps state or uses random numbers: the identifiers of the hyperlinks are counted, not
//! random, and the identifiers of the drawings start again from 1 in every file, as they do the first time the
//! app exports.
//!
//! The parts that never change are in `fixed/`, as the library writes them.

mod body;
mod package;
mod parts;
mod reader;
mod table;
mod xml;

use std::fmt;

use lettera_model::Node;

use crate::export::{ExportOptions, PackageError};

pub use self::reader::read;

/// Why a document cannot be written. These are the cases in which the TypeScript export fails too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A table with more cells (or a wider column span) than can be written.
    TableTooLarge,
    /// A picture whose size in the page is beyond what Word opens.
    ImageTooLarge,
    /// An attribute or an option has a value that the export cannot use; the text says which.
    InvalidAttribute(&'static str),
    /// The package could not be assembled.
    Package(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::TableTooLarge => f.write_str("the table is too large"),
            Error::ImageTooLarge => f.write_str("the picture is too large"),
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

/// Writes a document as a `.docx` package.
pub fn write(doc: &Node, options: &ExportOptions) -> Result<Vec<u8>, Error> {
    let written = body::write(doc, options)?;
    package::assemble(written, options)
}
