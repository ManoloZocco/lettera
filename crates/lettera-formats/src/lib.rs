//! Lettera file formats, without I/O: they receive and return data.
//!
//! Today there is only Markdown: [`markdown::write`] turns the document model into a `.md` file,
//! and [`markdown::to_unsanitized_html`] is the first half of reading one. Both give, byte for
//! byte, what the TypeScript version of Lettera gives.

pub mod markdown;
