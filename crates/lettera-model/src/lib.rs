//! The document model of Lettera.
//!
//! A generic tree modelled on ProseMirror (`Node`, `Mark`), the editor schema as data, and
//! reading and writing of TipTap JSON (`editor.getJSON()`) **without loss**: `from_json`
//! followed by `to_json` reproduces, byte for byte, the `doc.json` that today's app writes.
//!
//! The crate is pure: it reads no files, uses no threads or clock, and does not depend on Tauri.
//!
//! ```
//! use lettera_model::{from_json, to_json, validate};
//!
//! let text = "{\n  \"type\": \"doc\",\n  \"content\": [\n    {\n      \"type\": \"paragraph\",\n      \"attrs\": {\n        \"textAlign\": null\n      }\n    }\n  ]\n}";
//! let doc = from_json(text).unwrap();
//! validate(&doc).unwrap();
//! assert_eq!(to_json(&doc), text);
//! ```
//!
//! The schema tables live in `schema_generated.rs`, which is regenerated from the editor with
//! `bun run modello:schema`.

mod error;
pub mod js;
mod json;
mod schema;
mod schema_generated;
mod types;
mod validate;
mod value;

pub use error::{Error, Reason};
pub use json::{from_json, js_number, json_string, to_json};
pub use schema::{schema, AttrDef, ContentState, DefaultValue, MarkDef, NodeDef, Schema};
pub use types::{Mark, MarkType, Node, NodeType};
pub use validate::validate;
pub use value::{Attrs, Value};
