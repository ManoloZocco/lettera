//! The documents in the formats of other programs.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use lettera_config::settings::{DocxStyle, PdfLineSpacing, PdfMargins, Settings, SpellcheckLanguage};
use lettera_formats::export::{ExportImage, ExportOptions, ImageType, Language, Style, image_sources, probe_image};
use lettera_formats::{docx, html, odt};
use lettera_model::{Node, NodeType, Value};
use lettera_pdf::{Look, Resources};
use lettera_workspace::paths::extension;
use resvg::{tiny_skia, usvg};

use crate::document::Document;
use crate::{fonts, recent};

/// The kind of the node that ends a page.
pub const PAGE_BREAK: &str = "pageBreak";
/// The longest side of a drawing that becomes a picture, in pixels.
const MAX_SIDE: f32 = 4096.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Markdown,
    Html,
    Pdf,
    Word,
    Odt,
}

impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::Html => "html",
            Self::Pdf => "pdf",
            Self::Word => "docx",
            Self::Odt => "odt",
        }
    }
}

/// The file of a document. Its pictures are looked for from the folder `home`.
pub fn bytes(document: &Document, title: &str, home: Option<&str>, format: Format, settings: &Settings) -> Result<Vec<u8>, String> {
    let doc = || document.doc.to_model();
    match format {
        Format::Markdown => document.to_text().map(String::into_bytes),
        Format::Html => Ok(page(doc(), title, home, "", settings).into_bytes()),
        Format::Pdf => pdf(&doc(), title, home, settings, None),
        Format::Word => docx::write(&doc(), &options(&doc(), title, home, settings)).map_err(|e| e.to_string()),
        Format::Odt => odt::write(&doc(), &options(&doc(), title, home, settings)).map_err(|e| e.to_string()),
    }
}

/// An address with a whole picture in it, for the kinds that a browser shows.
pub fn as_address(extension: &str, data: &[u8]) -> Option<String> {
    let kind = match extension {
        "jpg" | "jpeg" => "jpeg",
        "svg" => "svg+xml",
        "ico" => "x-icon",
        kind @ ("png" | "gif" | "webp" | "bmp" | "avif") => kind,
        _ => return None,
    };
    Some(format!("data:image/{kind};base64,{}", STANDARD.encode(data)))
}

/// A page that a browser opens with nothing else: the pictures are inside it. `style` goes after the
/// style that every page has.
pub fn page(mut doc: Node, title: &str, home: Option<&str>, style: &str, settings: &Settings) -> String {
    let pictures: HashMap<String, String> = pictures(&doc, home)
        .filter(|(src, _)| !is_data(src))
        .filter_map(|(src, data)| {
            let address = as_address(&extension(&src), &data)?;
            Some((src, address))
        })
        .collect();
    embed(&mut doc, &pictures);
    let mut name = String::new();
    title.chars().for_each(|c| match c {
        '&' => name.push_str("&amp;"),
        '<' => name.push_str("&lt;"),
        c => name.push(c),
    });
    format!(
        "<!DOCTYPE html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"UTF-8\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n\
         <title>{name}</title>\n<style>\n{}{style}</style>\n</head>\n<body>\n{}\n</body>\n</html>\n",
        language(settings),
        include_str!("page.css"),
        body(doc),
    )
}

/// The inside of a page. HTML has no node for the end of a page of paper.
fn body(mut doc: Node) -> String {
    let mut page = html::Linked::new(&doc);
    let content = std::mem::take(&mut doc.content);
    let is_break = |node: &Node| matches!(&node.kind, NodeType::Other(name) if name == PAGE_BREAK);
    let parts = content.split(is_break).map(|part| {
        doc.content = part.to_vec();
        page.write(&doc)
    });
    parts.collect::<Vec<_>>().join("\n<div style=\"break-before: page;\"></div>\n")
}

fn embed(node: &mut Node, pictures: &HashMap<String, String>) {
    let picture = match node.attrs.get("src") {
        Some(Value::String(src)) if node.kind == NodeType::Image => pictures.get(src),
        _ => None,
    };
    if let Some(address) = picture {
        node.attrs.insert("src", Value::String(address.clone()));
    }
    node.content.iter_mut().for_each(|child| embed(child, pictures));
}

/// The files of the pictures of a document, by their addresses. Those of the web are not asked for:
/// who opens a document does not tell a site about it.
fn pictures(doc: &Node, home: Option<&str>) -> impl Iterator<Item = (String, Vec<u8>)> {
    let folder = home.map(PathBuf::from);
    image_sources(doc).into_iter().filter_map(move |src| {
        let data = if is_data(src) { from_address(src)? } else { lettera_disk::read_capped(&picture_path(folder.as_deref(), src)?).ok()? };
        Some((src.to_owned(), data))
    })
}

/// The file of a picture. With no folder, only a whole path leads somewhere. Not to another computer:
/// asking for a file there tells it who is reading.
pub fn picture_path(folder: Option<&Path>, src: &str) -> Option<PathBuf> {
    let to = |src: &str| {
        let path = folder.unwrap_or(Path::new("")).join(src);
        // For Windows the two bars are the same.
        let bar = |at: usize| src.as_bytes().get(at).is_some_and(|c| b"/\\".contains(c));
        let elsewhere = bar(0) && bar(1);
        (path.is_absolute() && !elsewhere).then_some(path)
    };
    let path = to(src)?;
    // Markdown writes the spaces and the accents of a name with codes; but a name can have a `%` of its own.
    if !src.contains('%') || path.exists() {
        return Some(path);
    }
    String::from_utf8(decoded(src)).ok().and_then(|src| to(&src))
}

pub fn is_data(src: &str) -> bool {
    src.get(..5).is_some_and(|start| start.eq_ignore_ascii_case("data:"))
}

/// The bytes of a picture that is all in its address.
pub fn from_address(src: &str) -> Option<Vec<u8>> {
    let (head, data) = src.split_once(',')?;
    if head.to_ascii_lowercase().ends_with(";base64") {
        return STANDARD.decode(data).ok();
    }
    Some(decoded(data))
}

/// What is written with `%` and two digits, as it was.
pub(crate) fn decoded(text: &str) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, others @ ..] = rest {
        let coded = (*first == b'%').then(|| u8::from_str_radix(std::str::from_utf8(others.get(..2)?).ok()?, 16).ok()).flatten();
        bytes.push(coded.unwrap_or(*first));
        rest = if coded.is_some() { &others[2..] } else { others };
    }
    bytes
}

pub fn options(doc: &Node, title: &str, home: Option<&str>, settings: &Settings) -> ExportOptions {
    ExportOptions {
        title: title.to_owned(),
        style: match settings.export_docx_style {
            DocxStyle::Modern => Style::Modern,
            DocxStyle::Classic => Style::Classic,
        },
        language: match settings.spellcheck_language {
            SpellcheckLanguage::Disabled => None,
            SpellcheckLanguage::It => Some(Language::It),
            SpellcheckLanguage::En => Some(Language::En),
            SpellcheckLanguage::Fr => Some(Language::Fr),
            SpellcheckLanguage::Es => Some(Language::Es),
            SpellcheckLanguage::De => Some(Language::De),
            SpellcheckLanguage::Pt => Some(Language::Pt),
        },
        variables: Some(HashMap::new()),
        images: pictures(doc, home).filter_map(|(src, data)| Some((src, embeddable(data)?))).collect(),
        created: recent::iso(recent::now()).chars().take(19).collect(),
        ..ExportOptions::default()
    }
}

/// The pages. `paper` is how wide and high they are, in points; A4 if it is not known.
pub fn pdf(doc: &Node, title: &str, home: Option<&str>, settings: &Settings, paper: Option<(f64, f64)>) -> Result<Vec<u8>, String> {
    let options = lettera_pdf::Options {
        look: Look::Classic,
        title: title.to_owned(),
        language: language(settings),
        size: settings.export_pdf_font_size_pt,
        line_height: match settings.export_pdf_line_spacing {
            PdfLineSpacing::Single => 1.,
            PdfLineSpacing::OnePointFive => 1.5,
            PdfLineSpacing::Double => 2.,
        },
        margin: 72.
            * match settings.export_pdf_margins {
                PdfMargins::Narrow => 0.7,
                PdfMargins::Normal => 1.,
                PdfMargins::Wide => 1.3,
            },
        paper: paper.unwrap_or(lettera_pdf::A4),
        ..lettera_pdf::Options::default()
    };
    to_pdf(&pages(doc, home, &options)?)
}

pub fn to_pdf(pages: &lettera_pdf::Pages) -> Result<Vec<u8>, String> {
    pages.to_pdf().map_err(|error| error.to_string())
}

/// The pages, with settings of their own.
pub fn pages(doc: &Node, home: Option<&str>, options: &lettera_pdf::Options) -> Result<lettera_pdf::Pages, String> {
    let resources = resources([doc], home, options.font.as_deref());
    lettera_pdf::lay_out(doc, options, &resources).map_err(|e| e.to_string())
}

/// The files that the pages of some documents need, with those of their fonts.
pub fn resources<'a>(docs: impl IntoIterator<Item = &'a Node>, home: Option<&str>, fonts: impl IntoIterator<Item = &'a str>) -> Resources {
    // Typst reads every format of the web, but not the bitmaps of Windows.
    let readable = |data: Vec<u8>| if data.starts_with(b"BM") { to_png(&data) } else { Some(data) };
    let pictures = docs.into_iter().flat_map(|doc| pictures(doc, home));
    Resources { fonts: fonts::for_pages(fonts), pictures: pictures.filter_map(|(src, data)| Some((src, readable(data)?))).collect() }
}

/// The language of what the user writes: that of the spelling, or of the app if the spelling is off.
pub fn language(settings: &Settings) -> String {
    match settings.spellcheck_language {
        SpellcheckLanguage::Disabled => settings.language.clone(),
        ref language => language.as_str().to_owned(),
    }
}

/// A picture that Word and Writer can read: those that they cannot become PNG.
fn embeddable(data: Vec<u8>) -> Option<ExportImage> {
    if let Some(found) = probe_image(&data) {
        return Some(ExportImage { data, kind: found.kind, width: found.width, height: found.height });
    }
    if let Some(data) = to_png(&data) {
        let found = probe_image(&data)?;
        return Some(ExportImage { data, kind: ImageType::Png, width: found.width, height: found.height });
    }
    drawing(&data)
}

pub fn to_png(data: &[u8]) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    let picture = image::load_from_memory(data).ok()?;
    picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
}

/// The extension for the file of a picture, by what is in it: what a server says can be wrong. `None` if it is not one.
pub fn picture_kind(data: &[u8]) -> Option<&'static str> {
    use image::ImageFormat::{Avif, Bmp, Gif, Ico, Jpeg, Png, Tiff, WebP};
    match image::guess_format(data) {
        Ok(Jpeg) => Some("jpg"),
        Ok(kind @ (Png | Gif | WebP | Bmp | Ico | Avif | Tiff)) => kind.extensions_str().first().copied(),
        Ok(_) => None,
        Err(_) => usvg::Tree::from_data(data, &usvg::Options::default()).is_ok().then_some("svg"),
    }
}

/// How large a picture is, in its own points.
pub fn picture_size(data: &[u8]) -> Option<(u32, u32)> {
    if let Some(found) = probe_image(data) {
        return Some((found.width, found.height));
    }
    let reader = image::ImageReader::new(std::io::Cursor::new(data)).with_guessed_format().ok()?;
    if reader.format().is_some() {
        return reader.into_dimensions().ok();
    }
    let size = usvg::Tree::from_data(data, &usvg::Options::default()).ok()?.size();
    Some((size.width().round() as u32, size.height().round() as u32))
}

/// Draws an SVG file, twice as big as it is on the page: it stays sharp on paper.
fn drawing(data: &[u8]) -> Option<ExportImage> {
    let mut options = usvg::Options::default();
    options.fontdb_mut().load_system_fonts();
    // A drawing does not bring other files of the disk in the document.
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree = usvg::Tree::from_data(data, &options).ok()?;
    let size = tree.size();
    let scale = (MAX_SIDE / size.width().max(size.height())).min(2.);
    let side = |length: f32| ((length * scale).round() as u32).max(1);
    let mut pixels = tiny_skia::Pixmap::new(side(size.width()), side(size.height()))?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixels.as_mut());
    Some(ExportImage {
        data: pixels.encode_png().ok()?,
        kind: ImageType::Png,
        width: size.width().round() as u32,
        height: size.height().round() as u32,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_not_asked_to_another_computer() {
        for src in ["//server/a.png", r"\\server\a.png", r"\/server/a.png", r"/\server\a.png"] {
            assert_eq!(picture_path(Some(Path::new("/casa")), src), None, "{src}");
        }
        assert_eq!(picture_path(None, "a.png"), None);
        assert!(picture_path(Some(&std::env::temp_dir()), "a.png").is_some());
        // The codes do not lead where the letters may not.
        assert_eq!(picture_path(Some(Path::new("/casa")), "%2F%2Faltrove/a.png"), None);
        let folder = tempfile::tempdir().unwrap();
        let name = |src: &str| picture_path(Some(folder.path()), src).unwrap().file_name().unwrap().to_owned();
        std::fs::write(folder.path().join("al 50%20.png"), "").unwrap();
        assert_eq!((name("la%20citt%C3%A0.png"), name("al 50%20.png")), ("la città.png".into(), "al 50%20.png".into()));
    }
}
