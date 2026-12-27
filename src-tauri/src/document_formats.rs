//! Which files Lettera treats as written documents.

use std::path::Path;

/// Markdown documents, opened in the rich-text editor. The same list as
/// `MARKDOWN_EXTENSIONS` in src/lib/document-formats.ts and the "Markdown
/// Document" file association in tauri.conf.json; tests on both sides check
/// that they agree.
pub(crate) const MARKDOWN_EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd"];

/// Plain-text files that may hold prose: chapters of a project, notes.
pub(crate) const PROSE_TEXT_EXTENSIONS: &[&str] = &["txt", "text"];

/// MDX: read as the documents, but opened as code, since the editor would drop
/// its components.
const MDX_EXTENSION: &str = "mdx";

/// True for the documents the workspace search and the sidebar previews read:
/// Markdown, MDX and plain-text prose, whatever the case of the extension.
pub(crate) fn is_text_document(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|e| e.to_str()) else {
        return false;
    };
    let extension = extension.to_ascii_lowercase();
    MARKDOWN_EXTENSIONS.contains(&extension.as_str())
        || PROSE_TEXT_EXTENSIONS.contains(&extension.as_str())
        || extension == MDX_EXTENSION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_markdown_and_plain_text_are_text_documents() {
        for name in ["a.md", "a.MD", "a.markdown", "a.mdx", "a.mdown", "a.mkd", "a.txt", "a.text"] {
            assert!(is_text_document(Path::new(name)), "{}", name);
        }
        for name in ["a.rmd", "a.org", "a.py", "a.docx", "Makefile", ".md"] {
            assert!(!is_text_document(Path::new(name)), "{}", name);
        }
    }

    #[test]
    fn the_markdown_association_lists_exactly_the_markdown_extensions() {
        let conf: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let association = conf["bundle"]["fileAssociations"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == "Markdown Document")
            .expect("a Markdown Document association");
        let mut declared: Vec<&str> = association["ext"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| e.as_str().unwrap())
            .collect();
        declared.sort_unstable();
        let mut ours = MARKDOWN_EXTENSIONS.to_vec();
        ours.sort_unstable();
        assert_eq!(declared, ours);
    }
}
