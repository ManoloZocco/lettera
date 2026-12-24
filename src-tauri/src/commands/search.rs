use crate::document_formats::is_text_document;
use lettera_disk::search::{self, Hit, Options};
use serde::{Deserialize, Serialize};
use std::sync::atomic::AtomicBool;
use tauri::ipc::Channel;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchHit {
    pub path: String,
    pub line: u64,
    pub snippet: String,
    pub match_start: u32,
    pub match_length: u32,
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[allow(dead_code)]
pub enum SearchEvent {
    #[serde(rename_all = "camelCase")]
    Results { hits: Vec<SearchHit> },
    #[serde(rename_all = "camelCase")]
    Done { total_hits: u64, file_count: u64 },
    #[serde(rename_all = "camelCase")]
    Error { message: String },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchOptions {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regex: bool,
}

impl From<Hit> for SearchHit {
    /// The window slices the snippet, and counts in UTF-16 units.
    fn from(hit: Hit) -> Self {
        let length = |text: &str| text.encode_utf16().count() as u32;
        SearchHit {
            snippet: format!("{}{}{}", hit.before, hit.found, hit.after),
            match_start: length(&hit.before),
            match_length: length(&hit.found),
            path: hit.path,
            line: hit.line,
        }
    }
}

#[tauri::command]
pub async fn workspace_search(
    root: String,
    query: String,
    options: SearchOptions,
    channel: Channel<SearchEvent>,
) -> Result<(), String> {
    let options = Options { case_sensitive: options.case_sensitive, whole_word: options.whole_word, regex: options.regex };
    let done = tauri::async_runtime::spawn_blocking(move || {
        let found = |hits: Vec<Hit>| {
            let _ = channel.send(SearchEvent::Results { hits: hits.into_iter().map(SearchHit::from).collect() });
        };
        let stop = AtomicBool::new(false);
        let totals = search::search(root.as_ref(), &query, options, is_text_document, &stop, found)?;
        let _ = channel.send(SearchEvent::Done { total_hits: totals.hits, file_count: totals.files });
        Ok(())
    });
    done.await.map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::sync::Mutex;
    use tauri::ipc::InvokeResponseBody;

    /// Searches `root` for `query` and returns the names of the files with a hit.
    fn files_with_hits(root: &std::path::Path, query: &str) -> Vec<String> {
        let (tx, rx) = mpsc::channel::<String>();
        let tx = Mutex::new(tx);
        let channel = Channel::new(move |body| {
            if let InvokeResponseBody::Json(json) = body {
                let _ = tx.lock().unwrap().send(json);
            }
            Ok(())
        });
        tauri::async_runtime::block_on(workspace_search(
            root.to_string_lossy().into_owned(),
            query.to_string(),
            SearchOptions {
                case_sensitive: false,
                whole_word: false,
                regex: false,
            },
            channel,
        ))
        .unwrap();

        let mut files = Vec::new();
        for json in rx.iter() {
            let event: serde_json::Value = serde_json::from_str(&json).unwrap();
            match event["type"].as_str() {
                Some("results") => {
                    for hit in event["hits"].as_array().unwrap() {
                        let path = std::path::Path::new(hit["path"].as_str().unwrap());
                        files.push(path.file_name().unwrap().to_string_lossy().into_owned());
                    }
                }
                Some("done") => break,
                _ => {}
            }
        }
        files.sort();
        files.dedup();
        files
    }

    #[test]
    fn searches_every_markdown_spelling_and_plain_text_but_not_code() {
        let dir = tempfile::tempdir().unwrap();
        let documents = ["a.md", "b.markdown", "c.mdx", "d.mdown", "e.MKD", "f.txt", "g.text"];
        for name in documents.iter().chain(&["h.py"]) {
            std::fs::write(dir.path().join(name), "una parola rara: zibaldone\n").unwrap();
        }

        assert_eq!(files_with_hits(dir.path(), "zibaldone"), documents);
    }

    // The list marks what was found by slicing the snippet, as JavaScript does.
    #[test]
    fn a_hit_counts_as_the_window_does() {
        let hit = Hit {
            path: String::new(),
            line: 1,
            before: "…città 🙂 ".to_owned(),
            found: "perché".to_owned(),
            after: String::new(),
        };
        let hit = SearchHit::from(hit);
        assert_eq!((hit.match_start, hit.match_length), (10, 6));
    }

    // A link may lead out of the folder, where nothing else in Lettera reads.
    #[cfg(unix)]
    #[test]
    fn a_link_to_a_file_is_not_searched() {
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("segreto.txt");
        std::fs::write(&secret, "password: zibaldone\n").unwrap();
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.md"), "zibaldone\n").unwrap();
        std::os::unix::fs::symlink(&secret, dir.path().join("appunti.md")).unwrap();

        assert_eq!(files_with_hits(dir.path(), "zibaldone"), ["a.md"]);
    }

    // Version history and parked copies are .md files too, but not documents.
    #[test]
    fn lettera_s_own_folder_is_not_searched() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("capitolo.md"), "zibaldone\n").unwrap();
        let versions = dir.path().join(".lettera").join("history").join("capitolo.md");
        std::fs::create_dir_all(&versions).unwrap();
        std::fs::write(versions.join("2026-10-24_120000.md"), "zibaldone\n").unwrap();

        assert_eq!(files_with_hits(dir.path(), "zibaldone"), ["capitolo.md"]);
    }
}
