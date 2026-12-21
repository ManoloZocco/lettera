//! Lettera file formats, without I/O: they receive and return data.
//!
//! [`markdown::write`] turns the document model into a `.md` file and [`markdown::read`] reads one;
//! [`html::to_document`] reads HTML. They give what the TypeScript version of Lettera gives.

pub mod html;
mod js;
mod link;
pub mod markdown;
