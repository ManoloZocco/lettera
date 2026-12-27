//! A rich text editor for GPUI, over `lettera-doc`.
//!
//! [`EditorView`] shows a document and lets it be edited: it lays out the text, moves the cursor,
//! talks with the input methods. It does not know about files, settings, or the application.

#![warn(missing_docs)]

mod a11y;
pub mod actions;
mod clipboard;
#[cfg(not(target_os = "macos"))]
pub mod exchange;
mod files;
mod flow;
mod focus;
mod formula;
mod inline;
mod layout;
#[cfg(target_os = "macos")]
pub mod macos;
mod motion;
mod pictures;
mod spelling;
mod style;
mod syntax;
mod view;

#[cfg(test)]
mod tests;

pub use focus::{Fade, FindAround, FindParts, Lit, Typewriter};
pub use formula::{DrawFormula, Formula, FormulaDrawing, FormulaKind, draw_formulas};
pub use inline::parse_color;
pub use layout::Align;
pub use pictures::{FindPicture, is_picture};
pub use spelling::Spelling;
pub use style::{CodeColors, Colors, Style};
pub use syntax::Token;
pub use view::{
    EditorEvent, EditorView, Hints, NewPicture, PICTURE_SHARES, PaintSign, Place, Snippet,
    TablePlace,
};
