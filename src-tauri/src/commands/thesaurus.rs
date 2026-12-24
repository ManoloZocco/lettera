//! Synonyms for the word under the cursor. The work is in `lettera-thesaurus`;
//! here is only where the data files are.

use std::path::{Path, PathBuf};

use lettera_thesaurus::{lookup_in, Lookup};
use tauri::Manager;

/// The folder the bundle copies resources/thesaurus to. A dev build that has
/// not copied them yet reads them from the source tree.
fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let bundled = app
        .path()
        .resource_dir()
        .map_err(|e| format!("No resource folder: {e}"))?
        .join("thesaurus");
    if bundled.is_dir() || !cfg!(debug_assertions) {
        return Ok(bundled);
    }
    Ok(Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("resources")
        .join("thesaurus"))
}

/// Synonyms of `word` in `lang` ("it" or "en"). `before` is the word that
/// precedes it in the text, used to tell "il calcio" from "io calcio";
/// `adapt` puts the synonyms in the word's form.
#[tauri::command]
pub async fn thesaurus_lookup(
    app: tauri::AppHandle,
    word: String,
    lang: String,
    before: Option<String>,
    adapt: bool,
) -> Result<Lookup, String> {
    let dir = data_dir(&app)?;
    tauri::async_runtime::spawn_blocking(move || lookup_in(&dir, &word, &lang, before.as_deref(), adapt))
        .await
        .map_err(|e| format!("Thesaurus task failed: {e}"))?
}
