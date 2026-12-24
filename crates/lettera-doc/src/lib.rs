//! Editing for Lettera documents.
//!
//! The document is an immutable tree ([`Node`]) that shares what does not change. A position is a
//! number, counted like in ProseMirror: one for each UTF-16 unit of text, one for each leaf, one
//! for each edge of a node. A change is a [`Step`], which can be undone and moved past others; a
//! [`Transform`] makes the steps for the operations of an editor.
//!
//! The crate is a port of ProseMirror (see `THIRD-PARTY-LICENSES.md`), and gives the same steps
//! for the same operations. It is pure: no files, no clock, no threads.
//!
//! ```
//! use lettera_doc::{Node, Transform};
//!
//! let model = lettera_model::from_json(
//!     r#"{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"Ciao"}]}]}"#,
//! )
//! .unwrap();
//! let mut change = Transform::new(Node::from_model(&model).unwrap());
//! change.split(3, 1, &[]).unwrap();
//! assert_eq!(change.doc().child_count(), 2);
//! ```

pub mod commands;
mod autolink;
mod content;
mod editor;
mod error;
mod fit;
mod fragment;
mod history;
mod latex;
mod lines;
mod linkify;
mod map;
mod mark;
mod node;
mod paste;
mod resolve;
mod selection;
mod settle;
pub mod find;
pub mod plain;
mod slice;
mod state;
mod step;
mod structure;
mod table;
mod tlds_generated;
mod transform;
mod typing;

pub use content::ContentMatch;
pub use editor::{Editor, Key};
pub use error::Error;
pub use fragment::Fragment;
pub use history::{History, Recording};
pub use latex::find_bare_latex;
pub use linkify::{find_addresses, Address};
pub use map::{Bias, Mapped, Mapping, StepMap};
pub use mark::Mark;
pub use node::{node_def, Node};
pub use resolve::{NodeRange, ResolvedPos};
pub use selection::Selection;
pub use slice::Slice;
pub use state::{State, Transaction};
pub use step::Step;
pub use structure::{
    can_join, can_split, drop_point, find_wrapping, insert_point, join_point, lift_target, Markup,
};
pub use table::{Axis, Rect, TableMap};
pub use transform::{MarkFilter, Transform};
pub use typing::Typing;
