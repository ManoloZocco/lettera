//! Il modello del documento di Lettera.
//!
//! Un albero generico sul modello di ProseMirror (`Node`, `Mark`), lo schema dell'editor come
//! dato, e la lettura e la scrittura del JSON di TipTap (`editor.getJSON()`) **senza perdite**:
//! `da_json` seguito da `a_json` riproduce byte per byte il `doc.json` che l'app di oggi scrive.
//!
//! Il crate è puro: non legge file, non usa thread né orologio, non dipende da Tauri.
//!
//! ```
//! use lettera_model::{a_json, da_json, valida};
//!
//! let testo = "{\n  \"type\": \"doc\",\n  \"content\": [\n    {\n      \"type\": \"paragraph\",\n      \"attrs\": {\n        \"textAlign\": null\n      }\n    }\n  ]\n}";
//! let doc = da_json(testo).unwrap();
//! valida(&doc).unwrap();
//! assert_eq!(a_json(&doc), testo);
//! ```
//!
//! Le tabelle dello schema stanno in `schema_generato.rs`, che si rigenera dall'editor con
//! `bun run modello:schema`.

mod errore;
mod json;
mod schema;
mod schema_generato;
mod tipi;
mod valida;
mod valore;

pub use errore::{Errore, Motivo};
pub use json::{a_json, da_json, numero_js, stringa_json};
pub use schema::{schema, DefAttr, DefMark, DefNodo, Predefinito, Schema};
pub use tipi::{Mark, MarkType, Node, NodeType};
pub use valida::valida;
pub use valore::{Attrs, Valore};
