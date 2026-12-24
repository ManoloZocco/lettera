//! Lettera file formats, without I/O: they receive and return data.
//!
//! [`markdown::write`] turns the document model into a `.md` file and [`markdown::read`] reads one;
//! [`html::to_document`] reads HTML; they give what the TypeScript version of Lettera gives. [`rtf::read`] reads
//! RTF files into a document, with the pictures that they hold (see [`import::Imported`]), and [`odt::read`]
//! does the same for OpenDocument files and [`docx::read`] for Word files; [`odt::write`] writes a document as
//! an OpenDocument file, and [`docx::write`] as a Word file. [`rtf::write`] is for the clipboard and the services of
//! the system.

pub mod docx;
pub mod export;
pub mod html;
pub mod import;
mod js;
mod link;
pub use link::is_allowed_uri;
pub mod markdown;
pub mod odt;
pub mod rtf;
