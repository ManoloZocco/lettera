//! Exporting to DOCX and ODT with the writers of `lettera-formats`. The frontend has the document and its pictures,
//! which only a web view can turn into a format that Word knows, and it saves the file: this only makes its bytes.

use lettera_formats::export::{ExportImage, ExportOptions, ImageType, Language, LineSpacing, Margins, PageNumbers, Style};
use lettera_formats::{docx, odt};
use lettera_model::Node;
use serde::Deserialize;
use std::collections::HashMap;
use tauri::ipc::{InvokeBody, Request, Response};

/// What comes before the bytes of the pictures.
#[derive(Deserialize)]
struct Export {
    format: Format,
    options: Options,
    images: Vec<Image>,
    document: Node,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
enum Format {
    Docx,
    Odt,
}

/// The `DocumentExportOptions` of the frontend, without the pictures. A choice that the writers do not know is an
/// error, not a default: the TypeScript ones may know it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Options {
    title: String,
    #[serde(default)]
    style: Style,
    #[serde(default)]
    author: String,
    language: Option<Language>,
    variables: Option<HashMap<String, String>>,
    body_font: Option<String>,
    font_size_pt: Option<f64>,
    line_spacing: Option<LineSpacing>,
    #[serde(default)]
    margins: Margins,
    page_numbers: Option<PageNumbers>,
    created: String,
}

#[derive(Deserialize)]
struct Image {
    src: String,
    #[serde(rename = "type")]
    kind: ImageType,
    width: u32,
    height: u32,
    /// How many of the bytes after the JSON are its own.
    bytes: usize,
}

/// Returns the bytes of the file. The body of the request is one line of JSON (see [`Export`]) and then the bytes of
/// the pictures, one after the other: a picture as an argument would travel as an array of numbers.
///
/// On an error the caller falls back to the TypeScript writers: the log is the only one to know.
#[tauri::command]
pub async fn export_document(request: Request<'_>) -> Result<Response, String> {
    export(request).await.inspect_err(|e| log::warn!("The Rust writer could not export: {e}"))
}

async fn export(request: Request<'_>) -> Result<Response, String> {
    let InvokeBody::Raw(body) = request.body() else {
        return Err("The document did not come as bytes".to_string());
    };
    let (format, document, options) = read_request(body)?;
    // Off the async workers, and with a panic that becomes an error like the others.
    tauri::async_runtime::spawn_blocking(move || write(format, &document, &options))
        .await
        .map_err(|e| format!("The exporter stopped: {e}"))?
        .map(Response::new)
}

fn write(format: Format, document: &Node, options: &ExportOptions) -> Result<Vec<u8>, String> {
    match format {
        Format::Docx => docx::write(document, options).map_err(|e| e.to_string()),
        Format::Odt => odt::write(document, options).map_err(|e| e.to_string()),
    }
}

fn read_request(body: &[u8]) -> Result<(Format, Node, ExportOptions), String> {
    let end = body.iter().position(|&b| b == b'\n').unwrap_or(body.len());
    let Export { format, options, images, document } =
        // The message of serde may quote the document, and this one goes to the log.
        serde_json::from_slice(&body[..end])
            .map_err(|e| format!("Invalid document: {:?} error at column {}", e.classify(), e.column()))?;
    let options = ExportOptions {
        title: options.title,
        style: options.style,
        author: options.author,
        language: options.language,
        variables: options.variables,
        body_font: options.body_font,
        font_size_pt: options.font_size_pt,
        line_spacing: options.line_spacing,
        margins: options.margins,
        page_numbers: options.page_numbers,
        images: read_images(images, body.get(end + 1..).unwrap_or_default())?,
        created: options.created,
    };
    Ok((format, document, options))
}

fn read_images(images: Vec<Image>, mut bytes: &[u8]) -> Result<HashMap<String, ExportImage>, String> {
    let mut out = HashMap::with_capacity(images.len());
    for Image { src, kind, width, height, bytes: length } in images {
        if length > bytes.len() {
            return Err("A picture is cut short".to_string());
        }
        let (data, rest) = bytes.split_at(length);
        bytes = rest;
        out.insert(src, ExportImage { data: data.to_vec(), kind, width, height });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, Value};
    use std::io::{Cursor, Read};

    /// A PNG only as far as the writers look at it.
    const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nprima\nseconda";

    fn body(format: &str, options: Value, images: Value, pictures: &[u8]) -> Vec<u8> {
        let mut all = json!({ "title": "Prova", "created": "2026-12-23T10:00:00" });
        all.as_object_mut().unwrap().extend(options.as_object().unwrap().clone());
        let document = json!({ "type": "doc", "content": [
            { "type": "paragraph", "content": [{ "type": "text", "text": "Uno\ndue" }] },
            { "type": "image", "attrs": { "src": "a.png", "alt": "Un gatto" } },
        ]});
        let line = json!({ "format": format, "options": all, "images": images, "document": document }).to_string();
        [line.as_bytes(), b"\n", pictures].concat()
    }

    fn exported(body: &[u8]) -> Result<Vec<u8>, String> {
        let (format, document, options) = read_request(body)?;
        write(format, &document, &options)
    }

    fn one_picture() -> Value {
        json!([{ "src": "a.png", "type": "png", "width": 40, "height": 20, "bytes": PICTURE.len() }])
    }

    /// The parts of a package, by name.
    fn parts(package: &[u8]) -> HashMap<String, Vec<u8>> {
        let mut zip = zip::ZipArchive::new(Cursor::new(package)).unwrap();
        (0..zip.len())
            .map(|i| {
                let mut part = zip.by_index(i).unwrap();
                let mut data = Vec::new();
                part.read_to_end(&mut data).unwrap();
                (part.name().unwrap().into_owned(), data)
            })
            .collect()
    }

    #[test]
    fn both_formats_have_the_text_and_the_picture() {
        for (format, main) in [("docx", "word/document.xml"), ("odt", "content.xml")] {
            let parts = parts(&exported(&body(format, json!({}), one_picture(), PICTURE)).unwrap());
            assert!(String::from_utf8_lossy(&parts[main]).contains("Uno"), "{format}");
            assert!(parts.values().any(|data| data == PICTURE), "{format}");
        }
    }

    #[test]
    fn the_options_reach_the_writer() {
        let options = json!({
            "style": "modern", "author": "Ada", "language": "fr", "variables": { "a": "b" }, "bodyFont": "Lora",
            "fontSizePt": 12.5, "lineSpacing": "double", "margins": "wide", "pageNumbers": "bottomRight",
        });
        let line = body("docx", options, json!([]), b"");
        let (_, _, read) = read_request(&line).unwrap();
        assert_eq!((read.title.as_str(), read.author.as_str()), ("Prova", "Ada"));
        assert_eq!((read.style, read.language), (Style::Modern, Some(Language::Fr)));
        assert_eq!(read.variables.unwrap()["a"], "b");
        assert_eq!((read.body_font.as_deref(), read.font_size_pt), (Some("Lora"), Some(12.5)));
        assert_eq!((read.line_spacing, read.margins), (Some(LineSpacing::Double), Margins::Wide));
        assert_eq!(read.page_numbers, Some(PageNumbers::BottomRight));
        assert_eq!(read.created, "2026-12-23T10:00:00");
    }

    #[test]
    fn what_is_not_known_is_an_error() {
        let failed = |body: &[u8]| exported(body).unwrap_err();
        assert!(failed(&body("rtf", json!({}), json!([]), b"")).contains("Invalid document"));
        assert!(failed(&body("docx", json!({ "margins": "huge" }), json!([]), b"")).contains("Invalid document"));
        assert_eq!(failed(&body("docx", json!({}), one_picture(), &PICTURE[1..])), "A picture is cut short");
        assert!(failed(b"").contains("Invalid document"));
    }
}
