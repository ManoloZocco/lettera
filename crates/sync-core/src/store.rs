//! The process-wide document store, and the document operations built on it.
//!
//! Local edits made through this module are broadcast to peers; changes merged
//! from the network are applied without being sent back out.

use std::path::PathBuf;
use std::sync::{Mutex, RwLock};

use once_cell::sync::Lazy;

use crate::document::DocumentMeta;
use crate::storage::{DocumentData, DocumentStore, Mirrored};

/// Overrides the default data directory. Set once, before first use.
static DATA_DIR: Lazy<RwLock<Option<PathBuf>>> = Lazy::new(|| RwLock::new(None));

/// Global document store, initialized on first use.
static DOCUMENT_STORE: Lazy<Mutex<Option<DocumentStore>>> = Lazy::new(|| Mutex::new(None));

/// Point the store at a specific directory instead of the platform default.
///
/// The headless peer uses this to run several independent instances; the
/// desktop app leaves it alone. Must be called before any document operation,
/// since the store is built once and cached.
pub fn set_data_dir(dir: PathBuf) -> Result<(), String> {
    let mut guard = DATA_DIR
        .write()
        .map_err(|e| format!("Data dir lock poisoned: {}", e))?;
    *guard = Some(dir);
    Ok(())
}

/// The base data directory: the configured one, else the platform config dir.
pub fn data_dir() -> Result<PathBuf, String> {
    if let Ok(guard) = DATA_DIR.read() {
        if let Some(dir) = guard.as_ref() {
            return Ok(dir.clone());
        }
    }

    Ok(dirs::config_dir()
        .ok_or_else(|| "Could not determine config directory".to_string())?
        .join("lettera"))
}

/// The directory holding sync state (documents, index, endpoint key).
pub fn sync_dir() -> Result<PathBuf, String> {
    Ok(data_dir()?.join("sync"))
}

/// Get or initialize the document store.
fn get_store() -> Result<std::sync::MutexGuard<'static, Option<DocumentStore>>, String> {
    let mut guard = DOCUMENT_STORE
        .lock()
        .map_err(|e| format!("Store lock poisoned: {}", e))?;

    if guard.is_none() {
        let store = DocumentStore::new(&data_dir()?)?;
        *guard = Some(store);
    }

    Ok(guard)
}

/// Run a closure against the document store.
fn with_store<F, R>(f: F) -> Result<R, String>
where
    F: FnOnce(&DocumentStore) -> Result<R, String>,
{
    let guard = get_store()?;
    let store = guard.as_ref().ok_or("Document store not initialized")?;
    f(store)
}

// ── Replication helpers ───────────────────────────────────

/// Push a document's snapshot to peers after a *local* change.
///
/// Documents merged from the network never go through here — rebroadcasting
/// them would make every change echo around the swarm indefinitely.
fn broadcast_local(doc_id: &str, snapshot: Vec<u8>) {
    crate::network::broadcast_document(doc_id.to_string(), snapshot);
}

/// Merge a snapshot received from a peer. Returns `None` if it was a no-op,
/// and the key the document had here if the peer gave it another one.
pub fn merge_remote_document(bytes: &[u8]) -> Result<Option<(DocumentMeta, Option<String>)>, String> {
    with_store(|store| store.merge_remote(bytes))
}

/// Export every document as `(id, snapshot)` pairs, for pushing to peers.
pub fn export_all_documents() -> Result<Vec<(String, Vec<u8>)>, String> {
    with_store(|store| store.export_all())
}

/// Delete a document locally, without broadcasting the deletion back out.
///
/// Returns the metadata of what was deleted, so the host can put the matching
/// vault file in the trash; `None` when we never had that document, or when
/// another one still has that file.
pub fn delete_document_local(doc_id: &str) -> Result<Option<DocumentMeta>, String> {
    with_store(|store| {
        let meta = store
            .get_document(doc_id)?
            .map(|data| data.meta);
        store.delete_document(doc_id)?;
        let key = meta.as_ref().and_then(|meta| meta.path.clone());
        let is_taken = key.map_or(Ok(false), |key| store.find_id_by_path(&key).map(|id| id.is_some()))?;
        Ok(meta.filter(|_| !is_taken))
    })
}

// ── Document operations ───────────────────────────────────

/// Create a new CRDT-synced document.
pub fn create_document(title: &str, content: &str) -> Result<DocumentMeta, String> {
    let (meta, snapshot) = with_store(|store| store.create_document(title, content))?;
    broadcast_local(&meta.id, snapshot);
    Ok(meta)
}

/// Get a document's content by ID.
pub fn get_document(doc_id: &str) -> Result<Option<DocumentData>, String> {
    with_store(|store| store.get_document(doc_id))
}

/// Update a document's content. Unchanged content writes and sends nothing.
pub fn update_content(doc_id: &str, content: &str) -> Result<(), String> {
    if let Some(snapshot) = with_store(|store| store.update_content(doc_id, content))? {
        broadcast_local(doc_id, snapshot);
    }
    Ok(())
}

/// Update a document's title. An unchanged title writes and sends nothing.
pub fn update_title(doc_id: &str, title: &str) -> Result<(), String> {
    if let Some(snapshot) = with_store(|store| store.update_title(doc_id, title))? {
        broadcast_local(doc_id, snapshot);
    }
    Ok(())
}

/// List all synced document metadata.
pub fn list_documents() -> Result<Vec<DocumentMeta>, String> {
    with_store(|store| store.list_documents())
}

// ── Vault files ───────────────────────────────────────────

/// Mirror a saved vault file into its document, and push the change out.
///
/// This is the single door local edits come through: the autosave writes the
/// file, then calls here. Returns `None` when nothing changed, so a save that
/// only rewrote identical bytes stays off the network.
pub fn upsert_file(key: &str, content: &str) -> Result<Option<DocumentMeta>, String> {
    let Some((meta, snapshot)) = with_store(|store| store.upsert_by_path(key, content))? else {
        return Ok(None);
    };
    broadcast_local(&meta.id, snapshot);
    Ok(Some(meta))
}

/// Bring a vault file and its document together, and send what the file had of
/// new. See `DocumentStore::mirror_by_path`.
pub fn mirror_file(key: &str, on_disk: Option<&str>, create: bool) -> Result<Option<Mirrored>, String> {
    send_change(with_store(|store| store.mirror_by_path(key, on_disk, create))?)
}

/// The same for what a peer changed. See `DocumentStore::receive_by_path`.
pub fn receive_file(key: &str, on_disk: Option<&str>) -> Result<Option<Mirrored>, String> {
    send_change(with_store(|store| store.receive_by_path(key, on_disk))?)
}

fn send_change(mut mirrored: Option<Mirrored>) -> Result<Option<Mirrored>, String> {
    if let Some(Mirrored { id, change, .. }) = &mut mirrored {
        if let Some(snapshot) = change.take() {
            broadcast_local(id, snapshot);
        }
    }
    Ok(mirrored)
}

/// See `DocumentStore::use_vault`.
pub fn use_vault(folder: &str) -> Result<(), String> {
    with_store(|store| store.use_vault(folder))
}

/// See `DocumentStore::has_another_vault`.
pub fn has_another_vault(folder: &str) -> Result<bool, String> {
    with_store(|store| store.has_another_vault(folder))
}

/// See `DocumentStore::forget_vault`.
pub fn forget_vault() -> Result<(), String> {
    with_store(|store| store.forget_vault())
}

/// See `DocumentStore::vault_is_there`.
pub fn vault_is_there(folder: &str) -> Result<bool, String> {
    with_store(|store| store.vault_is_there(folder))
}

/// See `DocumentStore::moves`.
pub fn moves() -> Result<Vec<(String, String)>, String> {
    with_store(|store| store.moves())
}

/// See `DocumentStore::file_moved`.
pub fn file_moved(from: &str, to: Option<&str>) -> Result<(), String> {
    with_store(|store| store.file_moved(from, to))
}

/// The host wrote a vault file as `mirror_file` said.
pub fn file_written(doc_id: &str, heads: &[String]) -> Result<(), String> {
    with_store(|store| store.file_written(doc_id, heads))
}

/// Move a vault file's document to its new key, keeping one history.
pub fn rename_file(from: &str, to: &str) -> Result<Option<DocumentMeta>, String> {
    let moved = with_store(|store| store.rename_path(from, to))?;
    let mut first = None;
    for (meta, snapshot) in moved {
        broadcast_local(&meta.id, snapshot);
        first.get_or_insert(meta);
    }
    Ok(first)
}

/// Delete a vault file's document and tell peers about it.
pub fn delete_file(key: &str) -> Result<Option<DocumentMeta>, String> {
    let deleted = with_store(|store| store.delete_by_path(key))?;
    for meta in &deleted {
        crate::network::broadcast_delete(meta.id.clone());
    }
    Ok(deleted.into_iter().next())
}

/// Move the documents of every file in a folder, when the folder is moved or renamed.
///
/// A folder has no document of its own: without this its files would come back at the old place,
/// here at the next connection and on the other devices at once.
pub fn rename_folder(from: &str, to: &str) -> Result<(), String> {
    for key in with_store(|store| store.keys_in(from))? {
        rename_file(&key, &format!("{to}{}", &key[from.len()..]))?;
    }
    Ok(())
}

/// Delete the documents of every file in a folder, and tell peers.
pub fn delete_folder(folder: &str) -> Result<(), String> {
    for key in with_store(|store| store.keys_in(folder))? {
        delete_file(&key)?;
    }
    Ok(())
}

/// Read the document mirroring a vault file.
pub fn get_file(key: &str) -> Result<Option<DocumentData>, String> {
    with_store(|store| store.get_by_path(key))
}

/// Every document that mirrors a vault file.
pub fn list_files() -> Result<Vec<DocumentMeta>, String> {
    with_store(|store| store.list_files())
}

/// Delete a synced document and tell peers about it.
pub fn delete_document(doc_id: &str) -> Result<(), String> {
    let existed = with_store(|store| store.delete_document(doc_id))?;
    if existed {
        crate::network::broadcast_delete(doc_id.to_string());
    }
    Ok(())
}
