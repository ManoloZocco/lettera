//! Markdown, in both directions, like the TypeScript app and bugs included. This module is the
//! writer: from the document model to the `.md` file, byte for byte (`htmlToMarkdown` and
//! `composeMarkdownFile` of `src/lib/markdown.ts`). The reader is `marked`, then `html`.
//!
//! Today's path is JSON → HTML (`editor.getHTML()`) → DOM → turndown. Here the model goes straight
//! to Markdown without HTML: `from_model` builds the element tree the HTML would have,
//! `turndown` and `rules` are the port of turndown 7.2.5 and of the app's rules, `tab` is the
//! placeholder round trip for tabs.

mod from_model;
mod marked;
mod repair;
mod rules;
mod tab;
mod tree;
mod turndown;

use std::fmt;

pub use repair::{is_escaped, repair};
pub use marked::{to_unsanitized_html, Error as MarkedError};

use lettera_model::js::is_space;
use lettera_model::Node;

/// Why a document cannot be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The root is not a `doc` node.
    RootNotDoc(String),
    /// A node type that has no `renderHTML` (`footnoteRenumber`, `doc` inside the document) or
    /// that the schema does not know.
    UnwritableNode(String),
    /// A mark type the schema does not know.
    UnknownMark(String),
    /// A `text` node without text.
    MissingText,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::RootNotDoc(t) => write!(f, "the root is \"{t}\", not \"doc\""),
            Error::UnwritableNode(t) => {
                write!(f, "node \"{t}\" cannot be written to Markdown")
            }
            Error::UnknownMark(t) => write!(f, "mark \"{t}\" is not in the schema"),
            Error::MissingText => f.write_str("a text node has no text"),
        }
    }
}

impl std::error::Error for Error {}

/// The document that the editor opens from a Markdown file (`markdownToRichTab`): the text
/// without its frontmatter, converted to HTML, sanitized and read as the editor reads HTML.
/// `base_dir` is the folder of the file: if there is one, images with a relative path are
/// resolved against it.
pub fn read(md: &str, base_dir: Option<&str>) -> Result<Node, crate::html::Error> {
    crate::html::read_markdown(md, base_dir)
}

/// Divides a file into its frontmatter, with the `---` lines, and what [`read`] reads of it
/// (`extractFrontmatter`). [`write()`] puts the two together again, with
/// lines that end in `\n`: a text with `\r\n` has to be converted before, or it becomes a mix.
pub fn split_frontmatter(md: &str) -> (Option<&str>, &str) {
    let body = crate::html::extract_frontmatter(md);
    let head = md[..md.len() - body.len()].trim_end_matches(['\r', '\n']);
    ((!head.is_empty()).then_some(head), body)
}

/// If a file is not Markdown but HTML, from an old version of the app: it begins with the tag of a
/// block (`isMarkdownContent`, the other way round). [`crate::html::to_document`] reads it.
pub fn is_html(text: &str) -> bool {
    const BLOCKS: &str = "!doctype html head body meta title style p h1 h2 h3 h4 h5 h6 div section article header footer \
        main nav figure ul ol dl table blockquote pre hr img";
    let Some(tag) = text.trim_start_matches(is_space).strip_prefix('<') else { return false };
    let end = tag.find(|c| is_space(c) || matches!(c, '/' | '>'));
    end.is_some_and(|end| BLOCKS.split_ascii_whitespace().any(|name| tag[..end].eq_ignore_ascii_case(name)))
}

/// Returns the Markdown file of a document: the body, preceded by the frontmatter if there is one
/// (`composeMarkdownFile(htmlToMarkdown(editor.getHTML()), frontmatter)`).
///
/// `doc` is the root node (`doc`) of the model, as `lettera_model::from_json` returns it. Schema
/// conformance is not checked (`lettera_model::validate` does that): a document the editor cannot
/// produce may give any output.
///
/// The frontmatter is the raw YAML, with the `---` lines, as it is in the tab (`Tab.frontmatter`):
/// an empty frontmatter means "none", as in the TypeScript code.
pub fn write(doc: &Node, frontmatter: Option<&str>) -> Result<String, Error> {
    let mut built = from_model::build(doc)?;
    if built.has_tab {
        tab::protect(&mut built.tree, built.root);
    }
    let body = tab::restore(&turndown::resolve_marks(turndown::convert(built.tree, built.root)));
    Ok(match frontmatter {
        Some(f) if !f.is_empty() => format!("{f}\n\n{body}"),
        // A document that begins with a horizontal line, and has another one, would be read back with all that is
        // between them as its frontmatter.
        _ if crate::html::has_frontmatter(&body) => format!("***{}", &body[3..]),
        _ => body,
    })
}
