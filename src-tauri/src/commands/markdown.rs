//! Markdown with the reader and the writer of `lettera-formats`. They only convert: the files go through the commands
//! of `files`, so that what cannot be converted here still has the TypeScript way.

use super::{off_thread, parse_private, raw_body};
use lettera_formats::markdown;
use lettera_model::Node;
use serde::Deserialize;
use tauri::ipc::{Request, Response};

#[derive(Deserialize)]
struct Document {
    /// The raw YAML with its `---` lines, as the tab keeps it.
    frontmatter: Option<String>,
    document: Node,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct File {
    text: String,
    /// Where its relative pictures are.
    folder: String,
}

/// Returns the document of a Markdown file as the bytes of its JSON, which keeps the order of the attributes. The body
/// of the request is the JSON of a [`File`].
///
/// On an error the caller falls back to the TypeScript reader: the log is the only one to know.
#[tauri::command]
pub async fn markdown_to_document(request: Request<'_>) -> Result<Response, String> {
    open(request).await.inspect_err(|e| log::warn!("The Rust reader could not read Markdown: {e}"))
}

async fn open(request: Request<'_>) -> Result<Response, String> {
    let file: File = parse_private(raw_body(&request)?)?;
    off_thread(move || read(&file)).await.map(|json| Response::new(json.into_bytes()))
}

fn read(file: &File) -> Result<String, String> {
    markdown::read(&file.text, Some(&file.folder)).map(|doc| lettera_model::to_json(&doc)).map_err(|e| e.to_string())
}

/// Returns the text of the Markdown file as bytes. The body of the request is the JSON of a
/// [`Document`].
///
/// On an error the caller falls back to the TypeScript writer: the log is the only one to know.
#[tauri::command]
pub async fn document_to_markdown(request: Request<'_>) -> Result<Response, String> {
    convert(request).await.inspect_err(|e| log::warn!("The Rust writer could not write Markdown: {e}"))
}

async fn convert(request: Request<'_>) -> Result<Response, String> {
    let document: Document = parse_private(raw_body(&request)?)?;
    off_thread(move || write(&document)).await.map(|text| Response::new(text.into_bytes()))
}

fn write(document: &Document) -> Result<String, String> {
    markdown::write(&document.document, document.frontmatter.as_deref()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn converted(body: &str) -> Result<String, String> {
        write(&parse_private(body.as_bytes())?)
    }

    #[test]
    fn the_text_comes_after_its_frontmatter() {
        let document = r#""document":{"type":"doc","content":[{"type":"heading","attrs":{"level":2},"content":[{"type":"text","text":"Perché 😀"}]}]}"#;
        assert_eq!(converted(&format!("{{{document}}}")).unwrap(), "## Perché 😀");
        let with_yaml = format!(r#"{{"frontmatter":"---\ntitle: Uno\n---",{document}}}"#);
        assert_eq!(converted(&with_yaml).unwrap(), "---\ntitle: Uno\n---\n\n## Perché 😀");
    }

    #[test]
    fn a_file_is_read_without_its_frontmatter_and_with_its_pictures() {
        let text = "---\ntitle: Uno\n---\n\n# Perché\n\n![Lago](foto/lago.png)\n".to_string();
        let json = read(&File { text, folder: "/note".to_string() }).unwrap();
        assert!(json.contains("Perché") && !json.contains("title: Uno"), "{json}");
        assert!(json.contains("localfile://localhost/note/foto/lago.png") && json.contains(r#""foto/lago.png""#), "{json}");
    }

    #[test]
    fn a_text_nested_beyond_the_limit_is_an_error() {
        let text = format!("{}fondo", "> ".repeat(200));
        assert!(read(&File { text, folder: "/note".to_string() }).is_err());
    }

    #[test]
    fn what_cannot_be_written_whole_is_an_error() {
        // Half of an emoji has no UTF-8 form.
        let half = r#"{"document":{"type":"doc","content":[{"type":"paragraph","content":[{"type":"text","text":"segreto \ud83d"}]}]}}"#;
        let error = converted(half).unwrap_err();
        assert!(error.starts_with("Invalid document") && !error.contains("segreto"), "{error}");
        assert!(converted(r#"{"document":{"type":"doc","content":[{"type":"sconosciuto"}]}}"#).is_err());
        assert!(converted(r#"{"document":{"type":"paragraph"}}"#).is_err());
    }
}
