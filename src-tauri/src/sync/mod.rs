//! Tauri bindings for the sync layer.
//!
//! All the logic lives in the `sync-core` crate, which knows nothing about
//! Tauri. This module is the thin adapter: it exposes the commands the
//! frontend invokes, and turns [`SyncEvent`]s into window events.

use std::sync::Arc;

use sync_core::network;
use sync_core::{DocumentData, DocumentMeta, Mirrored, SyncEvent, SyncObserver, SyncStatus};
use tauri::{AppHandle, Emitter};

/// Forwards sync events to every window.
///
/// Settings live in their own window, so the window that starts sync is usually
/// not the one showing the titlebar indicator — `emit` broadcasts to all.
struct WindowObserver {
    app: AppHandle,
}

impl SyncObserver for WindowObserver {
    fn on_event(&self, event: SyncEvent) {
        let _ = match event {
            SyncEvent::PeersChanged(count) => self.app.emit("sync://peers-changed", count),
            SyncEvent::StateChanged(status) => self.app.emit("sync://state-changed", status),
            SyncEvent::DocumentUpdated(meta) => self.app.emit("sync://document-updated", meta),
            SyncEvent::DocumentMoved { from, to } => {
                self.app.emit("sync://document-moved", serde_json::json!({ "from": from, "to": to }))
            }
            SyncEvent::DocumentDeleted(meta) => self.app.emit("sync://document-deleted", meta),
        };
    }
}

fn observer(app: AppHandle) -> Arc<dyn SyncObserver> {
    Arc::new(WindowObserver { app })
}

// ── Document commands ─────────────────────────────────────
//
// These and the vault file commands below are `async`: they do file I/O, and
// vault sync calls them on every save, so they run on the thread pool instead
// of blocking the main thread.

/// Create a new CRDT-synced document.
#[tauri::command(async)]
pub fn sync_create_document(title: String, content: String) -> Result<DocumentMeta, String> {
    sync_core::store::create_document(&title, &content)
}

/// Get a document's content by ID.
#[tauri::command(async)]
pub fn sync_get_document(doc_id: String) -> Result<Option<DocumentData>, String> {
    sync_core::store::get_document(&doc_id)
}

/// Update a document's content.
#[tauri::command(async)]
pub fn sync_update_content(doc_id: String, content: String) -> Result<(), String> {
    sync_core::store::update_content(&doc_id, &content)
}

/// Update a document's title.
#[tauri::command(async)]
pub fn sync_update_title(doc_id: String, title: String) -> Result<(), String> {
    sync_core::store::update_title(&doc_id, &title)
}

/// List all synced document metadata.
#[tauri::command(async)]
pub fn sync_list_documents() -> Result<Vec<DocumentMeta>, String> {
    sync_core::store::list_documents()
}

/// Delete a synced document.
#[tauri::command(async)]
pub fn sync_delete_document(doc_id: String) -> Result<(), String> {
    sync_core::store::delete_document(&doc_id)
}

// ── Vault file commands ───────────────────────────────────

/// Mirror a saved vault file into its CRDT document and push it to peers.
///
/// `key` is the file's path relative to the vault, which is what identifies it
/// across devices.
#[tauri::command(async)]
pub fn sync_upsert_file(key: String, content: String) -> Result<Option<DocumentMeta>, String> {
    sync_core::store::upsert_file(&key, &content)
}

/// Bring a vault file and its document together: `on_disk` is what the file has
/// now, and what comes back is what it has to be. Then `sync_file_written`.
/// With `create`, a file without a document makes one.
#[tauri::command(async)]
pub fn sync_mirror_file(
    key: String,
    on_disk: Option<String>,
    create: bool,
    receive: Option<bool>,
) -> Result<Option<Mirrored>, String> {
    if receive.unwrap_or_default() {
        return sync_core::store::receive_file(&key, on_disk.as_deref());
    }
    sync_core::store::mirror_file(&key, on_disk.as_deref(), create)
}

/// The file was written as `sync_mirror_file` said.
#[tauri::command(async)]
pub fn sync_file_written(id: String, heads: Vec<String>) -> Result<(), String> {
    sync_core::store::file_written(&id, &heads)
}

/// The files that are not yet where their documents are, and where they have to go.
#[tauri::command(async)]
pub fn sync_pending_moves() -> Result<Vec<(String, String)>, String> {
    sync_core::store::moves()
}

/// A file went after its document, or without `to` is not there any more.
#[tauri::command(async)]
pub fn sync_file_moved(from: String, to: Option<String>) -> Result<(), String> {
    sync_core::store::file_moved(&from, to.as_deref())
}

/// The folder where the files are. Those of another one are not the documents' own.
#[tauri::command(async)]
pub fn sync_use_vault(folder: String) -> Result<(), String> {
    sync_core::store::use_vault(&folder)
}

/// If there are documents of another vault, that would be mixed with the files of this folder.
#[tauri::command(async)]
pub fn sync_has_another_vault(folder: String) -> Result<bool, String> {
    sync_core::store::has_another_vault(&folder)
}

/// Forgets the documents of the vault on this device. The files stay.
#[tauri::command(async)]
pub fn sync_forget_vault() -> Result<(), String> {
    sync_core::store::forget_vault()
}

/// If the vault is on this computer now: the empty place of a disk that is not there is not it.
#[tauri::command(async)]
pub fn sync_vault_is_there(folder: String) -> Result<bool, String> {
    sync_core::store::vault_is_there(&folder)
}

/// Move a vault file's document to a new key, keeping its history.
#[tauri::command(async)]
pub fn sync_rename_file(from: String, to: String) -> Result<Option<DocumentMeta>, String> {
    sync_core::store::rename_file(&from, &to)
}

/// Delete the document mirroring a vault file, and tell peers.
#[tauri::command(async)]
pub fn sync_delete_file(key: String) -> Result<Option<DocumentMeta>, String> {
    sync_core::store::delete_file(&key)
}

/// Move the documents of every file in a vault folder that was moved or renamed.
#[tauri::command(async)]
pub fn sync_rename_folder(from: String, to: String) -> Result<(), String> {
    sync_core::store::rename_folder(&from, &to)
}

/// Delete the documents of every file in a vault folder, and tell peers.
#[tauri::command(async)]
pub fn sync_delete_folder(key: String) -> Result<(), String> {
    sync_core::store::delete_folder(&key)
}

/// Read the document mirroring a vault file.
#[tauri::command(async)]
pub fn sync_get_file(key: String) -> Result<Option<DocumentData>, String> {
    sync_core::store::get_file(&key)
}

/// List every document that mirrors a vault file.
#[tauri::command(async)]
pub fn sync_list_files() -> Result<Vec<DocumentMeta>, String> {
    sync_core::store::list_files()
}

/// Get the sync data directory path.
#[tauri::command]
pub fn sync_get_data_dir() -> Result<String, String> {
    Ok(sync_core::sync_dir()?.to_string_lossy().to_string())
}

// ── Network commands ──────────────────────────────────────

/// Start a new sync space. Returns the ticket to share with other devices.
#[tauri::command]
pub async fn sync_start(app: AppHandle) -> Result<String, String> {
    network::sync_start(observer(app)).await
}

/// Join an existing sync space from a ticket.
#[tauri::command]
pub async fn sync_join(app: AppHandle, space_id: String) -> Result<String, String> {
    network::sync_join(observer(app), space_id).await
}

/// Stop syncing and tear down the network.
#[tauri::command]
pub async fn sync_stop(app: AppHandle) -> Result<(), String> {
    network::sync_stop(observer(app)).await
}

/// Rotate the space key, revoking every ticket handed out so far.
#[tauri::command]
pub async fn sync_rotate_key(app: AppHandle) -> Result<String, String> {
    network::sync_rotate_key(observer(app)).await
}

/// Get the list of currently connected peers.
#[tauri::command]
pub async fn sync_peers() -> Result<Vec<network::PeerInfo>, String> {
    network::sync_peers().await
}

/// Get the current sync status.
#[tauri::command]
pub async fn sync_status() -> Result<SyncStatus, String> {
    network::sync_status().await
}
