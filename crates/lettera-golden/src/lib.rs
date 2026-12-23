//! Development tools for the golden corpus (they are not part of the app).
//!
//! - [`compare`]: the operations of `compare` (Rust side against TS oracle);
//! - [`doc_oracle`] and [`state_oracle`]: the oracle of `lettera-doc` against ProseMirror and TipTap;
//! - [`generate_docx`]: random documents and options for the oracle of DOCX writing;
//! - [`generate_lang`]: random cases for the oracle of `lettera-lang`;
//! - [`generate_md`]: random documents for the oracle of Markdown writing;
//! - [`generate_html`]: random raw HTML for the HTML-to-document oracle;
//! - [`generate_read`]: random Markdown for the oracle of reading (up to the HTML);
//! - [`generate_odt`]: random documents and options for the oracle of ODT writing;
//! - [`generate_project`]: random cases for the oracle of the project logic (backups, versions, session,
//!   binder, compilation);
//! - [`measure`]: the median time of a run;
//! - [`measure_office`]: the times of the ODT and DOCX writers;
//! - [`odt`]: the options of an ODT or DOCX export as JSON;
//! - [`office_oracle`]: the oracle of the ODT and DOCX writers;
//! - [`oracle`]: how the TypeScript is queried, in batches;
//! - [`normalize`]: the normalization of the DOCX/ODT packages, a 1:1 port of
//!   `scripts/golden/normalizza.ts`.

pub mod compare;
pub mod doc_oracle;
pub mod generate_config;
pub mod generate_docx;
pub mod generate_html;
pub mod generate_lang;
pub mod generate_md;
pub mod generate_odt;
pub mod generate_project;
pub mod generate_read;
pub mod measure;
pub mod measure_office;
pub mod normalize;
pub mod odt;
pub mod office_oracle;
pub mod oracle;
pub mod state_oracle;
