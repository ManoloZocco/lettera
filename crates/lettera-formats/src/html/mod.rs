//! From the document to HTML ([`write`]) and from HTML to the document: a small DOM, html5ever as the parser, DOMPurify with the app's
//! configuration, and ProseMirror's `DOMParser` with the editor's rules.

mod color;
mod css;
mod dom;
mod dom_parser;
mod error;
pub use error::Error;
mod generated;
mod json;
mod merge_img;
mod parser;
mod paths;
mod purify;
mod purify_tags;
mod serialize;
mod tabs;
mod write;
pub use write::{Linked, write};

use lettera_model::Node;

use self::parser::fragment;
use crate::js::trim;

/// Where the HTML comes from, which decides the steps it goes through.
#[doc(hidden)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Markdown text: `markdownToHtml` of the app (and `resolveImagePaths` if there is a folder).
    Markdown,
    /// HTML as the editor loads it from a document that holds HTML (`markdownToHtml` without the
    /// Markdown step).
    Html,
    /// HTML that was stored (`sanitizeStoredHtml`).
    Saved,
}

/// The results of the steps, for the tests against the original.
#[doc(hidden)]
pub struct Steps {
    /// The HTML after DOMPurify.
    pub sanitized: String,
    /// The HTML that the editor receives.
    pub final_html: String,
    /// The document that the editor builds from it.
    pub doc: Node,
}

/// The three steps, for the tests against the original: the sanitized HTML, the final HTML and the
/// document.
#[doc(hidden)]
pub fn steps(source: Source, text: &str, base_dir: Option<&str>) -> Result<Steps, String> {
    run(source, text, base_dir).map_err(|e| e.to_string())
}

fn run(source: Source, text: &str, base_dir: Option<&str>) -> Result<Steps, Error> {
    let (sanitized, final_html) = match source {
        Source::Markdown => {
            let body = extract_frontmatter(text);
            if trim(body).is_empty() {
                (String::new(), String::new())
            } else {
                let raw = crate::markdown::to_unsanitized_html(body)?;
                let sanitized = purify::sanitize(&merge_img::merge_image_metadata_comments(&raw));
                let with_tabs = tabs::keep_tabs_in_html(&sanitized);
                let resolved = match base_dir {
                    Some(dir) => paths::resolve_image_paths(&with_tabs, dir),
                    None => with_tabs,
                };
                (sanitized, resolved)
            }
        }
        Source::Html => {
            let sanitized = purify::sanitize(&merge_img::merge_image_metadata_comments(text));
            let with_tabs = tabs::keep_tabs_in_html(&sanitized);
            (sanitized, with_tabs)
        }
        Source::Saved => {
            let sanitized = if trim(text).is_empty() { String::new() } else { purify::sanitize(text) };
            (sanitized.clone(), sanitized)
        }
    };
    let doc = document_of(&final_html)?;
    Ok(Steps { sanitized, final_html, doc })
}

/// `div.innerHTML = html` and then `DOMParser.fromSchema(schema).parse(div)`: how the editor turns
/// HTML into a document.
fn document_of(html: &str) -> Result<Node, Error> {
    let (mut dom, root) = fragment(html, "div");
    dom_parser::parse(&mut dom, root)
}

/// `extractFrontmatter(text).body`: the text without the YAML block at the top, if there is one.
/// The block is `---`, a line break, anything up to the first line that starts with `---`.
pub(crate) fn extract_frontmatter(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("---") else { return text };
    let after_open = if let Some(r) = rest.strip_prefix("\r\n") {
        r
    } else if let Some(r) = rest.strip_prefix('\n') {
        r
    } else {
        return text;
    };
    let offset = text.len() - after_open.len();
    // The first `\r?\n---` at or after the start of the block.
    let Some(newline) = after_open.match_indices("\n---").map(|(i, _)| i).next() else { return text };
    let close = offset + newline + 1 + 3;
    let mut body = &text[close..];
    // `\r?\n?`
    if let Some(r) = body.strip_prefix('\r') {
        body = r;
    }
    if let Some(r) = body.strip_prefix('\n') {
        body = r;
    }
    body
}

/// `extractFrontmatter(text).frontmatter` is not empty.
pub(crate) fn has_frontmatter(text: &str) -> bool {
    extract_frontmatter(text).len() < text.len()
}

/// The document that the editor would open from HTML (sanitized, with its tabs kept).
pub fn to_document(html: &str) -> Result<Node, Error> {
    Ok(run(Source::Html, html, None)?.doc)
}

/// The document that the editor would open from a Markdown file, with the images resolved
/// against `base_dir`, the folder that holds it. The frontmatter is not part of the document.
pub(crate) fn read_markdown(md: &str, base_dir: Option<&str>) -> Result<Node, Error> {
    Ok(run(Source::Markdown, md, base_dir)?.doc)
}

#[doc(hidden)]
pub mod probe {
    //! Entry points to test single steps against the oracle.

    /// `DOMPurify.sanitize(html, config)` with the app's configuration.
    pub fn sanitize(html: &str) -> String {
        super::purify::sanitize(html)
    }
}
