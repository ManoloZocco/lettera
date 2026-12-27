//! The documents that no file has, or whose file cannot be written. There is a copy of them while they are open: they come back the next
//! time, if the app ends without asking what to do with them.

use std::path::{Path, PathBuf};

use gpui::App;
use lettera_formats::{html, markdown};

use crate::Environment;
use crate::document::Document;

const HOME: &str = "folder";

fn folder(cx: &App) -> PathBuf {
    cx.global::<Environment>().config_dir.join("recovery")
}

/// Beside a document, the folder of its pictures.
fn home_file(path: &Path) -> PathBuf {
    path.with_added_extension(HOME)
}

/// Puts some documents aside, with their titles. Gives their files, or `None` if one of them could
/// not be written.
pub fn keep(documents: &[(String, Document)], cx: &App) -> Option<Vec<PathBuf>> {
    let folder = folder(cx);
    if documents.is_empty() {
        return Some(Vec::new());
    }
    if let Err(error) = std::fs::create_dir_all(&folder) {
        crate::report::complain!("the documents without a file are lost: {error}");
        return None;
    }
    let mut files = Vec::new();
    for (title, document) in documents {
        let title: String = title.chars().filter(|c| !"/\\:*?\"<>|".contains(*c)).take(80).collect();
        let kind = if document.is_plain() { "txt" } else { "md" };
        // Other windows put theirs here too.
        let free = (0..).map(|n| folder.join(format!("{n:03} {title}.{kind}"))).find(|path| !path.exists());
        let path = free?;
        let home = document.home.as_deref().map_or(Ok(()), |home| std::fs::write(home_file(&path), home));
        match home.map_err(|e| e.to_string()).and_then(|()| document.to_utf8().write(&path.to_string_lossy())) {
            Ok(_) => files.push(path),
            Err(error) => crate::report::complain!("a document without a file is lost: {error}"),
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
    files.retain(|path| path.extension().is_none_or(|kind| kind != HOME));
    files.sort();
    let read = |path: PathBuf| {
        let name = path.file_stem()?.to_string_lossy().into_owned();
        let title = name.split_once(' ').map_or("", |(_, title)| title).to_owned();
        let mut document = Document::read(&path.to_string_lossy()).ok()?;
        document.home = std::fs::read_to_string(home_file(&path)).ok();
        Some(Kept { path, title, document })
    };
    files.into_iter().filter_map(read).collect()
}

/// Where today's app keeps the same: when this one takes its place, it finds them there.
const OF_TODAY: &str = "drafts.json";

/// Puts what today's app had aside among the others. Its file stays, with another name.
pub fn take_from_today(cx: &App) {
    let file = cx.global::<Environment>().config_dir.join(OF_TODAY);
    let Ok(text) = std::fs::read_to_string(&file) else { return };
    let drafts = match drafts(&text) {
        Ok(drafts) => drafts,
        Err(error) => return crate::report::complain!("{OF_TODAY} cannot be read: {error}"),
    };
    if keep(&drafts, cx).is_some()
        && let Err(error) = std::fs::rename(&file, file.with_added_extension("old"))
    {
        crate::report::complain!("the documents of {OF_TODAY} will come back again: {error}");
    }
}

/// The documents of a file of today's app: as its editor writes them, or as their file would be if it showed the source or the cards.
fn drafts(text: &str) -> Result<Vec<(String, Document)>, String> {
    let file: serde_json::Value = serde_json::from_str(text).map_err(|error| error.to_string())?;
    let documents = file.get("documents").and_then(|documents| documents.as_array()).ok_or("it has no documents")?;
    let read = |draft: &serde_json::Value| -> Result<(String, Document), String> {
        let text = |name: &str| draft.get(name).and_then(|value| value.as_str());
        let content = text("content").ok_or("a document has no text")?;
        let frontmatter = text("frontmatter").filter(|frontmatter| !frontmatter.is_empty());
        let is_code = text("kind") == Some("code");
        let document = if is_code && text("codeLanguage") != Some("markdown") {
            Document::plain(content)?
        } else if is_code || draft.get("isCardMode").and_then(|cards| cards.as_bool()) == Some(true) {
            let above = frontmatter.filter(|above| !content.starts_with(above)).map(|above| format!("{above}\n\n"));
            Document::parse(&(above.unwrap_or_default() + content))?
        } else {
            let model = html::to_document(content).map_err(|error| error.to_string())?;
            Document::parse(&markdown::write(&model, frontmatter).map_err(|error| error.to_string())?)?
        };
        Ok((text("title").unwrap_or_default().to_owned(), document))
    };
    // One that cannot be read does not keep the others away: it stays in the file.
    let left_out = |error: &String| crate::report::complain!("a document of {OF_TODAY} is left out: {error}");
    Ok(documents.iter().filter_map(|draft| read(draft).inspect_err(left_out).ok()).collect())
}

/// The user decided about these documents, or they were put aside again.
pub fn forget(files: Vec<PathBuf>) {
    for file in files {
        // Most have none.
        std::fs::remove_file(home_file(&file)).ok();
        if let Err(error) = std::fs::remove_file(&file) {
            crate::report::complain!("{} is still there: {error}", file.display());
        }
    }
}
