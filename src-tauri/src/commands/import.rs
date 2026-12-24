//! Importing RTF, ODT and DOCX files with the readers of `lettera-formats`: this reads the file, writes its
//! pictures next to it and hands the document to the editor. The file itself is never written.

use super::files::validate_path;
use lettera_disk::{pictures, read_capped};
use super::off_thread;
use lettera_formats::import::{Error, Warning};
use lettera_formats::{docx, odt, rtf};
use serde_json::{json, Value};
use std::path::Path;

/// Reads the file at `path` and returns `{"assetsFolder": …, "warnings": […], "document": …}` as the bytes of its
/// JSON: the document keeps the order of its attributes, which a `serde_json::Value` would not.
///
/// The pictures go to `assetsFolder`, next to the file; the document has only their names.
/// Two errors are for the user, `ENCRYPTED` and `FILE_TOO_LARGE`; on any other the caller falls back to the
/// TypeScript importer.
#[tauri::command]
pub async fn import_document(path: String) -> Result<tauri::ipc::Response, String> {
    off_thread(move || import(Path::new(&path)))
        .await
        // The caller tells the user nothing of a fallback: the log is the only one to know.
        .inspect_err(|e| log::warn!("The Rust reader could not import: {e}"))
        .map(|json| tauri::ipc::Response::new(json.into_bytes()))
}

fn import(path: &Path) -> Result<String, String> {
    let source = validate_path(&path.to_string_lossy())?;
    let extension = path.extension().unwrap_or_default().to_ascii_lowercase();
    let read = match extension.to_str() {
        Some("rtf") => rtf::read,
        Some("odt") => odt::read,
        Some("docx") => docx::read,
        _ => return Err("UNSUPPORTED_FORMAT".to_string()),
    };
    let imported = read(&read_capped(&source)?, "").map_err(|e| match e {
        Error::Encrypted => "ENCRYPTED".to_string(),
        other => other.to_string(),
    })?;
    let images: Vec<_> = imported.images.iter().map(|image| (image.name.as_str(), image.data.as_slice())).collect();
    // A link with the name of the folder may lead outside the folders that the user opened.
    let allowed = |folder: &Path| validate_path(&folder.to_string_lossy()).ok();
    let assets_folder =
        if images.is_empty() { String::new() } else { pictures::save(path, &images, allowed)? };
    let warnings: Vec<Value> = imported.warnings.iter().map(warning).collect();
    Ok(format!(
        r#"{{"assetsFolder":{},"warnings":{},"document":{}}}"#,
        json!(assets_folder),
        Value::Array(warnings),
        lettera_model::to_json(&imported.document),
    ))
}

/// The kind is the key of a message in the frontend (`import.lost.<kind>`).
fn warning(warning: &Warning) -> Value {
    match warning {
        Warning::Damaged => json!({ "kind": "damaged" }),
        Warning::PicturesLeftOut(n) => json!({ "kind": "pictures", "count": n }),
        Warning::NotePicturesLeftOut => json!({ "kind": "notePictures" }),
        Warning::EquationsAsText => json!({ "kind": "equations" }),
        Warning::SymbolsLeftOut(n) => json!({ "kind": "symbols", "count": n }),
        Warning::LinksRemoved(n) => json!({ "kind": "links", "count": n }),
        _ => json!({ "kind": "other" }),
    }
}

#[cfg(test)]
mod tests {
    use super::super::files::add_trusted_scope;
    use lettera_disk::MAX_FILE_BYTES;
    use super::*;
    use std::fs;

    const PNG: &str = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489\
                       0000000d49444154789c6360000002000001e221bc330000000049454e44ae426082";

    fn rtf_with_picture(comment: &str) -> String {
        // The bytes after the end of the PNG tell one picture from another.
        format!(r"{{\rtf1\ansi Prima\par {{\pict\pngblip\picw1\pich1 {PNG}{comment}}}\par}}")
    }

    fn folder() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        add_trusted_scope(dir.path().to_path_buf());
        dir
    }

    fn import_as(dir: &Path, name: &str, content: impl AsRef<[u8]>) -> Result<Value, String> {
        let path = dir.join(name);
        fs::write(&path, content).unwrap();
        import(&path).map(|json| serde_json::from_str(&json).unwrap())
    }

    /// The folder and the name of the only picture, which has to be there.
    fn picture(dir: &Path, result: &Value) -> String {
        let blocks = result["document"]["content"].as_array().unwrap();
        let src = &blocks.iter().find(|b| b["type"] == "image").unwrap()["attrs"]["src"];
        let relative = format!("{}/{}", result["assetsFolder"].as_str().unwrap(), src.as_str().unwrap());
        assert!(dir.join(&relative).is_file(), "{relative}");
        relative
    }

    #[test]
    fn the_golden_files_are_imported_with_no_loss() {
        let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join("../tests/golden");
        let dir = folder();
        for (sample, name) in [("da-rtf", "sorgente.rtf"), ("da-odt", "sorgente.odt"), ("da-docx", "sorgente.docx")] {
            let bytes = fs::read(golden.join(sample).join(name)).unwrap();
            let result = import_as(dir.path(), name, bytes).unwrap();
            assert_eq!(result["document"]["type"], "doc", "{name}");
            let text = result["document"].to_string();
            assert!(text.contains(r#""type":"table""#) && text.contains(r#""type":"heading""#), "{name}");
            assert_eq!(result["warnings"], json!([]), "{name}");
        }
    }

    #[test]
    fn pictures_go_to_a_folder_whose_name_is_safe_in_markdown() {
        let dir = folder();
        let result = import_as(dir.path(), "Perché no (1).rtf", rtf_with_picture("")).unwrap();
        assert_eq!(picture(dir.path(), &result), "Perch__no__1__assets/img001.png");
    }

    #[test]
    fn pictures_of_another_import_are_not_overwritten() {
        let dir = folder();
        import_as(dir.path(), "tesi.rtf", rtf_with_picture("")).unwrap();
        let first = fs::read(dir.path().join("tesi_assets/img001.png")).unwrap();

        // The same file again reuses its folder; another one gets its own.
        let again = import_as(dir.path(), "tesi.rtf", rtf_with_picture("")).unwrap();
        assert_eq!(picture(dir.path(), &again), "tesi_assets/img001.png");
        let other = import_as(dir.path(), "tesi.rtf", rtf_with_picture("00")).unwrap();
        assert_eq!(picture(dir.path(), &other), "tesi_assets-2/img001.png");
        assert_eq!(fs::read(dir.path().join("tesi_assets/img001.png")).unwrap(), first);
        assert_ne!(fs::read(dir.path().join("tesi_assets-2/img001.png")).unwrap(), first);
    }

    #[test]
    fn a_file_without_pictures_leaves_no_folder() {
        let dir = folder();
        import_as(dir.path(), "solo testo.rtf", r"{\rtf1\ansi Ciao\par}").unwrap();
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn the_pictures_of_a_linked_file_stay_next_to_the_link() {
        let dir = folder();
        fs::create_dir(dir.path().join("archivio")).unwrap();
        fs::write(dir.path().join("archivio/vera.rtf"), rtf_with_picture("")).unwrap();
        let link = dir.path().join("tesi.rtf");
        std::os::unix::fs::symlink(dir.path().join("archivio/vera.rtf"), &link).unwrap();
        let result: Value = serde_json::from_str(&import(&link).unwrap()).unwrap();
        assert_eq!(picture(dir.path(), &result), "tesi_assets/img001.png");
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_folder_does_not_lead_the_pictures_outside() {
        let (dir, outside) = (folder(), tempfile::tempdir().unwrap());
        std::os::unix::fs::symlink(outside.path(), dir.path().join("tesi_assets")).unwrap();
        let result = import_as(dir.path(), "tesi.rtf", rtf_with_picture("")).unwrap();
        assert_eq!(picture(dir.path(), &result), "tesi_assets-2/img001.png");
        assert_eq!(fs::read_dir(outside.path()).unwrap().count(), 0);
    }

    #[test]
    fn what_was_lost_reaches_the_frontend() {
        let dir = folder();
        let wmf = r"{\rtf1\ansi Prima\par {\pict\wmetafile8\picw1\pich1 0100}\par}";
        let result = import_as(dir.path(), "a.rtf", wmf).unwrap();
        assert_eq!(result["warnings"], json!([{ "kind": "pictures", "count": 1 }]));
    }

    #[test]
    fn errors_say_what_the_frontend_needs() {
        let dir = folder();
        let mut protected = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
        protected.resize(512, 0);
        protected.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(import_as(dir.path(), "a.docx", protected), Err("ENCRYPTED".to_string()));
        assert_eq!(import_as(dir.path(), "a.rtf", "testo"), Err("not a file in the RTF format".to_string()));
        assert_eq!(import_as(dir.path(), "a.pages", ""), Err("UNSUPPORTED_FORMAT".to_string()));

        let large = dir.path().join("grande.odt");
        fs::File::create(&large).unwrap().set_len(MAX_FILE_BYTES + 1).unwrap();
        assert_eq!(import(&large), Err("FILE_TOO_LARGE".to_string()));

        let untrusted = tempfile::tempdir().unwrap();
        assert!(import_as(untrusted.path(), "a.rtf", r"{\rtf1 a}").unwrap_err().starts_with("Security Error"));
    }
}
