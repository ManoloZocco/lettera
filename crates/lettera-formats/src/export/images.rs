//! The pictures of an export. Reading them and turning SVG or WebP into PNG is the job of the caller; here
//! there is what the writers need to know about them.

use std::collections::HashSet;

use lettera_model::{Node, NodeType, Value};

/// The formats that both Word and Writer accept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize), serde(rename_all = "camelCase"))]
pub enum ImageType {
    /// PNG.
    Png,
    /// JPEG.
    Jpg,
    /// GIF.
    Gif,
    /// Windows bitmap.
    Bmp,
}

impl ImageType {
    /// The file extension.
    pub fn extension(self) -> &'static str {
        match self {
            ImageType::Png => "png",
            ImageType::Jpg => "jpg",
            ImageType::Gif => "gif",
            ImageType::Bmp => "bmp",
        }
    }

    /// The media type.
    pub fn mime(self) -> &'static str {
        match self {
            ImageType::Png => "image/png",
            ImageType::Jpg => "image/jpeg",
            ImageType::Gif => "image/gif",
            ImageType::Bmp => "image/bmp",
        }
    }
}

/// A picture ready to be embedded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportImage {
    /// The bytes of the file.
    pub data: Vec<u8>,
    /// Its format.
    pub kind: ImageType,
    /// Intrinsic width in CSS pixels.
    pub width: u32,
    /// Intrinsic height in CSS pixels.
    pub height: u32,
}

/// The `src` of every image of a document, once each, in document order: what the caller has to read.
pub fn image_sources(doc: &Node) -> Vec<&str> {
    fn collect<'a>(node: &'a Node, seen: &mut HashSet<&'a str>, out: &mut Vec<&'a str>) {
        if node.kind == NodeType::Image {
            if let Some(Value::String(src)) = node.attrs.get("src") {
                if !src.is_empty() && seen.insert(src) {
                    out.push(src);
                }
            }
        }
        node.content.iter().for_each(|c| collect(c, seen, out));
    }
    let mut out = Vec::new();
    collect(doc, &mut HashSet::new(), &mut out);
    out
}

/// What the header of a picture file says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Probe {
    /// The format.
    pub kind: ImageType,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Reads format and pixel size from the header of a file; `None` for the other formats.
pub fn probe_image(b: &[u8]) -> Option<Probe> {
    let probe = |kind, width, height| Some(Probe { kind, width, height });
    let be16 = |i: usize| u32::from(u16::from_be_bytes([b[i], b[i + 1]]));
    let le16 = |i: usize| u32::from(u16::from_le_bytes([b[i], b[i + 1]]));
    let be32 = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    let le32 = |i: usize| i32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);

    // PNG: signature, then the IHDR chunk
    if b.len() >= 24 && b.starts_with(b"\x89PNG") {
        return probe(ImageType::Png, be32(16), be32(20));
    }
    // GIF87a / GIF89a
    if b.len() >= 10 && b.starts_with(b"GIF") {
        return probe(ImageType::Gif, le16(6), le16(8));
    }
    if b.len() >= 26 && b.starts_with(b"BM") {
        return probe(ImageType::Bmp, le32(18).unsigned_abs(), le32(22).unsigned_abs());
    }
    // JPEG: walk the segments up to the first start-of-frame marker
    if b.len() >= 4 && b.starts_with(b"\xff\xd8") {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xff {
                return None;
            }
            let marker = b[i + 1];
            if marker == 0xd8 || marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
                i += 2;
                continue;
            }
            if (0xc0..=0xcf).contains(&marker) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
                return probe(ImageType::Jpg, be16(i + 7), be16(i + 5));
            }
            i += 2 + be16(i + 2) as usize;
        }
    }
    None
}
