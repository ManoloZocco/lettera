//! Lettera file formats, without I/O: they receive and return data.
//!
//! [`markdown::write`] turns the document model into a `.md` file and [`markdown::read`] reads one;
//! [`html::to_document`] reads HTML; they give what the TypeScript version of Lettera gives. [`rtf::read`] reads
//! RTF files into a document, with the pictures that they hold (see [`import::Imported`]). [`odt::write`]
//! writes a document as an OpenDocument file.

pub mod export;
pub mod html;
pub mod import;
mod js;
mod link;
pub mod markdown;
pub mod odt;
pub mod rtf;
