//! Development tools for the golden corpus (they are not part of the app).
//!
//! - [`compare`]: the operations of `compare` (Rust side against TS oracle);
//! - [`generate_md`]: random documents for the oracle of Markdown writing;
//! - [`generate_html`]: random raw HTML for the HTML-to-document oracle;
//! - [`generate_read`]: random Markdown for the oracle of reading (up to the HTML);
//! - [`oracle`]: how the TypeScript is queried, in batches;
//! - [`normalize`]: the normalization of the DOCX/ODT packages, a 1:1 port of
//!   `scripts/golden/normalizza.ts`.

pub mod compare;
pub mod generate_html;
pub mod generate_md;
pub mod generate_read;
pub mod normalize;
pub mod oracle;
