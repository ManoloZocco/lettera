use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

use automerge::ChangeHash;

use super::document::{is_valid_document_id, is_valid_vault_key, CrdtDocument, DocumentMeta, FileState};

/// Manages the on-disk storage of CRDT documents.
///
/// Directory structure:
/// ```text
/// <data_dir>/sync/
///   ├── documents/
///   │   ├── <doc-id>.automerge   # CRDT binary (source of truth)
///   │   └── <doc-id>.md          # materialized markdown (for compatibility)
///   └── index.json               # document metadata index
/// ```
pub struct DocumentStore {
    /// Base directory for sync data
    base_dir: PathBuf,
    /// In-memory cache of loaded documents
    documents: Arc<RwLock<HashMap<String, CrdtDocument>>>,
    /// The documents that a peer has moved, by the key where their file still
    /// is here: until the host moves it, what is saved there is theirs.
    moving: Mutex<HashMap<String, String>>,
}

impl DocumentStore {
    /// Create a new DocumentStore at the given base directory.
    pub fn new(base_dir: &Path) -> Result<Self, String> {
        let sync_dir = base_dir.join("sync").join("documents");
        fs::create_dir_all(&sync_dir)
            .map_err(|e| format!("Failed to create sync directory: {}", e))?;

        let store = Self {
            base_dir: base_dir.to_path_buf(),
            documents: Arc::new(RwLock::new(HashMap::new())),
            moving: Mutex::default(),
        };

        // Load existing documents from disk
        store.load_all()?;

        Ok(store)
    }

    /// Get the sync documents directory path.
    fn docs_dir(&self) -> PathBuf {
        self.base_dir.join("sync").join("documents")
    }

    /// Path to the .automerge file for a document.
    ///
    /// Refuses ids that are not UUIDs. `CrdtDocument::load` already rejects
    /// them, but this is the place where an id turns into a file name, so it
    /// checks too: a traversal here writes outside the sync directory.
    fn automerge_path(&self, doc_id: &str) -> Result<PathBuf, String> {
        Self::checked_path(self.docs_dir(), doc_id, "automerge")
    }

    /// Path to the materialized .md file for a document.
    fn markdown_path(&self, doc_id: &str) -> Result<PathBuf, String> {
        Self::checked_path(self.docs_dir(), doc_id, "md")
    }

    fn checked_path(dir: PathBuf, doc_id: &str, extension: &str) -> Result<PathBuf, String> {
        if !is_valid_document_id(doc_id) {
            return Err(format!("Refusing to build a path for malformed ID: {doc_id}"));
        }
        Ok(dir.join(format!("{doc_id}.{extension}")))
    }

    /// Path to the index file.
    fn index_path(&self) -> PathBuf {
        self.base_dir.join("sync").join("index.json")
    }

    /// Load all documents from disk into memory.
    fn load_all(&self) -> Result<(), String> {
        let docs_dir = self.docs_dir();
        if !docs_dir.exists() {
            return Ok(());
        }

        let mut docs = self.documents.write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        for entry in fs::read_dir(&docs_dir)
            .map_err(|e| format!("Failed to read sync directory: {}", e))?
        {
            let entry = entry.map_err(|e| format!("Failed to read entry: {}", e))?;
            let path = entry.path();

            if path.extension().and_then(|e| e.to_str()) == Some("automerge") {
                match fs::read(&path) {
                    Ok(bytes) => {
                        match CrdtDocument::load(&bytes) {
                            Ok(mut doc) => {
                                doc.file = self.load_file_state(doc.id())?;
                                docs.insert(doc.id().to_string(), doc);
                            }
                            Err(e) => {
                                log::warn!("Failed to load CRDT document {}: {}", path.display(), e);
                            }
                        }
                    }
                    Err(e) => {
                        log::warn!("Failed to read {}: {}", path.display(), e);
                    }
                }
            }
        }

        log::info!("Loaded {} CRDT documents from disk", docs.len());
        Ok(())
    }

    /// Create a new document and persist it. Returns its metadata and the
    /// snapshot that was written, ready to send to peers.
    pub fn create_document(&self, title: &str, content: &str) -> Result<(DocumentMeta, Vec<u8>), String> {
        let mut doc = CrdtDocument::new(title, content);
        let meta = doc.meta();

        // Persist to disk
        let snapshot = self.save_document_internal(&mut doc)?;

        // Add to in-memory cache
        let mut docs = self.documents.write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;
        docs.insert(doc.id().to_string(), doc);
        drop(docs);

        // Update index
        self.update_index()?;

        Ok((meta, snapshot))
    }

    /// Get a document by ID.
    pub fn get_document(&self, doc_id: &str) -> Result<Option<DocumentData>, String> {
        let docs = self.documents.read()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        Ok(docs.get(doc_id).map(|doc| DocumentData {
            id: doc.id().to_string(),
            title: doc.title(),
            path: doc.path(),
            content: doc.content(),
            meta: doc.meta(),
        }))
    }

    /// Update a document's content. Returns the new snapshot, or `None` when
    /// the content was already `new_content` and nothing was written.
    pub fn update_content(&self, doc_id: &str, new_content: &str) -> Result<Option<Vec<u8>>, String> {
        self.update_document(doc_id, |doc| doc.set_content(new_content))
    }

    /// Update a document's title. Returns the new snapshot, or `None` when the
    /// title was already `new_title` and nothing was written.
    pub fn update_title(&self, doc_id: &str, new_title: &str) -> Result<Option<Vec<u8>>, String> {
        self.update_document(doc_id, |doc| doc.set_title(new_title))
    }

    /// Applies `edit` and, only if it changed the document, persists it.
    fn update_document(
        &self,
        doc_id: &str,
        edit: impl FnOnce(&mut CrdtDocument) -> bool,
    ) -> Result<Option<Vec<u8>>, String> {
        let mut docs = self.documents.write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        let doc = docs.get_mut(doc_id)
            .ok_or_else(|| format!("Document not found: {}", doc_id))?;

        if !edit(doc) {
            return Ok(None);
        }
        let snapshot = self.save_document_internal(doc)?;
        drop(docs);
        self.update_index()?;

        Ok(Some(snapshot))
    }

    /// List all document metadata.
    pub fn list_documents(&self) -> Result<Vec<DocumentMeta>, String> {
        let docs = self.documents.read()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        let mut metas: Vec<DocumentMeta> = docs.values().map(|d| d.meta()).collect();
        metas.sort_by_key(|m| std::cmp::Reverse(m.updated_at));

        Ok(metas)
    }

    /// Delete a document.
    pub fn delete_document(&self, doc_id: &str) -> Result<bool, String> {
        // Remove from memory
        let mut docs = self.documents.write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;
        let existed = docs.remove(doc_id).is_some();
        drop(docs);

        // Remove files from disk
        let automerge_path = self.automerge_path(doc_id)?;
        let markdown_path = self.markdown_path(doc_id)?;
        self.save_file_state(doc_id, &FileState::Whole)?;

        if automerge_path.exists() {
            fs::remove_file(&automerge_path)
                .map_err(|e| format!("Failed to remove .automerge file: {}", e))?;
        }
        if markdown_path.exists() {
            fs::remove_file(&markdown_path)
                .map_err(|e| format!("Failed to remove .md file: {}", e))?;
        }

        self.update_index()?;
        Ok(existed)
    }

    // ── Vault files ─────────────────────────────────────────

    /// The id of the document mirroring `key`, if there is one.
    ///
    /// Two devices can create the same file while apart, which leaves two
    /// documents claiming one key. Rather than pick a winner and throw away
    /// somebody's text, the oldest one keeps the key (ties broken by id) so
    /// every device resolves the collision the same way.
    pub fn find_id_by_path(&self, key: &str) -> Result<Option<String>, String> {
        let docs = self
            .documents
            .read()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        let mut claimants: Vec<(i64, String)> = docs
            .values()
            .filter(|doc| doc.path().as_deref() == Some(key))
            .map(|doc| (doc.created_at(), doc.id().to_string()))
            .collect();

        claimants.sort();
        Ok(claimants.into_iter().next().map(|(_, id)| id))
    }

    /// The document of the file that is at `key` here, also when a peer has
    /// given it another key and the file has yet to follow.
    fn take_id_by_path(&self, key: &str) -> Result<Option<String>, String> {
        let id = self.find_id_by_path(key)?;
        let moving = self.moving()?.remove(key);
        Ok(id.or(moving))
    }

    /// Read the document mirroring a vault file.
    pub fn get_by_path(&self, key: &str) -> Result<Option<DocumentData>, String> {
        match self.find_id_by_path(key)? {
            Some(id) => self.get_document(&id),
            None => Ok(None),
        }
    }

    /// Create the document of a key, or replace what it has: for what is taken
    /// whole, as the settings. The files of the user go through `mirror_by_path`,
    /// which keeps what the peers wrote.
    ///
    /// Returns the metadata and the snapshot written, or `None` when the
    /// content already matched, so a save that changed nothing (a reformat, a
    /// second autosave tick) does not travel the network.
    pub fn upsert_by_path(&self, key: &str, content: &str) -> Result<Option<(DocumentMeta, Vec<u8>)>, String> {
        if !is_valid_vault_key(key) {
            return Err(format!("Refusing a malformed vault key: {key}"));
        }

        match self.find_id_by_path(key)? {
            Some(id) => {
                let mut docs = self
                    .documents
                    .write()
                    .map_err(|e| format!("Lock poisoned: {}", e))?;
                let doc = docs
                    .get_mut(&id)
                    .ok_or_else(|| format!("Document not found: {}", id))?;

                let changed = doc.set_content(content);
                if doc.file != FileState::Whole {
                    doc.file = FileState::Whole;
                    self.save_file_state(&id, &doc.file)?;
                }
                if !changed {
                    return Ok(None);
                }

                let meta = doc.meta();
                let snapshot = self.save_document_internal(doc)?;
                drop(docs);
                self.update_index()?;
                Ok(Some((meta, snapshot)))
            }
            None => {
                let mut doc = CrdtDocument::new_for_path(key, content);
                let meta = doc.meta();
                let snapshot = self.save_document_internal(&mut doc)?;

                let mut docs = self
                    .documents
                    .write()
                    .map_err(|e| format!("Lock poisoned: {}", e))?;
                docs.insert(doc.id().to_string(), doc);
                drop(docs);

                self.update_index()?;
                Ok(Some((meta, snapshot)))
            }
        }
    }

    /// Bring the document of a vault file and the file together: `on_disk` is
    /// what the file has now, `None` when it is not there.
    ///
    /// Returns what the file has to be, or `None` when there is no such file
    /// anywhere. Once it is written, `file_written` has to be told.
    pub fn mirror_by_path(&self, key: &str, on_disk: Option<&str>) -> Result<Option<Mirrored>, String> {
        if !is_valid_vault_key(key) {
            return Err(format!("Refusing a malformed vault key: {key}"));
        }
        let id = match self.find_id_by_path(key)? {
            Some(id) => {
                // The file is where the document is.
                self.moving()?.retain(|_, moving| *moving != id);
                id
            }
            None => match self.moving()?.get(key) {
                Some(id) => id.clone(),
                None => {
                    let Some(text) = on_disk else { return Ok(None) };
                    let created = self.upsert_by_path(key, text)?;
                    return Ok(created.map(|(meta, bytes)| Mirrored {
                        id: meta.id.clone(),
                        content: text.to_owned(),
                        displaced: false,
                        merged: false,
                        heads: Vec::new(),
                        change: Some(bytes),
                    }));
                }
            },
        };

        let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
        let doc = docs.get_mut(&id).ok_or_else(|| format!("Document not found: {}", id))?;
        let before = doc.file.clone();
        let changed = match on_disk {
            Some(text) => doc.take_from_file(text)?,
            None => false,
        };
        // First the document: a state that knows more than it could not be used.
        let change = if changed { Some(self.save_document_internal(doc)?) } else { None };
        if doc.file != before {
            self.save_file_state(&id, &doc.file)?;
        }
        let mirrored = Mirrored {
            content: doc.content(),
            displaced: on_disk.is_some() && doc.file == FileState::Never,
            merged: changed && doc.file != FileState::Whole,
            heads: doc.doc.get_heads().iter().map(ToString::to_string).collect(),
            change,
            id,
        };
        drop(docs);
        if changed {
            self.update_index()?;
        }
        Ok(Some(mirrored))
    }

    /// The file of a document did not follow it: there was another one at the
    /// new place, whose text is not a change to this document.
    pub fn leave_file(&self, key: &str) -> Result<(), String> {
        let Some(id) = self.take_id_by_path(key)? else { return Ok(()) };
        let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
        let Some(doc) = docs.get_mut(&id) else { return Ok(()) };
        doc.file = FileState::Never;
        self.save_file_state(&id, &doc.file)
    }

    /// The folder where the files are from now on. In another one, a file with
    /// the name of a document has a text of its own.
    pub fn use_vault(&self, folder: &str) -> Result<(), String> {
        let path = self.base_dir.join("sync").join("vault");
        let before = fs::read_to_string(&path).ok();
        if before.as_deref() == Some(folder) {
            return Ok(());
        }
        if before.is_some() {
            let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
            for doc in docs.values_mut() {
                doc.file = FileState::Never;
                self.save_file_state(doc.id(), &doc.file)?;
            }
            self.moving()?.clear();
        }
        fs::write(path, folder).map_err(|e| format!("Failed to write the folder of the files: {}", e))
    }

    /// The file of a document has what `mirror_by_path` gave with these heads.
    pub fn file_written(&self, doc_id: &str, heads: &[String]) -> Result<(), String> {
        let heads: Vec<ChangeHash> = heads
            .iter()
            .map(|head| head.parse().map_err(|_| format!("Malformed head: {head}")))
            .collect::<Result<_, _>>()?;
        let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
        // Deleted meanwhile.
        let Some(doc) = docs.get_mut(doc_id) else { return Ok(()) };
        doc.file = if doc.doc.get_heads() == heads { FileState::Whole } else { FileState::Behind(heads) };
        self.save_file_state(doc_id, &doc.file)
    }

    /// Move a document to a new key, keeping its history. Returns the
    /// metadata and the snapshot written.
    pub fn rename_path(&self, from: &str, to: &str) -> Result<Option<(DocumentMeta, Vec<u8>)>, String> {
        if !is_valid_vault_key(to) {
            return Err(format!("Refusing a malformed vault key: {to}"));
        }

        let Some(id) = self.take_id_by_path(from)? else {
            return Ok(None);
        };

        let mut docs = self
            .documents
            .write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;
        let doc = docs
            .get_mut(&id)
            .ok_or_else(|| format!("Document not found: {}", id))?;

        doc.set_path(to);
        let meta = doc.meta();
        let snapshot = self.save_document_internal(doc)?;
        drop(docs);
        self.update_index()?;

        Ok(Some((meta, snapshot)))
    }

    /// Delete the document mirroring a vault file.
    pub fn delete_by_path(&self, key: &str) -> Result<Option<DocumentMeta>, String> {
        let Some(id) = self.take_id_by_path(key)? else {
            return Ok(None);
        };

        let meta = {
            let docs = self
                .documents
                .read()
                .map_err(|e| format!("Lock poisoned: {}", e))?;
            docs.get(&id).map(|doc| doc.meta())
        };

        self.delete_document(&id)?;
        Ok(meta)
    }

    /// The keys of the documents that mirror the files of a folder, at any depth.
    pub fn keys_in(&self, folder: &str) -> Result<Vec<String>, String> {
        let docs = self
            .documents
            .read()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        let inside = |key: &String| key.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'));
        let mut keys: Vec<String> = docs.values().filter_map(|doc| doc.path()).filter(inside).collect();
        keys.sort();
        keys.dedup();
        Ok(keys)
    }

    /// Every document that mirrors a vault file, newest first.
    pub fn list_files(&self) -> Result<Vec<DocumentMeta>, String> {
        Ok(self
            .list_documents()?
            .into_iter()
            .filter(|meta| meta.path.is_some())
            .collect())
    }

    // ── Replication ─────────────────────────────────────────

    /// Export a single document as a full Automerge snapshot.
    pub fn export_document(&self, doc_id: &str) -> Result<Option<Vec<u8>>, String> {
        let mut docs = self.documents.write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        Ok(docs.get_mut(doc_id).map(|doc| doc.save()))
    }

    /// Export every document as `(id, snapshot)` pairs.
    pub fn export_all(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        let mut docs = self.documents.write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        Ok(docs
            .iter_mut()
            .map(|(id, doc)| (id.clone(), doc.save()))
            .collect())
    }

    /// Merge a snapshot received from a peer.
    ///
    /// Returns the updated metadata when the merge actually changed something,
    /// or `None` when we already had every change in the snapshot. Callers use
    /// that to avoid notifying the UI (and re-broadcasting) on no-op merges.
    ///
    /// With it comes the key the document had here, when the peer gave it
    /// another one: the host moves the file, or the old one would stay and go
    /// back to everybody as a new document. Not if another document has taken
    /// that key: then the file there is of that one.
    pub fn merge_remote(&self, bytes: &[u8]) -> Result<Option<(DocumentMeta, Option<String>)>, String> {
        let mut incoming = CrdtDocument::load(bytes)?;
        let doc_id = incoming.id().to_string();

        let mut docs = self.documents.write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        let (meta, old_path) = match docs.get_mut(&doc_id) {
            Some(local) => {
                let (old_path, old_content) = (local.path(), local.content());
                // `merge` returns the resulting heads, not the applied changes,
                // so compare heads before and after to detect a no-op. They are
                // sorted, which makes the comparison stable.
                let before = local.doc.get_heads();
                local.doc.merge(&mut incoming.doc)
                    .map_err(|e| format!("Failed to merge document {}: {}", doc_id, e))?;

                if local.doc.get_heads() == before {
                    return Ok(None);
                }
                if local.file == FileState::Whole && local.content() != old_content {
                    local.file = FileState::Behind(before);
                    // Before the document: if the app stops here, these are still its heads.
                    self.save_file_state(&doc_id, &local.file)?;
                }

                let meta = local.meta();
                self.save_document_internal(local)?;
                (meta, old_path)
            }
            None => {
                // First time we see this document.
                let meta = incoming.meta();
                incoming.file = FileState::Never;
                self.save_file_state(&doc_id, &incoming.file)?;
                self.save_document_internal(&mut incoming)?;
                docs.insert(doc_id, incoming);
                (meta, None)
            }
        };
        let moved_from = old_path.filter(|old| {
            meta.path.is_some() && !docs.values().any(|doc| doc.path().as_ref() == Some(old))
        });

        if let Some(from) = &moved_from {
            self.moving()?.insert(from.clone(), meta.id.clone());
        }

        drop(docs);
        self.update_index()?;

        Ok(Some((meta, moved_from)))
    }

    // ── Private helpers ─────────────────────────────────────

    fn moving(&self) -> Result<MutexGuard<'_, HashMap<String, String>>, String> {
        self.moving.lock().map_err(|e| format!("Lock poisoned: {}", e))
    }

    fn load_file_state(&self, doc_id: &str) -> Result<FileState, String> {
        let Ok(text) = fs::read_to_string(Self::checked_path(self.docs_dir(), doc_id, "file")?) else {
            return Ok(FileState::Whole);
        };
        // What cannot be read is as if it was never written: nothing is lost, at most there is a copy.
        let heads: Vec<ChangeHash> = text.lines().map(str::parse).collect::<Result<_, _>>().unwrap_or_default();
        Ok(if heads.is_empty() { FileState::Never } else { FileState::Behind(heads) })
    }

    /// Only a file that has not all of its document is written down.
    fn save_file_state(&self, doc_id: &str, state: &FileState) -> Result<(), String> {
        let path = Self::checked_path(self.docs_dir(), doc_id, "file")?;
        let heads = match state {
            FileState::Whole => {
                return match fs::remove_file(path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        Err(format!("Failed to remove the state of a file: {}", e))
                    }
                    _ => Ok(()),
                };
            }
            FileState::Behind(heads) => heads.as_slice(),
            FileState::Never => &[],
        };
        let lines: Vec<String> = heads.iter().map(ToString::to_string).collect();
        fs::write(path, lines.join("\n")).map_err(|e| format!("Failed to write the state of a file: {}", e))
    }

    /// Save a document to disk (both .automerge and materialized .md).
    /// Returns the snapshot it wrote.
    fn save_document_internal(&self, doc: &mut CrdtDocument) -> Result<Vec<u8>, String> {
        let doc_id = doc.id().to_string();

        // Save CRDT binary
        let bytes = doc.save();
        fs::write(self.automerge_path(&doc_id)?, &bytes)
            .map_err(|e| format!("Failed to write .automerge file: {}", e))?;

        // Materialize as markdown
        let md_content = self.materialize_markdown(doc);
        fs::write(self.markdown_path(&doc_id)?, &md_content)
            .map_err(|e| format!("Failed to write .md file: {}", e))?;

        Ok(bytes)
    }

    /// Convert a CRDT document to markdown format.
    fn materialize_markdown(&self, doc: &mut CrdtDocument) -> String {
        let title = doc.title();
        let content = doc.content();

        if title.is_empty() {
            content
        } else {
            format!("# {}\n\n{}", title, content)
        }
    }

    /// Update the index.json file with current document metadata.
    fn update_index(&self) -> Result<(), String> {
        let docs = self.documents.read()
            .map_err(|e| format!("Lock poisoned: {}", e))?;

        let metas: Vec<DocumentMeta> = docs.values().map(|d| d.meta()).collect();
        let json = serde_json::to_string_pretty(&metas)
            .map_err(|e| format!("Failed to serialize index: {}", e))?;

        // Ensure sync directory exists
        let sync_dir = self.base_dir.join("sync");
        fs::create_dir_all(&sync_dir)
            .map_err(|e| format!("Failed to create sync directory: {}", e))?;

        fs::write(self.index_path(), json)
            .map_err(|e| format!("Failed to write index: {}", e))?;

        Ok(())
    }
}

/// What a vault file has to be, after its document and what was in it came together.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Mirrored {
    pub id: String,
    pub content: String,
    /// The file has a text that never was in this document: both devices had a
    /// file with this name. It has to be kept under another one.
    pub displaced: bool,
    /// The file had something new and the document too: `content` is both.
    pub merged: bool,
    pub heads: Vec<String>,
    /// The snapshot to send, when the file had something new.
    #[serde(skip)]
    pub change: Option<Vec<u8>>,
}

/// Data returned when reading a document.
#[derive(Debug, Clone, serde::Serialize)]
pub struct DocumentData {
    pub id: String,
    pub title: String,
    /// Vault-relative key, when the document mirrors a vault file.
    pub path: Option<String>,
    pub content: String,
    pub meta: DocumentMeta,
}

#[cfg(test)]
mod tests {
    use super::*;
    use automerge::{transaction::Transactable, ROOT};
    use tempfile::tempdir;

    /// A peer controls the id inside the snapshot it sends, and that id used to
    /// land straight in a file name — `../../escaped` wrote outside the sync
    /// directory. The whole snapshot is rejected now.
    #[test]
    fn merge_remote_rejects_a_document_id_that_escapes_the_documents_dir() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        let mut doc = CrdtDocument::new("hostile", "payload");
        let _ = doc.doc.put(ROOT, "id", "../../escaped");
        let bytes = doc.save();

        let result = store.merge_remote(&bytes);

        assert!(result.is_err(), "a traversing id must not be merged");
        assert!(
            !dir.path().join("escaped.md").exists(),
            "nothing may be written outside sync/documents"
        );
        assert!(
            !dir.path().join("escaped.automerge").exists(),
            "nothing may be written outside sync/documents"
        );
    }

    /// Separators alone are enough to leave the directory, without any `..`.
    ///
    /// The error must name the malformed id: a missing subdirectory would make
    /// the write fail on its own, and that accident would hide a regression.
    #[test]
    fn merge_remote_rejects_a_document_id_holding_a_separator() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        let mut doc = CrdtDocument::new("hostile", "payload");
        let _ = doc.doc.put(ROOT, "id", "nested/evil");
        let bytes = doc.save();

        let err = store.merge_remote(&bytes).unwrap_err();
        assert!(
            err.contains("malformed ID"),
            "rejected for the wrong reason: {err}"
        );
    }

    /// The honest path must keep working: a snapshot with a real UUID merges.
    #[test]
    fn merge_remote_accepts_a_well_formed_document() {
        let source = tempdir().unwrap();
        let target = tempdir().unwrap();
        let source_store = DocumentStore::new(source.path()).unwrap();
        let target_store = DocumentStore::new(target.path()).unwrap();

        let meta = source_store.create_document("Shared", "from a peer").unwrap().0;
        let bytes = source_store.export_document(&meta.id).unwrap().unwrap();

        let merged = target_store.merge_remote(&bytes).unwrap();

        assert!(merged.is_some(), "a fresh document must merge");
        assert_eq!(merged.unwrap().0.id, meta.id);
        assert!(target
            .path()
            .join("sync")
            .join("documents")
            .join(format!("{}.md", meta.id))
            .exists());
    }

    #[test]
    fn test_create_and_get_document() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        let meta = store.create_document("Test Doc", "Hello world").unwrap().0;
        assert_eq!(meta.title, "Test Doc");

        let data = store.get_document(&meta.id).unwrap().unwrap();
        assert_eq!(data.title, "Test Doc");
        assert_eq!(data.content, "Hello world");
    }

    #[test]
    fn test_list_documents() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        store.create_document("Doc A", "Content A").unwrap();
        store.create_document("Doc B", "Content B").unwrap();

        let list = store.list_documents().unwrap();
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn test_update_content() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        let meta = store.create_document("Test", "Original").unwrap().0;
        store.update_content(&meta.id, "Updated").unwrap();

        let data = store.get_document(&meta.id).unwrap().unwrap();
        assert_eq!(data.content, "Updated");
    }

    /// Autosave sends the same text again and again; that must not record a
    /// change, rewrite the files or produce a snapshot to broadcast.
    #[test]
    fn test_update_with_unchanged_text_is_a_no_op() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        let (meta, created) = store.create_document("Same", "Text").unwrap();
        assert_eq!(store.update_content(&meta.id, "Text").unwrap(), None);
        assert_eq!(store.update_title(&meta.id, "Same").unwrap(), None);
        assert_eq!(store.export_document(&meta.id).unwrap().unwrap(), created);

        assert!(store.update_content(&meta.id, "Text!").unwrap().is_some());
    }

    #[test]
    fn test_persistence() {
        let dir = tempdir().unwrap();

        // Create a document
        let meta = {
            let store = DocumentStore::new(dir.path()).unwrap();
            store.create_document("Persistent", "Will survive restart").unwrap().0
        };

        // Create a new store (simulating app restart)
        let store2 = DocumentStore::new(dir.path()).unwrap();
        let data = store2.get_document(&meta.id).unwrap().unwrap();
        assert_eq!(data.title, "Persistent");
        assert_eq!(data.content, "Will survive restart");
    }

    #[test]
    fn test_delete_document() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        let meta = store.create_document("To Delete", "Goodbye").unwrap().0;
        assert_eq!(store.list_documents().unwrap().len(), 1);

        store.delete_document(&meta.id).unwrap();
        assert_eq!(store.list_documents().unwrap().len(), 0);
    }

    #[test]
    fn test_merge_remote_creates_missing_document() {
        let dir_a = tempdir().unwrap();
        let dir_b = tempdir().unwrap();
        let store_a = DocumentStore::new(dir_a.path()).unwrap();
        let store_b = DocumentStore::new(dir_b.path()).unwrap();

        let meta = store_a.create_document("Remote", "From A").unwrap().0;
        let snapshot = store_a.export_document(&meta.id).unwrap().unwrap();

        let merged = store_b.merge_remote(&snapshot).unwrap().unwrap().0;
        assert_eq!(merged.id, meta.id);

        let data = store_b.get_document(&meta.id).unwrap().unwrap();
        assert_eq!(data.title, "Remote");
        assert_eq!(data.content, "From A");
    }

    #[test]
    fn test_merge_remote_is_noop_when_already_current() {
        let dir_a = tempdir().unwrap();
        let dir_b = tempdir().unwrap();
        let store_a = DocumentStore::new(dir_a.path()).unwrap();
        let store_b = DocumentStore::new(dir_b.path()).unwrap();

        let meta = store_a.create_document("Doc", "Content").unwrap().0;
        let snapshot = store_a.export_document(&meta.id).unwrap().unwrap();

        assert!(store_b.merge_remote(&snapshot).unwrap().is_some());
        // Second time around there is nothing new to apply.
        assert!(store_b.merge_remote(&snapshot).unwrap().is_none());
    }

    #[test]
    fn test_merge_remote_applies_concurrent_edits() {
        let dir_a = tempdir().unwrap();
        let dir_b = tempdir().unwrap();
        let store_a = DocumentStore::new(dir_a.path()).unwrap();
        let store_b = DocumentStore::new(dir_b.path()).unwrap();

        // B starts from A's document.
        let meta = store_a.create_document("Shared", "Base").unwrap().0;
        store_b
            .merge_remote(&store_a.export_document(&meta.id).unwrap().unwrap())
            .unwrap();

        // Both sides edit independently, then exchange snapshots.
        store_a.update_content(&meta.id, "Edited by A").unwrap();
        store_b.update_title(&meta.id, "Titled by B").unwrap();

        let from_a = store_a.export_document(&meta.id).unwrap().unwrap();
        let from_b = store_b.export_document(&meta.id).unwrap().unwrap();
        store_b.merge_remote(&from_a).unwrap();
        store_a.merge_remote(&from_b).unwrap();

        // Both converge on the same state.
        let a = store_a.get_document(&meta.id).unwrap().unwrap();
        let b = store_b.get_document(&meta.id).unwrap().unwrap();
        assert_eq!(a.title, b.title);
        assert_eq!(a.content, b.content);
    }

    #[test]
    fn test_export_all_returns_every_document() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        store.create_document("One", "1").unwrap();
        store.create_document("Two", "2").unwrap();

        let exported = store.export_all().unwrap();
        assert_eq!(exported.len(), 2);
        assert!(exported.iter().all(|(_, bytes)| !bytes.is_empty()));
    }

    #[test]
    fn test_delete_reports_whether_document_existed() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        let meta = store.create_document("Doomed", "x").unwrap().0;
        assert!(store.delete_document(&meta.id).unwrap());
        assert!(!store.delete_document(&meta.id).unwrap());
    }

    #[test]
    fn test_markdown_materialization() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();

        let meta = store.create_document("My Title", "# Heading\n\nSome text").unwrap().0;

        let md_path = dir.path().join("sync").join("documents").join(format!("{}.md", meta.id));
        let md_content = fs::read_to_string(&md_path).unwrap();
        assert!(md_content.starts_with("# My Title"));
        assert!(md_content.contains("# Heading"));
    }

    #[test]
    fn a_folder_has_the_keys_of_all_its_files() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();
        for key in ["a/uno.md", "a/b/due.md", "ab/tre.md", "a.md"] {
            store.upsert_by_path(key, key).unwrap();
        }
        assert_eq!(store.keys_in("a").unwrap(), ["a/b/due.md", "a/uno.md"]);
        assert_eq!(store.keys_in("a.md").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn a_rename_on_another_device_says_where_the_file_was() {
        let (dir_a, dir_b) = (tempdir().unwrap(), tempdir().unwrap());
        let (a, b) = (DocumentStore::new(dir_a.path()).unwrap(), DocumentStore::new(dir_b.path()).unwrap());
        let send = |id: &str| b.merge_remote(&a.export_document(id).unwrap().unwrap()).unwrap().unwrap();

        let id = a.upsert_by_path("uno.md", "testo").unwrap().unwrap().0.id;
        assert_eq!(send(&id).1, None, "it was not here");
        a.upsert_by_path("uno.md", "testo nuovo").unwrap();
        assert_eq!(send(&id).1, None, "it is where it was");
        a.rename_path("uno.md", "due.md").unwrap();
        let (meta, from) = send(&id);
        assert_eq!((meta.path.as_deref(), from.as_deref()), (Some("due.md"), Some("uno.md")));

        a.rename_path("due.md", "tre.md").unwrap();
        b.upsert_by_path("tre.md", "altro").unwrap();
        b.rename_path("tre.md", "quattro.md").unwrap();
        assert_eq!(send(&id).1.as_deref(), Some("due.md"));
    }

    // ── A file and its document ─────────────────────────────

    /// Two devices with a store each, and the same file in both.
    fn two_devices(dirs: &[tempfile::TempDir; 2]) -> [DocumentStore; 2] {
        let [a, b] = [0, 1].map(|at| DocumentStore::new(dirs[at].path()).unwrap());
        let sent = a.mirror_by_path("uno.md", Some("capo\n\nmezzo\n\nfine")).unwrap().unwrap().change.unwrap();
        b.merge_remote(&sent).unwrap();
        writes(&b, "uno.md", None);
        [a, b]
    }

    /// The host writes the file, and says so.
    fn writes(store: &DocumentStore, key: &str, on_disk: Option<&str>) -> String {
        let file = store.mirror_by_path(key, on_disk).unwrap().unwrap();
        assert!(!file.displaced);
        store.file_written(&file.id, &file.heads).unwrap();
        file.content
    }

    #[test]
    fn a_save_does_not_delete_what_has_come_and_is_not_in_the_file_yet() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        let far = b.mirror_by_path("uno.md", Some("capo di B\n\nmezzo\n\nfine")).unwrap().unwrap().change.unwrap();
        a.merge_remote(&far).unwrap();

        // The user saves twice what was written over the old text; in between the app starts again.
        let first = a.mirror_by_path("uno.md", Some("capo\n\nmezzo\n\nfine di A")).unwrap().unwrap();
        assert_eq!(first.content, "capo di B\n\nmezzo\n\nfine di A");
        drop(a);
        let a = DocumentStore::new(dirs[0].path()).unwrap();
        let both = "capo di B\n\nmezzo nuovo\n\nfine di A";
        assert_eq!(writes(&a, "uno.md", Some("capo\n\nmezzo nuovo\n\nfine di A")), both);
        // From here the file has all, and a save is only what it says.
        assert_eq!(writes(&a, "uno.md", Some("capo di B")), "capo di B");
        b.merge_remote(&a.export_document(&first.id).unwrap().unwrap()).unwrap();
        assert_eq!(b.get_by_path("uno.md").unwrap().unwrap().content, "capo di B");
    }

    #[test]
    fn a_change_that_comes_while_the_file_is_written_is_not_lost() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        let sends = |text: &str| a.merge_remote(&b.mirror_by_path("uno.md", Some(text)).unwrap().unwrap().change.unwrap()).unwrap();
        sends("capo 1\n\nmezzo\n\nfine");
        let file = a.mirror_by_path("uno.md", None).unwrap().unwrap();
        sends("capo 1\n\nmezzo 2\n\nfine");
        a.file_written(&file.id, &file.heads).unwrap();
        assert_eq!(writes(&a, "uno.md", Some("capo 1\n\nmezzo\n\nfine 3")), "capo 1\n\nmezzo 2\n\nfine 3");
    }

    #[test]
    fn a_file_that_both_devices_had_is_displaced_and_not_sent_over_the_other() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = [0, 1].map(|at| DocumentStore::new(dirs[at].path()).unwrap());
        let of_a = a.mirror_by_path("uno.md", Some("di A")).unwrap().unwrap().change.unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let of_b = b.mirror_by_path("uno.md", Some("di B")).unwrap().unwrap().change.unwrap();
        a.merge_remote(&of_b).unwrap();
        b.merge_remote(&of_a).unwrap();

        // Saved again, also after the app starts again: it is still a text of its own.
        assert!(b.mirror_by_path("uno.md", Some("di B, ancora")).unwrap().unwrap().displaced);
        drop(b);
        let b = DocumentStore::new(dirs[1].path()).unwrap();
        let file = b.mirror_by_path("uno.md", Some("di B, ancora")).unwrap().unwrap();
        assert!(file.displaced && file.change.is_none());
        assert_eq!(file.content, "di A");
        b.file_written(&file.id, &file.heads).unwrap();
        assert_eq!(writes(&b, "uno.md", Some("di A e B")), "di A e B");
        assert_eq!(writes(&a, "uno.md", Some("di A")), "di A");
    }

    #[test]
    fn the_files_of_another_vault_are_not_changes_to_the_documents() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, _] = two_devices(&dirs);
        a.use_vault("/primo").unwrap();
        assert!(!a.mirror_by_path("uno.md", Some("capo")).unwrap().unwrap().displaced);
        a.use_vault("/secondo").unwrap();
        let file = a.mirror_by_path("uno.md", Some("tutt'altro")).unwrap().unwrap();
        assert!(file.displaced && file.change.is_none());
        assert_eq!(file.content, "capo");
    }

    #[test]
    fn a_save_at_the_old_place_goes_to_the_document_that_was_moved() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        a.merge_remote(&b.rename_path("uno.md", "due.md").unwrap().unwrap().1).unwrap();
        a.mirror_by_path("uno.md", Some("capo\n\nmezzo\n\nfine di A")).unwrap();
        assert_eq!(a.list_files().unwrap().len(), 1);
        assert_eq!(a.get_by_path("due.md").unwrap().unwrap().content, "capo\n\nmezzo\n\nfine di A");
        // The file has followed: another one can have the old name.
        writes(&a, "due.md", Some("capo\n\nmezzo\n\nfine di A"));
        a.mirror_by_path("uno.md", Some("un altro")).unwrap();
        assert_eq!(a.list_files().unwrap().len(), 2);
    }
}
