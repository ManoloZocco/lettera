//! The documents in the formats of other programs.

use std::collections::HashMap;
use std::path::Path;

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
        Format::Html => Ok(page(doc(), title, home, settings).into_bytes()),
        Format::Pdf => pdf(&doc(), title, home, settings),
        Format::Word => docx::write(&doc(), &options(&doc(), title, home, settings)).map_err(|e| e.to_string()),
        Format::Odt => odt::write(&doc(), &options(&doc(), title, home, settings)).map_err(|e| e.to_string()),
    }
}

/// A page that a browser opens with nothing else: the pictures are inside it.
fn page(mut doc: Node, title: &str, home: Option<&str>, settings: &Settings) -> String {
    let pictures: HashMap<String, String> = pictures(&doc, home)
        .filter_map(|(src, data)| {
            let kind = match extension(&src).as_str() {
                "jpg" | "jpeg" => "jpeg",
                "svg" => "svg+xml",
                "png" => "png",
                "gif" => "gif",
                "webp" => "webp",
                "bmp" => "bmp",
                "avif" => "avif",
                _ => return None,
            };
            let address = format!("data:image/{kind};base64,{}", STANDARD.encode(data));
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
         <title>{name}</title>\n<style>\n{}</style>\n</head>\n<body>\n{}\n</body>\n</html>\n",
        language(settings),
        include_str!("page.css"),
        html::write(&doc),
    )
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
    let folder = home.unwrap_or_default().to_owned();
    image_sources(doc).into_iter().filter_map(move |src| {
        let path = Path::new(&folder).join(src);
        // With no folder, only a whole path leads somewhere.
        let data = path.is_absolute().then(|| lettera_disk::read_capped(&path).ok())??;
        Some((src.to_owned(), data))
    })
}

fn options(doc: &Node, title: &str, home: Option<&str>, settings: &Settings) -> ExportOptions {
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

fn pdf(doc: &Node, title: &str, home: Option<&str>, settings: &Settings) -> Result<Vec<u8>, String> {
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
        ..lettera_pdf::Options::default()
    };
    // Typst reads every format of the web, but not the bitmaps of Windows.
    let readable = |data: Vec<u8>| if data.starts_with(b"BM") { to_png(&data) } else { Some(data) };
    let resources = Resources {
        fonts: fonts::for_pages(),
        pictures: pictures(doc, home).filter_map(|(src, data)| Some((src, readable(data)?))).collect(),
    };
    lettera_pdf::write(doc, &options, &resources).map_err(|e| e.to_string())
}

/// The language of what the user writes: that of the spelling, or of the app if the spelling is off.
fn language(settings: &Settings) -> String {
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

fn to_png(data: &[u8]) -> Option<Vec<u8>> {
    let mut png = Vec::new();
    let picture = image::load_from_memory(data).ok()?;
    picture.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    Some(png)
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
