/// Where the releases live: installers, updater manifests and the ambient
/// sounds share the code's repo.
pub(crate) const RELEASES_DOWNLOAD_URL: &str = "https://github.com/ManoloZocco/Lettera/releases/download";
pub(crate) const RELEASES_API_URL: &str = "https://api.github.com/repos/ManoloZocco/Lettera/releases";

pub mod ambient;
pub mod clipboard;
pub mod compile;
pub mod diagnostics;
pub mod export;
pub mod files;
pub mod fonts;
pub mod images;
pub mod import;
pub mod markdown;
pub mod menu;
pub mod print;
pub mod search;
pub mod settings;
pub mod text_codec;
pub mod thesaurus;
pub mod updates;

use serde::de::DeserializeOwned;
use tauri::ipc::{InvokeBody, Request};

/// The bytes of a request that carries a document: as arguments, its keys would lose their order.
fn raw_body<'a>(request: &'a Request<'_>) -> Result<&'a [u8], String> {
    match request.body() {
        InvokeBody::Raw(body) => Ok(body),
        InvokeBody::Json(_) => Err("The document did not come as bytes".to_string()),
    }
}

/// Reads JSON that holds the user's text. The message of serde may quote it, and the errors go to the log.
fn parse_private<T: DeserializeOwned>(json: &[u8]) -> Result<T, String> {
    serde_json::from_slice(json)
        .map_err(|e| format!("Invalid document: {:?} error at column {}", e.classify(), e.column()))
}

/// Runs a conversion off the async workers, and with a panic that becomes an error like the others.
async fn off_thread<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| format!("The conversion stopped: {e}"))?
}
