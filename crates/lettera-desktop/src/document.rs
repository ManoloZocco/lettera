//! A document of a tab, and its file.

use std::path::Path;
use std::sync::Arc;
use std::time::SystemTime;

use lettera_cards::Deck;
use lettera_disk::text_codec::{TextEncoding, decode_text, encode_text};
use lettera_disk::{atomic_write, pictures, read_capped};
use lettera_doc::{Node, State, plain};
use lettera_formats::import::{Error, Warning};
use lettera_formats::{docx, markdown, odt, rtf};
use lettera_model::{Node as Model, NodeType, Value};
use lettera_workspace::files::{OpenKind, is_image, is_prose, open_kind};
use lettera_workspace::panes::{Content, Kind};
use lettera_workspace::paths::{extension, folder};

use crate::manuscript::project_of;
use crate::pictures::Details;

/// The look of a deck of cards cannot be read.
const BROKEN_DECK: &str = "CARDS";

/// What is between two lines of a file. A file that has more than one kind keeps them all.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LineEnd {
    Lf,
    CrLf,
    Cr,
}

impl LineEnd {
    fn of(text: &str) -> Self {
        let (all, windows) = (text.matches('\n').count(), text.matches("\r\n").count());
        if all == 0 && text.contains('\r') {
            Self::Cr
        } else if windows > 0 && windows == all && text.matches('\r').count() == windows {
            Self::CrLf
        } else {
            Self::Lf
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Lf => "\n",
            Self::CrLf => "\r\n",
            Self::Cr => "\r",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Document {
    pub doc: Node,
    /// The head of the file, which is not text to write.
    pub frontmatter: Option<String>,
    /// How the lines of the file end, if it is a plain text and not Markdown.
    line_end: Option<LineEnd>,
    /// When the file was written, as far as this document knows.
    pub modified: Option<SystemTime>,
    encoding: TextEncoding,
    bom: bool,
    /// The folder of its pictures, for a document that comes from a file of another format.
    pub home: Option<String>,
    /// If the file is a picture, and not a text at all.
    pub picture: Option<Details>,
    /// If it is a deck of cards. The document has the texts of them all.
    pub deck: Option<Arc<Deck>>,
    /// What the deck was made of, if it was made here.
    before: Option<Arc<Before>>,
}

/// A document that became a deck of cards.
#[derive(Debug)]
struct Before {
    doc: Node,
    frontmatter: Option<String>,
    modified: Option<SystemTime>,
    unsaved: bool,
    /// The deck as it was made.
    deck: Arc<Deck>,
}

impl Content for Document {
    fn is_blank(&self) -> bool {
        let mut blank = true;
        self.doc.descendants(|node, _| {
            blank &= match node.kind() {
                NodeType::Text => node.text().is_none_or(|text| text.trim().is_empty()),
                NodeType::CodeBlock | NodeType::Blockquote | NodeType::Table | NodeType::Callout | NodeType::LayoutRow => false,
                NodeType::HardBreak => true,
                _ => !node.is_leaf() || node.is_textblock(),
            };
            blank
        });
        blank
    }

    /// What cannot be a document stays a source: a deck of cards with a look that cannot be read, or lists that never end.
    fn to_rich(&self, _: Option<&str>) -> Self {
        let read = if self.is_plain() { self.to_text().and_then(|text| Self::parse(&text)) } else { Err(String::new()) };
        match read {
            Ok(rich) if rich.deck.is_none() => {
                Self { modified: self.modified, encoding: self.encoding, bom: self.bom, home: self.home.clone(), ..rich }
            }
            _ => self.clone(),
        }
    }

    /// Who wrote in the source that it is a deck of cards has the cards.
    fn end_source(&self, _: Option<&str>) -> Option<(Kind, Self)> {
        let read = if self.is_plain() { Self::parse(&self.to_text().ok()?).ok()? } else { self.clone() };
        Some((read.kind(), self.with_text_of(&read)))
    }
}

/// Gives the pictures of a document their folder.
fn place_pictures(node: &mut Model, folder: &str) {
    if node.kind == NodeType::Image
        && let Some(Value::String(src)) = node.attrs.get("src")
    {
        let src = format!("{folder}/{src}");
        node.attrs.insert("src", Value::String(src));
    }
    for child in &mut node.content {
        place_pictures(child, folder);
    }
}

/// If a file opens as a document. In a project, a text is one of its chapters.
fn is_rich(path: &str) -> bool {
    open_kind(path) == OpenKind::Rich || (is_prose(path) && project_of(folder(path)).is_some())
}

/// When a file was written; `None` if it is not there.
pub fn modified(path: &str) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|file| file.modified()).ok()
}

impl Document {
    pub fn parse(text: &str) -> Result<Self, String> {
        let text = text.replace("\r\n", "\n");
        if lettera_cards::is_deck(&text) {
            // Read as a text, or with the usual look, what is of the cards would be lost.
            let deck = Deck::read(&text).map_err(|_| BROKEN_DECK.to_owned())?;
            return Ok(Self::parse("")?.with_deck(Arc::new(deck)));
        }
        let (frontmatter, body) = markdown::split_frontmatter(&text);
        let doc = markdown::read(body, None).map_err(|e| e.to_string())?;
        // As it is after the first change: there is always a paragraph to write in, at the end.
        let state = State::new(Node::from_model(&doc).map_err(|e| e.to_string())?);
        let mut settled = state.transaction();
        settled.settle(&state).map_err(|e| e.to_string())?;
        Ok(Self {
            doc: settled.doc().clone(),
            frontmatter: frontmatter.map(str::to_owned),
            line_end: None,
            modified: None,
            encoding: TextEncoding::Utf8,
            bom: false,
            home: None,
            picture: None,
            deck: None,
            before: None,
        })
    }

    /// The document of a file of code, or of any other plain text.
    pub fn plain(text: &str) -> Result<Self, String> {
        let end = LineEnd::of(text);
        let doc = if end == LineEnd::Lf { plain::document(text) } else { plain::document(&text.replace(end.as_str(), "\n")) };
        Ok(Self {
            doc: doc.map_err(|e| e.to_string())?,
            frontmatter: None,
            line_end: Some(end),
            modified: None,
            encoding: TextEncoding::Utf8,
            bom: false,
            home: None,
            picture: None,
            deck: None,
            before: None,
        })
    }

    /// What a tab with this document is.
    pub fn kind(&self) -> Kind {
        match (&self.picture, self.is_plain()) {
            (Some(_), _) => Kind::Image,
            (_, true) => Kind::Code,
            (_, false) if self.deck.is_some() => Kind::Cards,
            (_, false) => Kind::Rich,
        }
    }

    pub fn is_plain(&self) -> bool {
        self.line_end.is_some()
    }

    /// The name of the encoding, when it is not the one that every file has today.
    pub fn old_encoding(&self) -> Option<&'static str> {
        match self.encoding {
            TextEncoding::Utf8 => None,
            TextEncoding::Utf16le => Some("UTF-16 LE"),
            TextEncoding::Utf16be => Some("UTF-16 BE"),
            TextEncoding::Windows1252 => Some("Windows-1252"),
        }
    }

    /// The same file with other cards.
    pub fn with_deck(&self, deck: Arc<Deck>) -> Self {
        Self { doc: deck.document(), frontmatter: None, deck: Some(deck), ..self.clone() }
    }

    /// The deck made of this document, that is `unsaved` or not. The document is kept.
    pub fn become_deck(&self, deck: Deck, unsaved: bool) -> Self {
        let deck = Arc::new(deck);
        let before = Before { doc: self.doc.clone(), frontmatter: self.frontmatter.clone(), modified: self.modified, unsaved, deck: deck.clone() };
        Self { before: Some(Arc::new(before)), ..self.with_deck(deck) }
    }

    /// The document that a deck was made of, if nobody changed the cards; if not, the one with their
    /// texts and a line between them. And if it is to be saved.
    pub fn without_deck(&self) -> (Self, bool) {
        if let (Some(deck), Some(before)) = (&self.deck, &self.before) {
            let is_made = Arc::ptr_eq(deck, &before.deck);
            if is_made || deck.says_the_same(&before.deck) {
                let unsaved = !is_made || before.unsaved || self.modified != before.modified;
                let (doc, frontmatter) = (before.doc.clone(), before.frontmatter.clone());
                return (Self { doc, frontmatter, deck: None, before: None, ..self.clone() }, unsaved);
            }
        }
        let frontmatter = self.deck.as_ref().and_then(|deck| deck.frontmatter());
        (Self { frontmatter, deck: None, before: None, ..self.clone() }, true)
    }

    /// If two of them have the same text. The look of the cards is a part of theirs.
    pub fn is_same(&self, other: &Self) -> bool {
        match (&self.deck, &other.deck) {
            (Some(deck), Some(other)) => Arc::ptr_eq(deck, other),
            (None, None) => self.doc.is_same(&other.doc),
            _ => false,
        }
    }

    pub fn read(path: &str) -> Result<Self, String> {
        // Before the text: a change in between is noticed later, and not lost.
        let modified = modified(path);
        if is_image(path) {
            return Ok(Self { modified, picture: Some(Details::read(path)?), ..Self::parse("")? });
        }
        let file = decode_text(&read_capped(Path::new(path))?)?;
        Ok(Self { modified, encoding: file.encoding, bom: file.bom, ..Self::of(path, &file.text)? })
    }

    /// A text file as it is, also when it could be shown as a document.
    pub fn read_source(path: &str) -> Result<Self, String> {
        let modified = modified(path);
        let file = decode_text(&read_capped(Path::new(path))?)?;
        Ok(Self { modified, encoding: file.encoding, bom: file.bom, ..Self::plain(&file.text)? })
    }

    /// The Markdown of a file without its unwanted escapes, if it seems to have some: see [`markdown::repair`].
    pub fn repaired(path: &str) -> Option<String> {
        if !is_rich(path) {
            return None;
        }
        let text = decode_text(&read_capped(Path::new(path)).ok()?).ok()?.text;
        markdown::is_escaped(&text).then(|| markdown::repair(&text))
    }

    /// The source of a document that has nothing to save: what is in its file, or what would be.
    pub fn to_source(&self, path: Option<&str>) -> Result<Self, String> {
        match path {
            _ if self.is_plain() => Ok(self.clone()),
            Some(path) => Self::read_source(path),
            None => Ok(Self { home: self.home.clone(), ..Self::plain(&self.to_text()?)? }),
        }
    }

    /// The document that a file would be with this text.
    pub fn of(path: &str, text: &str) -> Result<Self, String> {
        if !is_rich(path) {
            return Self::plain(text);
        }
        match Self::parse(text) {
            // So nothing of it is lost, and it can be put right by hand.
            Err(error) if error == BROKEN_DECK => Self::plain(text),
            read => read,
        }
    }

    /// A new document with what is in a file of another format, which stays as it is. The pictures
    /// go in a folder next to it.
    pub fn import(path: &str) -> Result<(Self, Vec<Warning>), String> {
        let read = match extension(path).as_str() {
            "docx" => docx::read,
            "odt" => odt::read,
            "rtf" => rtf::read,
            _ => return Err("UNSUPPORTED_FORMAT".to_owned()),
        };
        let mut imported = read(&read_capped(Path::new(path))?, "").map_err(|error| match error {
            Error::Encrypted => "ENCRYPTED".to_owned(),
            other => other.to_string(),
        })?;
        if !imported.images.is_empty() {
            let images: Vec<_> = imported.images.iter().map(|image| (image.name.as_str(), image.data.as_slice())).collect();
            // A link with the name of the folder could lead anywhere.
            let allowed = |folder: &Path| (!folder.is_symlink()).then(|| folder.to_owned());
            let folder = pictures::save(Path::new(path), &images, allowed)?;
            place_pictures(&mut imported.document, &folder);
        }
        let doc = Node::from_model(&imported.document).map_err(|e| e.to_string())?;
        let document = Self { doc, home: Some(folder(path).to_owned()), ..Self::parse("")? };
        Ok((document, imported.warnings))
    }

    /// The same for a new file, that can have a better encoding if this one has not every character.
    pub fn for_a_new_file(&self) -> Self {
        if self.bytes().is_ok() { self.clone() } else { self.to_utf8() }
    }

    pub fn to_utf8(&self) -> Self {
        Self { encoding: TextEncoding::Utf8, bom: false, ..self.clone() }
    }

    /// The text of another document, for the same file.
    pub fn with_text_of(&self, other: &Self) -> Self {
        // A source has its own ends of the lines; what becomes one, or is one no more, has those of the other.
        let line_end = other.line_end.map(|end| self.line_end.unwrap_or(end));
        Self { doc: other.doc.clone(), frontmatter: other.frontmatter.clone(), deck: other.deck.clone(), before: other.before.clone(), line_end, ..self.clone() }
    }

    /// The text of the file.
    pub fn to_text(&self) -> Result<String, String> {
        if self.picture.is_some() {
            return Err("a picture has no text".to_owned());
        }
        if let Some(end) = self.line_end {
            let text = plain::text(self.doc.content());
            return Ok(if end == LineEnd::Lf { text } else { text.replace('\n', end.as_str()) });
        }
        if let Some(deck) = &self.deck {
            return deck.write().map_err(|e| e.to_string());
        }
        markdown::write(&self.doc.to_model(), self.frontmatter.as_deref()).map_err(|e| e.to_string())
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        encode_text(&self.to_text()?, self.encoding, self.bom)
    }

    /// Writes the file, and says when.
    pub fn write(&self, path: &str) -> Result<Option<SystemTime>, String> {
        let bytes = self.bytes()?;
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

    /// A pipe waits for who writes in it: what happens while a file is being read can be decided.
    #[cfg(unix)]
    #[test]
    fn a_file_that_changes_while_it_is_read_is_noticed_later() {
        use std::time::{Duration, SystemTime};
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("uno.md");
        assert!(std::process::Command::new("mkfifo").arg(&path).status().unwrap().success());
        let before = std::fs::metadata(&path).unwrap().modified().unwrap();
        let writer = std::thread::spawn({
            let path = path.clone();
            move || {
                // It opens only when someone reads.
                let mut file = std::fs::File::options().write(true).open(&path).unwrap();
                file.set_modified(SystemTime::now() + Duration::from_secs(60)).unwrap();
                std::io::Write::write_all(&mut file, b"di fuori").unwrap();
            }
        });
        let document = Document::read(&path.to_string_lossy()).unwrap();
        writer.join().unwrap();
        assert_eq!(document.modified, Some(before));
        assert_ne!(modified(&path.to_string_lossy()), Some(before));
    }

    #[test]
    fn a_document_is_blank_when_closing_it_loses_nothing() {
        let blank = |text: &str| Document::parse(text).unwrap().is_blank();
        assert!(blank(""));
        assert!(blank("  \n\n"));
        assert!(!blank("a"));
        assert!(!blank("---"));
        assert!(!blank("![](foto.png)"));
        assert!(!blank("$$x$$"));
        // Someone put these there, although they are empty.
        assert!(!blank("```\n```"));
        assert!(!blank("| |\n|---|\n| |"));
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
        assert_eq!(document.to_text().unwrap(), "---\na: 1\nb: 2\n---\n\nuno\n\ndue");
    }

    #[test]
    fn a_file_of_code_comes_back_byte_for_byte() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("prova.ini");
        let path = path.to_str().unwrap();
        let files: [&[u8]; 8] = [
            b"",
            b"# non un titolo\n\n\n  *k* = \"v\"  \n",
            b"a\r\nb\r\n",
            b"a\r\nb\nc\rd",
            b"a\rb",
            b"perch\xe9 \\ no",
            b"\xef\xbb\xbfa\n",
            b"\xff\xfea\0\n\0",
        ];
        for bytes in files {
            std::fs::write(path, bytes).unwrap();
            let document = Document::read(path).unwrap();
            assert!(document.is_plain());
            document.write(path).unwrap();
            assert_eq!(std::fs::read(path).unwrap(), bytes);
        }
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
