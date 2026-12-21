//! Strumenti di sviluppo per il corpus golden (non fanno parte dell'app).
//!
//! - [`confronto`]: le operazioni di `confronta` (strada Rust contro oracolo TS);
//! - [`genera_md`]: documenti casuali per l'oracolo della scrittura del Markdown;
//! - [`generate_html`]: random raw HTML for the HTML-to-document oracle;
//! - [`genera_leggi`]: Markdown casuale per l'oracolo della lettura (fino all'HTML);
//! - [`oracolo`]: come si interroga il TypeScript, a lotti;
//! - [`normalizza`]: la normalizzazione dei pacchetti DOCX/ODT, portata 1:1 da
//!   `scripts/golden/normalizza.ts`.

pub mod confronto;
pub mod generate_html;
pub mod genera_leggi;
pub mod genera_md;
pub mod normalizza;
pub mod oracolo;
