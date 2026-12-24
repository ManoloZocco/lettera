//! The documents that had no file when the system closed the app. They come back the next time.

use std::path::PathBuf;

use gpui::App;

use crate::Environment;
use crate::document::Document;

fn folder(cx: &App) -> PathBuf {
    cx.global::<Environment>().config_dir.join("recovery")
}

/// Puts some documents aside, with their titles. Gives their files, or `None` if one of them could
/// not be written.
pub fn keep(documents: &[(String, Document)], cx: &App) -> Option<Vec<PathBuf>> {
    let folder = folder(cx);
    if documents.is_empty() {
        return Some(Vec::new());
    }
    if let Err(error) = std::fs::create_dir_all(&folder) {
        eprintln!("the documents without a file are lost: {error}");
        return None;
    }
    let mut files = Vec::new();
    for (title, document) in documents {
        let title: String = title.chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).take(80).collect();
        let kind = if document.is_plain() { "txt" } else { "md" };
        // Other windows put theirs here too.
        let free = (0..).map(|n| folder.join(format!("{n:03} {title}.{kind}"))).find(|path| !path.exists());
        let path = free?;
        match document.to_utf8().write(&path.to_string_lossy()) {
            Ok(_) => files.push(path),
            Err(error) => eprintln!("a document without a file is lost: {error}"),
        }
    }
    (files.len() == documents.len()).then_some(files)
}

/// A document that was put aside.
pub struct Kept {
    pub path: PathBuf,
    pub title: String,
    pub document: Document,
}

/// What was put aside. The files stay, until [`forget`].
pub fn kept(cx: &App) -> Vec<Kept> {
    let mut files: Vec<PathBuf> =
        std::fs::read_dir(folder(cx)).into_iter().flatten().flatten().map(|f| f.path()).collect();
    files.sort();
    let read = |path: PathBuf| {
        let name = path.file_stem()?.to_string_lossy().into_owned();
        let title = name.split_once(' ').map_or("", |(_, title)| title).to_owned();
        let document = Document::read(&path.to_string_lossy()).ok()?;
        Some(Kept { path, title, document })
    };
    files.into_iter().filter_map(read).collect()
}

/// The user decided about these documents, or they were put aside again.
pub fn forget(files: Vec<PathBuf>) {
    for file in files {
        if let Err(error) = std::fs::remove_file(&file) {
            eprintln!("{} is still there: {error}", file.display());
        }
    }
}
