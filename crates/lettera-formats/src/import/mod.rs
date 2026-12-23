//! What an importer of a word-processor format (RTF, ODT, DOCX) returns, and the pieces that the importers
//! share: they read paragraphs, and these modules make the document of them.
//!
//! The importers are pure: the shell reads the file, passes its bytes, and writes the images next to
//! the document it opens.

pub(crate) mod fields;
pub(crate) mod flow;
pub(crate) mod inline;
pub(crate) mod numbering;
pub(crate) mod package;
pub(crate) mod table;

use std::fmt;
use std::rc::Rc;

use lettera_model::{validate, Node, NodeType, Value};

use self::flow::{empty_paragraph, node};
use self::inline::{footnote_attrs, inline_nodes, push_text, Inline, Style};
use crate::link::is_allowed_uri;

/// Why a file cannot be read.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// The file is not in the format that the reader reads (its name: `RTF`).
    WrongFormat(&'static str),
    /// The file is in that format, but too damaged for anything to be read.
    Damaged(&'static str),
    /// The file is protected by a password.
    Encrypted,
    /// The reader built a document that does not respect the schema. It is a defect of the reader.
    Invalid(lettera_model::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::WrongFormat(name) => write!(f, "not a file in the {name} format"),
            Error::Damaged(name) => write!(f, "the {name} file is too damaged to be read"),
            Error::Encrypted => f.write_str("the file is protected by a password"),
            Error::Invalid(e) => write!(f, "the imported document is not valid: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// A picture found in the file, ready to be written to the assets folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    /// The file name, `img001.png`, `img002.jpeg`, ... The document refers to it as
    /// `<assets_dir>/<name>`.
    pub name: String,
    /// The bytes of the picture, in the format that the extension says.
    pub data: Vec<u8>,
}

/// A document read from a file of another format.
#[derive(Debug, Clone, PartialEq)]
pub struct Imported {
    /// The `doc` node. It passes `lettera_model::validate`.
    pub document: Node,
    /// The pictures that the document refers to, in the order in which they appear.
    pub images: Vec<Image>,
    /// What the reader could not keep: one for each kind of loss.
    pub warnings: Vec<Warning>,
}

/// Something that the document has lost in the import. `Display` says it in English; the shell has its
/// own words for the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Warning {
    /// The file is damaged: some of it may be missing.
    Damaged,
    /// This many pictures were in a format that the document cannot have, like EMF or TIFF.
    PicturesLeftOut(usize),
    /// There were pictures in footnotes, which hold only text.
    NotePicturesLeftOut,
    /// There were equations: only their text is left.
    EquationsAsText,
    /// This many characters of symbol fonts, which have no counterpart in Unicode or are not known.
    SymbolsLeftOut(usize),
    /// This many links had an address that the editor does not open: only their text is left.
    LinksRemoved(usize),
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Warning::Damaged => f.write_str("the file is damaged, and some of it may be missing"),
            Warning::PicturesLeftOut(n) => write!(f, "pictures left out because of their format: {n}"),
            Warning::NotePicturesLeftOut => f.write_str("pictures in footnotes were left out"),
            Warning::EquationsAsText => f.write_str("equations were read as plain text"),
            Warning::SymbolsLeftOut(n) => write!(f, "characters of symbol fonts left out: {n}"),
            Warning::LinksRemoved(n) => write!(f, "links removed because of their address: {n}"),
        }
    }
}

/// The longest address of a link.
pub(crate) const MAX_ADDRESS: usize = 16 << 10;
/// The bytes of addresses that the links of the document can add up to: the same one is in every piece of
/// the text of its link, and a file has it once.
const MAX_LINK_BYTES: usize = 16 << 20;

/// What was lost, counted while reading.
#[derive(Debug, Default)]
pub(crate) struct Losses {
    pub(crate) damaged: bool,
    pub(crate) equations: bool,
    pub(crate) symbols: usize,
    pictures: usize,
    note_pictures: bool,
    links: usize,
}

impl Losses {
    /// The address of a link, if the editor opens addresses like it and it is not too long.
    pub(crate) fn link(&mut self, href: &str) -> Option<Rc<str>> {
        if href.len() <= MAX_ADDRESS && is_allowed_uri(href) {
            Some(Rc::from(href))
        } else {
            self.links += 1;
            None
        }
    }

    /// A picture that the file names and that cannot be a file of the document.
    pub(crate) fn picture_left_out(&mut self) {
        self.pictures += 1;
    }

    fn warnings(&self) -> Vec<Warning> {
        [
            self.damaged.then_some(Warning::Damaged),
            (self.pictures > 0).then_some(Warning::PicturesLeftOut(self.pictures)),
            self.note_pictures.then_some(Warning::NotePicturesLeftOut),
            self.equations.then_some(Warning::EquationsAsText),
            (self.symbols > 0).then_some(Warning::SymbolsLeftOut(self.symbols)),
            (self.links > 0).then_some(Warning::LinksRemoved(self.links)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// The extension of a picture that the document can have: a PNG, JPEG, GIF, WebP or BMP, which every web view
/// shows. The others that word processors write (EMF, WMF, TIFF) would be broken pictures.
pub(crate) fn picture_extension(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if data.starts_with(b"\xFF\xD8\xFF") {
        Some("jpeg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("gif")
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        Some("webp")
    } else if data.starts_with(b"BM") && data.get(6..10) == Some(&[0; 4]) {
        // Two letters are not enough of a signature: the four reserved bytes are zero in every BMP.
        Some("bmp")
    } else {
        None
    }
}

/// The document being read, apart from the blocks of its body.
#[derive(Debug, Default)]
pub(crate) struct Import {
    assets_dir: String,
    images: Vec<Image>,
    /// The content of the footnotes, in order; the first is note 1.
    notes: Vec<Vec<Inline>>,
    pub(crate) losses: Losses,
    /// The bytes of addresses in the text so far.
    link_bytes: usize,
}

impl Import {
    pub(crate) fn new(assets_dir: &str) -> Import {
        Import { assets_dir: assets_dir.trim_end_matches('/').to_owned(), ..Import::default() }
    }

    /// Adds a run of text, without its link when the addresses are already too many.
    pub(crate) fn text(&mut self, out: &mut Vec<Inline>, text: &str, style: Style, mut href: Option<&Rc<str>>) {
        if let Some(address) = href {
            // Each line of the text has its own copy.
            let lines = 1 + text.matches('\u{2028}').count();
            let total = self.link_bytes.saturating_add(address.len().saturating_mul(lines));
            if total <= MAX_LINK_BYTES {
                self.link_bytes = total;
            } else {
                self.losses.damaged = true;
                href = None;
            }
        }
        push_text(out, text, style, href);
    }

    /// A picture of the text: a file of the document, if its format is one that the document can have.
    pub(crate) fn picture(&mut self, data: Vec<u8>, alt: &str) -> Option<Inline> {
        let Some(extension) = picture_extension(&data) else {
            self.losses.picture_left_out();
            return None;
        };
        let name = format!("img{:03}.{extension}", self.images.len() + 1);
        let src = if self.assets_dir.is_empty() { name.clone() } else { format!("{}/{name}", self.assets_dir) };
        self.images.push(Image { name, data });
        let mut image = Node::new(NodeType::Image);
        image.attrs.insert("src", Value::String(src));
        image.attrs.insert("alt", Value::String(alt.trim().to_owned()));
        Some(Inline::Image(image))
    }

    /// Stands for a picture in a footnote, which `finish` takes out: it is not to be a file.
    pub(crate) fn note_picture() -> Inline {
        Inline::Image(Node::new(NodeType::Image))
    }

    /// A footnote with this content. The number is for its reference in the text.
    pub(crate) fn note(&mut self, content: Vec<Inline>) -> usize {
        self.notes.push(content);
        self.notes.len()
    }

    /// The document with these blocks, and its footnotes at the end.
    pub(crate) fn finish(mut self, mut blocks: Vec<Node>) -> Result<Imported, Error> {
        for (index, mut content) in self.notes.into_iter().enumerate() {
            let before = content.len();
            content.retain(|i| !matches!(i, Inline::Image(_)));
            self.losses.note_pictures |= content.len() != before;
            let mut note = node(NodeType::FootnoteContent, inline_nodes(content));
            footnote_attrs(&mut note, index + 1);
            blocks.push(note);
        }
        if blocks.is_empty() {
            blocks.push(empty_paragraph());
        }
        let document = node(NodeType::Doc, blocks);
        validate(&document).map_err(Error::Invalid)?;
        Ok(Imported { document, images: self.images, warnings: self.losses.warnings() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_are_told_by_their_first_bytes() {
        for (data, extension) in [
            (&b"\x89PNG\r\n\x1a\n...."[..], Some("png")),
            (b"\xFF\xD8\xFF\xE0", Some("jpeg")),
            (b"GIF87a\x01\0", Some("gif")),
            (b"GIF89a\x01\0", Some("gif")),
            (b"RIFF\x10\0\0\0WEBPVP8 ", Some("webp")),
            (b"BM\x46\0\0\0\0\0\0\0\x36\0\0\0", Some("bmp")),
            // A sound, a text, a TIFF, an EMF, an SVG and pieces of signatures.
            (b"RIFF\x10\0\0\0WAVEfmt ", None),
            (b"BMW is not a picture", None),
            (b"II*\0\x08\0\0\0", None),
            (b"\x01\0\0\0\x6c\0\0\0", None),
            (b"<svg/>", None),
            (b"RIFF", None),
            (b"BM", None),
            (b"", None),
        ] {
            assert_eq!(picture_extension(data), extension, "{data:?}");
        }
    }
}
