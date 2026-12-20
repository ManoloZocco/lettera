//! Strumenti di sviluppo per il corpus golden (non fanno parte dell'app).
//!
//! - [`confronto`]: le operazioni di `confronta` (strada Rust contro oracolo TS);
//! - [`normalizza`]: la normalizzazione dei pacchetti DOCX/ODT, portata 1:1 da
//!   `scripts/golden/normalizza.ts`.

pub mod confronto;
pub mod normalizza;
