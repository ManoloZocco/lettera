//! A document of a tab, and its file.

use std::path::Path;
use std::time::SystemTime;

use lettera_disk::text_codec::{TextEncoding, decode_text, encode_text};
use lettera_disk::{atomic_write, read_capped};
use lettera_doc::Node;
use lettera_formats::markdown;
use lettera_model::NodeType;
use lettera_workspace::panes::Content;

#[derive(Debug, Clone)]
pub struct Document {
    pub doc: Node,
    /// The head of the file, which is not text to write.
    pub frontmatter: Option<String>,
    /// When the file was written, as far as this document knows.
    pub modified: Option<SystemTime>,
    encoding: TextEncoding,
    bom: bool,
}

impl Content for Document {
    fn is_blank(&self) -> bool {
        let mut blank = true;
        self.doc.descendants(|node, _| {
            let text = node.text().map(|text| text.trim().is_empty());
            blank &= text.unwrap_or(!node.is_leaf() || node.is_textblock() || *node.kind() == NodeType::HardBreak);
            blank
        });
        blank
    }

    fn to_rich(&self, _: Option<&str>) -> Self {
        self.clone()
    }
}

/// When a file was written; `None` if it is not there.
pub fn modified(path: &str) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|file| file.modified()).ok()
}

impl Document {
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.replace("\r\n", "\n");
        let (frontmatter, body) = markdown::split_frontmatter(&text);
        let doc = markdown::read(body, None).map_err(|e| e.to_string())?;
        Ok(Self {
            doc: Node::from_model(&doc).map_err(|e| e.to_string())?,
            frontmatter: frontmatter.map(str::to_owned),
            modified: None,
            encoding: TextEncoding::Utf8,
            bom: false,
        })
    }

    /// If the file is a deck of cards: read as a text, the notes about its cards would be lost.
    fn is_cards(&self) -> bool {
        let head = self.frontmatter.as_deref().unwrap_or_default();
        head.lines().any(|line| line.split_once(':').is_some_and(|(key, value)| key.trim() == "cardMode" && value.trim() == "true"))
    }

    pub fn read(path: &str) -> Result<Self, String> {
        // Before the text: a change in between is noticed later, and not lost.
        let modified = modified(path);
        let file = decode_text(&read_capped(Path::new(path))?)?;
        let document = Self::parse(&file.text)?;
        if document.is_cards() {
            return Err("CARDS".to_owned());
        }
        Ok(Self { modified, encoding: file.encoding, bom: file.bom, ..document })
    }

    /// The same for a new file, which can have any character.
    pub fn to_utf8(&self) -> Self {
        Self { encoding: TextEncoding::Utf8, bom: false, ..self.clone() }
    }

    /// Another text for the same file.
    pub fn with_doc(&self, doc: Node) -> Self {
        Self { doc, ..self.clone() }
    }

    pub fn to_markdown(&self) -> Result<String, String> {
        markdown::write(&self.doc.to_model(), self.frontmatter.as_deref()).map_err(|e| e.to_string())
    }

    /// Writes the file, and says when.
    pub fn write(&self, path: &str) -> Result<Option<SystemTime>, String> {
        let bytes = encode_text(&self.to_markdown()?, self.encoding, self.bom)?;
        // A link stays a link: what is written is the file that it points to.
        let target = Path::new(path).canonicalize().unwrap_or_else(|_| path.into());
        atomic_write(&target, &bytes)?;
        Ok(modified(path))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_document_is_blank_when_closing_it_loses_nothing() {
        let blank = |text: &str| Document::parse(text).unwrap().is_blank();
        assert!(blank(""));
        assert!(blank("  \n\n"));
        assert!(!blank("a"));
        assert!(!blank("---"));
        assert!(!blank("![](foto.png)"));
        assert!(!blank("$$x$$"));
    }

    #[test]
    fn a_file_keeps_its_head_and_its_encoding() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("vecchio.md");
        let path = path.to_str().unwrap();
        let text = b"---\ntitolo: Uno\n---\n\nPerch\xe9 no";
        std::fs::write(path, text).unwrap();
        let document = Document::read(path).unwrap();
        assert_eq!(document.doc.text_content(), "Perché no");
        document.write(path).unwrap();
        assert_eq!(std::fs::read(path).unwrap(), text);
    }

    #[test]
    fn the_lines_of_a_file_from_windows_all_end_in_the_same_way() {
        let document = Document::parse("---\r\na: 1\r\nb: 2\r\n---\r\n\r\nuno\r\n\r\ndue\r\n").unwrap();
        assert_eq!(document.to_markdown().unwrap(), "---\na: 1\nb: 2\n---\n\nuno\n\ndue");
    }

    #[cfg(unix)]
    #[test]
    fn writing_through_a_link_keeps_the_link() {
        let folder = tempfile::tempdir().unwrap();
        let (file, link) = (folder.path().join("vero.md"), folder.path().join("legame.md"));
        std::fs::write(&file, "prima").unwrap();
        std::os::unix::fs::symlink(&file, &link).unwrap();
        Document::parse("dopo").unwrap().write(link.to_str().unwrap()).unwrap();
        assert!(link.is_symlink());
        assert!(std::fs::read_to_string(&file).unwrap().starts_with("dopo"));
    }
}
