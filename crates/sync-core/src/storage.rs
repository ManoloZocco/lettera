use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use automerge::ChangeHash;

use super::document::{is_valid_document_id, is_valid_vault_key, CrdtDocument, DocumentMeta, FileState};

/// Manages the on-disk storage of CRDT documents.
///
/// Directory structure:
/// ```text
/// <data_dir>/sync/
///   └── documents/
///       ├── <doc-id>.automerge   # CRDT binary (source of truth)
///       ├── <doc-id>.md          # materialized markdown (for compatibility)
///       ├── <doc-id>.file        # what the vault file has of it, if not all
///       └── <doc-id>.deleted     # what was known of it when it was deleted
/// ```
pub struct DocumentStore {
    /// Base directory for sync data
    base_dir: PathBuf,
    /// In-memory cache of loaded documents
    documents: Arc<RwLock<HashMap<String, CrdtDocument>>>,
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

    fn deleted_path(&self, doc_id: &str) -> Result<PathBuf, String> {
        Self::checked_path(self.docs_dir(), doc_id, "deleted")
    }

    fn checked_path(dir: PathBuf, doc_id: &str, extension: &str) -> Result<PathBuf, String> {
        if !is_valid_document_id(doc_id) {
            return Err(format!("Refusing to build a path for malformed ID: {doc_id}"));
        }
        Ok(dir.join(format!("{doc_id}.{extension}")))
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
                                self.load_file(&mut doc)?;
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

    /// Delete a document. What was known of it is written down, for the devices that are off now and still have it: see
    /// `still_deleted`.
    pub fn delete_document(&self, doc_id: &str) -> Result<bool, String> {
        let known = {
            let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
            docs.get_mut(doc_id).and_then(|doc| Some([doc.doc.get_heads(), doc.changes_after(&[])?]))
        };
        if let Some(known) = known {
            // The heads in the first line, then all the changes.
            let text = known.map(|hashes| hashes.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ")).join("\n");
            fs::write(self.deleted_path(doc_id)?, text).map_err(|e| format!("Failed to write what was deleted: {}", e))?;
        }
        self.remove_document(doc_id)
    }

    /// If a snapshot is of a document that was deleted here, with nothing in it that was not known then: its heads, to
    /// answer the peer that still has it. One that was changed since comes back, or its text would be lost.
    pub fn still_deleted(&self, doc_id: &str, bytes: &[u8]) -> Result<Option<Vec<String>>, String> {
        // Asked for each document that a peer sends: most were never deleted, and are not to be read again.
        if !self.deleted_path(doc_id)?.exists() {
            return Ok(None);
        }
        self.heads_if_deleted(&mut CrdtDocument::load(bytes)?)
    }

    fn heads_if_deleted(&self, doc: &mut CrdtDocument) -> Result<Option<Vec<String>>, String> {
        let Ok(text) = fs::read_to_string(self.deleted_path(doc.id())?) else { return Ok(None) };
        let known: HashSet<&str> = text.split_whitespace().collect();
        let heads: Vec<String> = doc.doc.get_heads().iter().map(ToString::to_string).collect();
        // Who knew a change knew all that came before it.
        Ok(heads.iter().all(|head| known.contains(head.as_str())).then_some(heads))
    }

    /// The heads that a document had when it was deleted here.
    pub fn deleted_heads(&self, doc_id: &str) -> Result<Vec<String>, String> {
        let text = fs::read_to_string(self.deleted_path(doc_id)?).unwrap_or_default();
        Ok(text.lines().next().unwrap_or_default().split_whitespace().map(str::to_owned).collect())
    }

    /// A peer deleted a document, that it knew up to `heads`: an older version does not say them.
    pub fn delete_for_peer(&self, doc_id: &str, heads: &[String]) -> Result<PeerDeletion, String> {
        let heads = parse_heads(heads)?;
        let vault = fs::read_to_string(self.base_dir.join("sync").join("vault")).ok();
        let meta = {
            let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
            let Some(doc) = docs.get_mut(doc_id) else { return Ok(PeerDeletion::Done(None)) };
            if !heads.is_empty() && doc.has_more_than(&heads) {
                return Ok(PeerDeletion::Unseen(doc.save()));
            }
            // Written while the app was closed, or just now: the change goes out when the file is compared.
            let key = doc.file_key.clone().or(doc.path());
            let on_disk = vault.zip(key).and_then(|(folder, key)| fs::read_to_string(Path::new(&folder).join(key)).ok());
            let had = match &doc.file {
                FileState::Behind(heads) => doc.content_at(heads),
                _ => None,
            };
            if on_disk.is_some_and(|text| text != doc.content() && Some(text) != had) {
                return Ok(PeerDeletion::FileHasMore);
            }
            doc.meta()
        };
        self.delete_document(doc_id)?;
        // The file can be of another document too.
        let is_taken = meta.path.as_ref().map_or(Ok(false), |key| self.find_id_by_path(key).map(|id| id.is_some()))?;
        Ok(PeerDeletion::Done((!is_taken).then_some(meta)))
    }

    fn remove_document(&self, doc_id: &str) -> Result<bool, String> {
        // Remove from memory
        let mut docs = self.documents.write()
            .map_err(|e| format!("Lock poisoned: {}", e))?;
        let existed = docs.remove(doc_id).is_some();
        drop(docs);

        // Remove files from disk
        let automerge_path = self.automerge_path(doc_id)?;
        let markdown_path = self.markdown_path(doc_id)?;
        self.save_file_record(doc_id, None)?;

        if automerge_path.exists() {
            fs::remove_file(&automerge_path)
                .map_err(|e| format!("Failed to remove .automerge file: {}", e))?;
        }
        if markdown_path.exists() {
            fs::remove_file(&markdown_path)
                .map_err(|e| format!("Failed to remove .md file: {}", e))?;
        }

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

    /// The documents of the file that is at `key` here: also one that a peer
    /// has given another key, and that the file has yet to follow. Empty when
    /// the file has a text that never was in them: what the user does to it is
    /// not about them.
    fn ids_of_file(&self, key: &str) -> Result<Vec<String>, String> {
        let first = self.find_id_by_path(key)?;
        let docs = self.documents.read().map_err(|e| format!("Lock poisoned: {}", e))?;
        let Some(first) = first else {
            let is_here = |doc: &&CrdtDocument| doc.file_key.as_deref() == Some(key);
            return Ok(docs.values().filter(is_here).map(|doc| doc.id.clone()).collect());
        };
        if docs.get(&first).is_some_and(|doc| doc.file == FileState::Never || doc.file_key.is_some()) {
            return Ok(Vec::new());
        }
        // Two devices can have made a document each for one file: with one left, the file would come back.
        let mut ids = vec![first];
        let others = docs.values().filter(|doc| doc.path().as_deref() == Some(key) && doc.id != ids[0]);
        let others: Vec<String> = others.map(|doc| doc.id.clone()).collect();
        ids.extend(others);
        Ok(ids)
    }

    /// Read the document mirroring a vault file.
    pub fn get_by_path(&self, key: &str) -> Result<Option<DocumentData>, String> {
        let Some(id) = self.find_id_by_path(key)? else { return Ok(None) };
        let mut data = self.get_document(&id)?;
        if let Some(data) = data.as_mut().filter(|_| key.ends_with(".json")) {
            if let Some(mended) = mended_json(&data.content) {
                data.content = mended;
            }
        }
        Ok(data)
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
                    self.save_file(doc)?;
                }
                if !changed {
                    return Ok(None);
                }

                let meta = doc.meta();
                let snapshot = self.save_document_internal(doc)?;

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

                Ok(Some((meta, snapshot)))
            }
        }
    }

    /// Bring the document of a vault file and the file together: `on_disk` is
    /// what the file has now, `None` when it is not there.
    ///
    /// Returns what the file has to be, or `None` when there is no such
    /// document: with `create`, the file makes one. Not when a change of a peer
    /// is being applied, as the document can have been deleted meanwhile. Once
    /// it is written, `file_written` has to be told.
    pub fn mirror_by_path(&self, key: &str, on_disk: Option<&str>, create: bool) -> Result<Option<Mirrored>, String> {
        self.bring_together(key, on_disk, create, false)
    }

    /// As `mirror_by_path`, when a change of a peer is to be written in the file.
    ///
    /// Only here the text of the file can give way to what came, and be
    /// `displaced`: the others that ask do not look at the answer, and nobody
    /// would keep it under another name.
    pub fn receive_by_path(&self, key: &str, on_disk: Option<&str>) -> Result<Option<Mirrored>, String> {
        self.bring_together(key, on_disk, false, true)
    }

    fn bring_together(&self, key: &str, on_disk: Option<&str>, create: bool, can_give_way: bool) -> Result<Option<Mirrored>, String> {
        if !is_valid_vault_key(key) {
            return Err(format!("Refusing a malformed vault key: {key}"));
        }
        let found = match self.find_id_by_path(key)? {
            Some(id) => Some(id),
            None => self.ids_of_file(key)?.into_iter().next(),
        };
        let (id, created) = match (found, on_disk) {
            (Some(id), _) => (id, None),
            (None, Some(text)) if create => match self.upsert_by_path(key, text)? {
                Some((meta, bytes)) => (meta.id, Some(bytes)),
                None => return Ok(None),
            },
            _ => return Ok(None),
        };

        let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
        let doc = docs.get_mut(&id).ok_or_else(|| format!("Document not found: {}", id))?;
        let state = |doc: &CrdtDocument| (doc.file.clone(), doc.file_key.clone(), doc.offered.clone(), doc.mine);
        let before = state(doc);
        if doc.path().as_deref() == Some(key) && doc.file_key.take().is_some() {
            // Its own file is still at the old place: the one here is another.
            doc.file = FileState::Never;
        }
        let changed = match on_disk {
            Some(text) => doc.take_from_file(text)? | (can_give_way && doc.give_way(text)?),
            None => false,
        };
        let (content, heads) = (doc.content(), doc.doc.get_heads());
        doc.offered = if on_disk == Some(&content) { Vec::new() } else { heads.clone() };
        // First the state: if the app stops here it knows more than the document, and the text of the
        // file goes to a copy. The other way round it would be put in the document twice.
        if state(doc) != before {
            self.save_file(doc)?;
        }
        let change = if changed { Some(self.save_document_internal(doc)?) } else { created };
        let mirrored = Mirrored {
            content,
            displaced: on_disk.is_some() && doc.file == FileState::Never,
            merged: changed && doc.file != FileState::Whole,
            heads: heads.iter().map(ToString::to_string).collect(),
            change,
            id,
        };

        Ok(Some(mirrored))
    }

    /// The files that have yet to follow their documents, and where to.
    pub fn moves(&self) -> Result<Vec<(String, String)>, String> {
        let docs = self.documents.read().map_err(|e| format!("Lock poisoned: {}", e))?;
        let mut moves: Vec<_> = docs.values().filter_map(|doc| Some((doc.file_key.clone()?, doc.path()?))).collect();
        moves.sort();
        Ok(moves)
    }

    /// The host moved a file after its document. Without `to` the file is gone,
    /// as there was another one at the new place: what will be there, or at the
    /// old one, is not of the document.
    pub fn file_moved(&self, from: &str, to: Option<&str>) -> Result<(), String> {
        let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
        for doc in docs.values_mut().filter(|doc| doc.file_key.as_deref() == Some(from)) {
            match to {
                // It can have been moved again meanwhile.
                Some(to) => doc.file_key = Some(to.to_owned()).filter(|to| doc.path().as_ref() != Some(to)),
                None => (doc.file, doc.file_key, doc.offered) = (FileState::Never, None, Vec::new()),
            }
            self.save_file(doc)?;
        }
        Ok(())
    }

    /// The folder where the files are from now on. In another one, a file with
    /// the name of a document has a text of its own.
    pub fn use_vault(&self, folder: &str) -> Result<(), String> {
        let path = self.base_dir.join("sync").join("vault");
        let before = fs::read_to_string(&path).ok();
        if before.as_deref() == Some(folder) {
            return Ok(());
        }
        // Without a folder they are of a version that did not know what the files had: that a file
        // is behind must not look like a change.
        {
            let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
            for doc in docs.values_mut() {
                (doc.file, doc.file_key, doc.offered) = (FileState::Never, None, Vec::new());
                self.save_file(doc)?;
            }
        }
        fs::write(path, folder).map_err(|e| format!("Failed to write the folder of the files: {}", e))
    }

    /// If there are documents of the files of another folder: in this one they would be mixed with its own.
    pub fn has_another_vault(&self, folder: &str) -> Result<bool, String> {
        let before = fs::read_to_string(self.base_dir.join("sync").join("vault"));
        if before.map_or(true, |before| before == folder) {
            return Ok(false);
        }
        let docs = self.documents.read().map_err(|e| format!("Lock poisoned: {}", e))?;
        Ok(docs.values().any(|doc| doc.path().is_some_and(|key| !key.starts_with(".lettera"))))
    }

    /// Forgets the documents of the vault, here only: the files stay, and so do the documents of the other devices. The
    /// settings of the app are of the device, and stay too. What was deleted is forgotten with them.
    pub fn forget_vault(&self) -> Result<(), String> {
        let ids: Vec<String> = {
            let docs = self.documents.read().map_err(|e| format!("Lock poisoned: {}", e))?;
            let is_of_the_vault = |doc: &&CrdtDocument| doc.path().is_some_and(|key| !key.starts_with(".lettera-config/"));
            docs.values().filter(is_of_the_vault).map(|doc| doc.id.clone()).collect()
        };
        for id in ids {
            self.remove_document(&id)?;
        }
        for entry in fs::read_dir(self.docs_dir()).map_err(|e| format!("Failed to read sync directory: {}", e))?.flatten() {
            if entry.path().extension().is_some_and(|extension| extension == "deleted") {
                fs::remove_file(entry.path()).map_err(|e| format!("Failed to forget what was deleted: {}", e))?;
            }
        }
        match fs::remove_file(self.base_dir.join("sync").join("vault")) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("Failed to forget the folder of the files: {}", e)),
            _ => Ok(()),
        }
    }

    /// If the folder of the files is there with what was in it. The place of a disk that is not there can stay as an
    /// empty folder: the files that were written in it are not deleted, and new ones are not to be put there.
    pub fn vault_is_there(&self, folder: &str) -> Result<bool, String> {
        let path = Path::new(folder);
        if !path.is_dir() {
            return Ok(false);
        }
        // One that cannot be read is not an empty one.
        let is_empty = fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none());
        if !is_empty || fs::read_to_string(self.base_dir.join("sync").join("vault")).ok().as_deref() != Some(folder) {
            return Ok(true);
        }
        let docs = self.documents.read().map_err(|e| format!("Lock poisoned: {}", e))?;
        // The files of the app itself can be elsewhere.
        let is_of_the_user = |doc: &CrdtDocument| doc.path().is_some_and(|key| !key.starts_with(".lettera"));
        let had_files = docs.values().any(|doc| doc.file != FileState::Never && is_of_the_user(doc));
        Ok(!had_files)
    }

    /// The file of a document has what `mirror_by_path` gave with these heads.
    pub fn file_written(&self, doc_id: &str, heads: &[String]) -> Result<(), String> {
        let heads = parse_heads(heads)?;
        let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
        // Deleted meanwhile.
        let Some(doc) = docs.get_mut(doc_id) else { return Ok(()) };
        doc.file = if doc.doc.get_heads() == heads { FileState::Whole } else { FileState::Behind(heads) };
        doc.offered.clear();
        self.save_file(doc)
    }

    /// Move the documents of a file to a new key, keeping their history.
    /// Returns the metadata and the snapshots written.
    pub fn rename_path(&self, from: &str, to: &str) -> Result<Vec<(DocumentMeta, Vec<u8>)>, String> {
        if !is_valid_vault_key(to) {
            return Err(format!("Refusing a malformed vault key: {to}"));
        }
        if from == to {
            return Ok(Vec::new());
        }
        let ids = self.ids_of_file(from)?;
        let mut moved = Vec::new();
        let mut docs = self.documents.write().map_err(|e| format!("Lock poisoned: {}", e))?;
        for id in ids {
            let Some(doc) = docs.get_mut(&id) else { continue };
            doc.set_path(to);
            if doc.file_key.take().is_some() {
                self.save_file(doc)?;
            }
            moved.push((doc.meta(), self.save_document_internal(doc)?));
        }

        Ok(moved)
    }

    /// Delete the documents mirroring a vault file.
    pub fn delete_by_path(&self, key: &str) -> Result<Vec<DocumentMeta>, String> {
        let ids = self.ids_of_file(key)?;
        let mut metas = Vec::new();
        for id in ids {
            metas.extend(self.get_document(&id)?.map(|doc| doc.meta));
            self.delete_document(&id)?;
        }
        Ok(metas)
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

        // If another document has the key that this one had.
        let had = docs.get(&doc_id).and_then(CrdtDocument::path);
        let is_taken = docs.values().any(|doc| doc.id != doc_id && had.is_some() && doc.path() == had);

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
                let is_behind = local.file == FileState::Whole && local.content() != old_content;
                if is_behind {
                    local.file = FileState::Behind(before);
                }
                let has_moved = old_path.is_some() && old_path != local.path();
                if has_moved {
                    if is_taken {
                        // The file there is of the other one.
                        (local.file, local.file_key) = (FileState::Never, None);
                    } else {
                        // It can have been moved already, and not be there yet.
                        let at = local.file_key.take().or(old_path.clone());
                        local.file_key = at.filter(|at| local.path().as_ref() != Some(at));
                    }
                }
                if is_behind || has_moved {
                    // Before the document: if the app stops here, these are still its heads.
                    self.save_file(local)?;
                }

                let meta = local.meta();
                self.save_document_internal(local)?;
                (meta, old_path)
            }
            None => {
                if self.heads_if_deleted(&mut incoming)?.is_some() {
                    return Ok(None);
                }
                // First time we see this document, or it was changed elsewhere after it was deleted here.
                let meta = incoming.meta();
                incoming.file = FileState::Never;
                self.save_file(&incoming)?;
                self.save_document_internal(&mut incoming)?;
                let _ = fs::remove_file(self.deleted_path(&doc_id)?);
                docs.insert(doc_id, incoming);
                (meta, None)
            }
        };
        let moved_from = old_path.filter(|old| meta.path.as_ref().is_some_and(|path| path != old) && !is_taken);


        Ok(Some((meta, moved_from)))
    }

    // ── Private helpers ─────────────────────────────────────

    fn load_file(&self, doc: &mut CrdtDocument) -> Result<(), String> {
        let Ok(text) = fs::read_to_string(Self::checked_path(self.docs_dir(), doc.id(), "file")?) else {
            return Ok(());
        };
        // What cannot be read is as if it was never written: nothing is lost, at most there is a copy.
        let record: FileRecord = serde_json::from_str(&text).unwrap_or_default();
        let parse = |heads: &[String]| heads.iter().map(|head| head.parse().ok()).collect::<Option<Vec<ChangeHash>>>();
        doc.file = match &record.heads {
            None if record.whole => FileState::Whole,
            None => FileState::Never,
            Some(heads) => parse(heads).filter(|heads| !heads.is_empty()).map_or(FileState::Never, FileState::Behind),
        };
        doc.offered = parse(&record.offered).unwrap_or_default();
        doc.file_key = record.key;
        doc.mine = record.mine.and_then(|hash| hash.parse().ok());
        Ok(())
    }

    fn save_file(&self, doc: &CrdtDocument) -> Result<(), String> {
        let words = |heads: &[ChangeHash]| heads.iter().map(ToString::to_string).collect::<Vec<_>>();
        let record = FileRecord {
            whole: doc.file == FileState::Whole,
            heads: match &doc.file {
                FileState::Behind(heads) => Some(words(heads)),
                _ => None,
            },
            key: doc.file_key.clone(),
            offered: words(&doc.offered),
            mine: doc.mine.as_ref().map(ToString::to_string),
        };
        let is_plain = record.whole && record.key.is_none() && record.offered.is_empty() && record.mine.is_none();
        self.save_file_record(doc.id(), (!is_plain).then_some(record))
    }

    /// A file that has all of its document, at its place, has nothing written down.
    fn save_file_record(&self, doc_id: &str, record: Option<FileRecord>) -> Result<(), String> {
        let path = Self::checked_path(self.docs_dir(), doc_id, "file")?;
        let Some(record) = record else {
            return match fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                    Err(format!("Failed to remove the state of a file: {}", e))
                }
                _ => Ok(()),
            };
        };
        let text = serde_json::to_string(&record).map_err(|e| format!("Failed to serialize the state of a file: {}", e))?;
        fs::write(path, text).map_err(|e| format!("Failed to write the state of a file: {}", e))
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
}

/// JSON whose last value was changed on two devices has two last lines, without a comma after the first. `None` if there
/// is nothing to mend, or no way to.
fn mended_json(text: &str) -> Option<String> {
    let is_json = |text: &str| serde_json::from_str::<serde_json::Value>(text).is_ok();
    if text.is_empty() || is_json(text) {
        return None;
    }
    let mut mended = String::with_capacity(text.len() + 4);
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        mended.push_str(line);
        let next = lines.peek().map_or("", |next| next.trim_start());
        let is_open = line.trim_end().ends_with([',', '{', '[', ':']);
        if !is_open && !next.is_empty() && !next.starts_with(['}', ']']) {
            mended.push(',');
        }
        if lines.peek().is_some() {
            mended.push('\n');
        }
    }
    is_json(&mended).then_some(mended)
}

fn parse_heads(heads: &[String]) -> Result<Vec<ChangeHash>, String> {
    heads.iter().map(|head| head.parse().map_err(|_| format!("Malformed head: {head}"))).collect()
}

/// What came of a deletion of a peer.
#[derive(Debug)]
pub enum PeerDeletion {
    /// The document is not here any more. Its file has to go too, if there is one and it is not of another document.
    Done(Option<DocumentMeta>),
    /// It has something that the peer had not seen, and stays: this is the snapshot to send.
    Unseen(Vec<u8>),
    /// Its file has something that is not in the document yet, and both stay.
    FileHasMore,
}

/// What is written down of a file: see `FileState`, and the fields of `CrdtDocument`.
#[derive(Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct FileRecord {
    whole: bool,
    heads: Option<Vec<String>>,
    key: Option<String>,
    offered: Vec<String>,
    mine: Option<String>,
}

/// What a vault file has to be, after its document and what was in it came together.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Mirrored {
    pub id: String,
    pub content: String,
    /// The file has a text that is not in this document: both devices had a
    /// file with this name, or wrote the same paragraph again. It has to be
    /// kept under another one.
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
        a.use_vault("/primo").unwrap();
        b.use_vault("/primo").unwrap();
        let sent = a.mirror_by_path("uno.md", Some("capo\n\nmezzo\n\nfine"), true).unwrap().unwrap().change.unwrap();
        b.merge_remote(&sent).unwrap();
        writes(&b, "uno.md", None);
        [a, b]
    }

    /// The host writes the file, and says so.
    fn writes(store: &DocumentStore, key: &str, on_disk: Option<&str>) -> String {
        let file = store.mirror_by_path(key, on_disk, true).unwrap().unwrap();
        assert!(!file.displaced);
        store.file_written(&file.id, &file.heads).unwrap();
        file.content
    }

    #[test]
    fn a_save_does_not_delete_what_has_come_and_is_not_in_the_file_yet() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        let far = b.mirror_by_path("uno.md", Some("capo di B\n\nmezzo\n\nfine"), true).unwrap().unwrap().change.unwrap();
        a.merge_remote(&far).unwrap();

        // The user saves twice what was written over the old text; in between the app starts again.
        let first = a.mirror_by_path("uno.md", Some("capo\n\nmezzo\n\nfine di A"), true).unwrap().unwrap();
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
        let sends = |text: &str| a.merge_remote(&b.mirror_by_path("uno.md", Some(text), true).unwrap().unwrap().change.unwrap()).unwrap();
        sends("capo 1\n\nmezzo\n\nfine");
        let file = a.mirror_by_path("uno.md", None, true).unwrap().unwrap();
        sends("capo 1\n\nmezzo 2\n\nfine");
        a.file_written(&file.id, &file.heads).unwrap();
        assert_eq!(writes(&a, "uno.md", Some("capo 1\n\nmezzo\n\nfine 3")), "capo 1\n\nmezzo 2\n\nfine 3");
    }

    #[test]
    fn a_file_that_both_devices_had_is_displaced_and_not_sent_over_the_other() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = [0, 1].map(|at| DocumentStore::new(dirs[at].path()).unwrap());
        let of_a = a.mirror_by_path("uno.md", Some("di A"), true).unwrap().unwrap().change.unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let of_b = b.mirror_by_path("uno.md", Some("di B"), true).unwrap().unwrap().change.unwrap();
        a.merge_remote(&of_b).unwrap();
        b.merge_remote(&of_a).unwrap();

        // Saved again, also after the app starts again: it is still a text of its own.
        assert!(b.mirror_by_path("uno.md", Some("di B, ancora"), true).unwrap().unwrap().displaced);
        drop(b);
        let b = DocumentStore::new(dirs[1].path()).unwrap();
        let file = b.mirror_by_path("uno.md", Some("di B, ancora"), true).unwrap().unwrap();
        assert!(file.displaced && file.change.is_none());
        assert_eq!(file.content, "di A");
        b.file_written(&file.id, &file.heads).unwrap();
        assert_eq!(writes(&b, "uno.md", Some("di A e B")), "di A e B");
        assert_eq!(writes(&a, "uno.md", Some("di A")), "di A");
    }

    /// A device whose file has a text: what there is to send, and what the host is told when a change has come.
    fn saves(store: &DocumentStore, text: &str) -> Vec<u8> {
        store.mirror_by_path("uno.md", Some(text), true).unwrap().unwrap().change.unwrap()
    }

    fn receives(store: &DocumentStore, on_disk: &str) -> Mirrored {
        store.receive_by_path("uno.md", Some(on_disk)).unwrap().unwrap()
    }

    #[test]
    fn a_paragraph_that_two_devices_wrote_again_is_kept_apart_by_one_of_them() {
        let of_a = "capo\n\nUna frase tutta di A.\n\nfine";
        let of_b = "capo\n\nQui invece ha scritto B.\n\nfine, dopo";
        // Which one gives way depends on the changes, that are not the same each time.
        for _ in 0..8 {
            let dirs = [tempdir().unwrap(), tempdir().unwrap()];
            let [a, b] = two_devices(&dirs);
            let (from_a, from_b) = (saves(&a, of_a), saves(&b, of_b));
            // They were changed while apart, and the apps started again.
            drop((a, b));
            let [a, b] = [0, 1].map(|at| DocumentStore::new(dirs[at].path()).unwrap());
            a.merge_remote(&from_b).unwrap();
            b.merge_remote(&from_a).unwrap();
            let (at_a, at_b) = (receives(&a, of_a), receives(&b, of_b));
            assert!(at_a.displaced != at_b.displaced, "one of them, and only one");

            let (loser, winner, on_disk, its_dir, stays) = if at_a.displaced { (a, b, of_a, 0, of_b) } else { (b, a, of_b, 1, of_a) };
            let file = if at_a.displaced { at_a } else { at_b };
            // The rest of what it wrote is still there.
            let whole = if stays == of_b { of_b.to_owned() } else { of_a.replace("fine", "fine, dopo") };
            assert_eq!(file.content, whole);
            winner.merge_remote(&file.change.clone().unwrap()).unwrap();
            let there = receives(&winner, stays);
            assert_eq!((there.content.as_str(), there.displaced), (whole.as_str(), false));

            // The app stops before the copy is made: it is asked again, also by a save.
            drop(loser);
            let loser = DocumentStore::new(dirs[its_dir].path()).unwrap();
            assert!(loser.mirror_by_path("uno.md", Some(on_disk), true).unwrap().unwrap().displaced);
            let file = receives(&loser, on_disk);
            assert!(file.displaced && file.change.is_none() && file.content == whole);
            loser.file_written(&file.id, &file.heads).unwrap();
            assert_eq!(writes(&loser, "uno.md", Some(&whole)), whole);
        }
    }

    #[test]
    fn a_device_that_wrote_nothing_makes_no_copy() {
        for _ in 0..8 {
            let dirs = [tempdir().unwrap(), tempdir().unwrap()];
            let third = tempdir().unwrap();
            let [a, b] = two_devices(&dirs);
            let c = DocumentStore::new(third.path()).unwrap();
            c.use_vault("/primo").unwrap();
            let (_, start) = b.export_all().unwrap().remove(0);
            c.merge_remote(&start).unwrap();
            writes(&c, "uno.md", None);

            let of_a = "capo\n\nUna frase tutta di A.\n\nfine";
            let (from_a, from_b) = (saves(&a, of_a), saves(&b, "capo\n\nQui invece ha scritto B.\n\nfine"));
            c.merge_remote(&from_a).unwrap();
            writes(&c, "uno.md", None);
            c.merge_remote(&from_b).unwrap();
            let file = receives(&c, of_a);
            assert!(!file.displaced && file.change.is_none());
            assert!(file.content.contains("tutta di A") && file.content.contains("ha scritto B"));
        }
    }

    #[test]
    fn a_word_corrected_in_a_paragraph_that_another_device_wrote_again_is_kept_apart() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        let start = "capo\n\nIl cane dorme sotto il portico.\n\nfine";
        b.merge_remote(&saves(&a, start)).unwrap();
        writes(&b, "uno.md", None);
        let (corrected, again) = (start.replace("cane", "cane nero"), "capo\n\nNon si vedeva nessuno.\n\nfine");
        let (from_a, from_b) = (saves(&a, &corrected), saves(&b, again));
        a.merge_remote(&from_b).unwrap();
        b.merge_remote(&from_a).unwrap();
        // Renamed before the change is written: nobody keeps a copy there.
        let file = a.mirror_by_path("uno.md", Some(&corrected), false).unwrap().unwrap();
        assert!(!file.displaced && file.change.is_none());
        let (at_a, at_b) = (receives(&a, &corrected), receives(&b, again));
        assert!(at_a.displaced && !at_b.displaced);
        assert_eq!(at_a.content, again);
        b.merge_remote(&at_a.change.unwrap()).unwrap();
        assert_eq!(receives(&b, again).content, again);
    }

    #[test]
    fn the_same_paragraph_corrected_in_two_places_needs_no_copy() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        let start = "Il cane dorme sotto il portico.";
        b.merge_remote(&saves(&a, start)).unwrap();
        writes(&b, "uno.md", None);
        let (one, two) = ("Il cane nero dorme sotto il portico.", "Il cane dorme sotto il portico di pietra.");
        let (_, from_b) = (saves(&a, one), saves(&b, two));
        a.merge_remote(&from_b).unwrap();
        let file = receives(&a, one);
        assert!(!file.displaced && file.change.is_none());
        assert_eq!(file.content, "Il cane nero dorme sotto il portico di pietra.");
    }

    #[test]
    fn the_files_of_another_vault_are_not_changes_to_the_documents() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, _] = two_devices(&dirs);
        a.use_vault("/primo").unwrap();
        assert!(!a.mirror_by_path("uno.md", Some("capo"), true).unwrap().unwrap().displaced);
        a.use_vault("/secondo").unwrap();
        let file = a.mirror_by_path("uno.md", Some("tutt'altro"), true).unwrap().unwrap();
        assert!(file.displaced && file.change.is_none());
        assert_eq!(file.content, "capo");
    }

    #[test]
    fn a_save_at_the_old_place_goes_to_the_document_that_was_moved() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        a.merge_remote(&b.rename_path("uno.md", "due.md").unwrap()[0].1).unwrap();
        a.mirror_by_path("uno.md", Some("capo\n\nmezzo\n\nfine di A"), true).unwrap();
        assert_eq!(a.list_files().unwrap().len(), 1);
        assert_eq!(a.get_by_path("due.md").unwrap().unwrap().content, "capo\n\nmezzo\n\nfine di A");
        // The file has followed: another one can have the old name.
        writes(&a, "due.md", Some("capo\n\nmezzo\n\nfine di A"));
        a.mirror_by_path("uno.md", Some("un altro"), true).unwrap();
        assert_eq!(a.list_files().unwrap().len(), 2);
    }

    #[test]
    fn a_file_that_has_not_followed_its_document_is_known_after_a_restart() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        a.merge_remote(&b.rename_path("uno.md", "due.md").unwrap()[0].1).unwrap();
        a.merge_remote(&b.rename_path("due.md", "tre.md").unwrap()[0].1).unwrap();
        drop(a);
        let a = DocumentStore::new(dirs[0].path()).unwrap();
        assert_eq!(a.moves().unwrap(), [("uno.md".to_owned(), "tre.md".to_owned())]);
        // There is another file at the new place: it is not a change to this document.
        let file = a.mirror_by_path("tre.md", Some("un altro"), true).unwrap().unwrap();
        assert!(file.displaced && file.change.is_none());
        assert_eq!(a.moves().unwrap(), []);

        // One that did follow, a step at a time.
        a.file_written(&file.id, &file.heads).unwrap();
        a.merge_remote(&b.rename_path("tre.md", "quattro.md").unwrap()[0].1).unwrap();
        a.merge_remote(&b.rename_path("quattro.md", "cinque.md").unwrap()[0].1).unwrap();
        a.file_moved("tre.md", Some("quattro.md")).unwrap();
        assert_eq!(a.moves().unwrap(), [("quattro.md".to_owned(), "cinque.md".to_owned())]);
        a.file_moved("quattro.md", Some("cinque.md")).unwrap();
        assert_eq!(writes(&a, "cinque.md", Some("capo")), "capo");
    }

    #[test]
    fn two_documents_of_one_file_that_was_moved_leave_its_old_name_free() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = [0, 1].map(|at| DocumentStore::new(dirs[at].path()).unwrap());
        for store in [&a, &b] {
            store.use_vault("/primo").unwrap();
        }
        let sent = [&a, &b].map(|store| {
            std::thread::sleep(std::time::Duration::from_millis(2));
            store.mirror_by_path("uno.md", Some("uno"), true).unwrap().unwrap().change.unwrap()
        });
        a.merge_remote(&sent[1]).unwrap();
        b.merge_remote(&sent[0]).unwrap();
        writes(&b, "uno.md", Some("uno"));

        let moved = a.rename_path("uno.md", "due.md").unwrap();
        assert_eq!(moved.len(), 2);
        let from: Vec<_> = moved.iter().map(|(_, bytes)| b.merge_remote(bytes).unwrap().unwrap().1).collect();
        assert_eq!(from.iter().flatten().collect::<Vec<_>>(), ["uno.md"]);
        // The other one has made the file at the new place already.
        writes(&b, "due.md", None);
        b.file_moved("uno.md", None).unwrap();
        drop(b);
        let b = DocumentStore::new(dirs[1].path()).unwrap();
        assert_eq!(b.moves().unwrap(), []);
        assert_eq!(writes(&b, "uno.md", Some("un altro")), "un altro");
        assert_eq!(b.get_by_path("uno.md").unwrap().unwrap().content, "un altro");
    }

    #[test]
    fn a_file_is_renamed_also_before_the_vault_is_compared() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, _] = two_devices(&dirs);
        a.use_vault("/secondo").unwrap();
        assert!(a.rename_path("uno.md", "due.md").unwrap().is_empty());
        a.mirror_by_path("uno.md", Some("capo\n\nmezzo\n\nfine"), false).unwrap();
        assert_eq!(a.rename_path("uno.md", "due.md").unwrap().len(), 1);
    }

    #[test]
    fn a_file_written_just_before_the_app_stops_is_recognized() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_devices(&dirs);
        let sends = |a: &DocumentStore, text: &str| {
            let sent = b.mirror_by_path("uno.md", Some(text), true).unwrap().unwrap().change.unwrap();
            a.merge_remote(&sent).unwrap();
        };
        sends(&a, "capo 1\n\nmezzo\n\nfine");
        let file = a.mirror_by_path("uno.md", None, false).unwrap().unwrap();
        drop(a);
        let a = DocumentStore::new(dirs[0].path()).unwrap();
        sends(&a, "capo 1\n\nmezzo 2\n\nfine");
        let both = "capo 1\n\nmezzo 2\n\nfine";
        assert_eq!(a.mirror_by_path("uno.md", Some(&file.content), true).unwrap().unwrap().content, both);
    }

    #[test]
    fn the_empty_place_of_a_disk_is_not_the_vault() {
        let (dir, vault, away) = (tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap());
        let folder = vault.path().to_str().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();
        store.use_vault(folder).unwrap();
        // A new device has the settings, and what has come and was not written yet.
        store.upsert_by_path(".lettera-config/settings.json", "{}").unwrap();
        let other = DocumentStore::new(away.path()).unwrap();
        let (_, bytes) = other.upsert_by_path("uno.md", "uno").unwrap().unwrap();
        store.merge_remote(&bytes).unwrap();
        assert!(store.vault_is_there(folder).unwrap());

        let file = store.mirror_by_path("uno.md", None, false).unwrap().unwrap();
        store.file_written(&file.id, &file.heads).unwrap();
        assert!(!store.vault_is_there(folder).unwrap(), "its file was here");
        // Also after a restart, but not for another folder.
        let store = DocumentStore::new(dir.path()).unwrap();
        assert!(!store.vault_is_there(folder).unwrap());
        assert!(store.vault_is_there(tempdir().unwrap().path().to_str().unwrap()).unwrap());
        fs::write(vault.path().join("due.md"), "due").unwrap();
        assert!(store.vault_is_there(folder).unwrap());
        fs::remove_file(vault.path().join("due.md")).unwrap();
        // The last file was deleted by the user, in the app.
        store.delete_by_path("uno.md").unwrap();
        assert!(store.vault_is_there(folder).unwrap());
        assert!(!store.vault_is_there("/there/is/no/such/folder").unwrap());
    }

    #[test]
    fn the_documents_of_another_vault_can_be_forgotten() {
        let dir = tempdir().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();
        assert!(!store.has_another_vault("/primo").unwrap());
        store.use_vault("/primo").unwrap();
        store.upsert_by_path(".lettera-config/settings.json", "{}").unwrap();
        assert!(!store.has_another_vault("/secondo").unwrap(), "there is nothing to mix");
        store.upsert_by_path("uno.md", "uno").unwrap();
        store.upsert_by_path(".lettera/settings.json", "{}").unwrap();
        assert!(!store.has_another_vault("/primo").unwrap());
        assert!(store.has_another_vault("/secondo").unwrap());

        store.forget_vault().unwrap();
        let store = DocumentStore::new(dir.path()).unwrap();
        assert!(!store.has_another_vault("/secondo").unwrap());
        let keys: Vec<_> = store.list_files().unwrap().into_iter().filter_map(|meta| meta.path).collect();
        assert_eq!(keys, [".lettera-config/settings.json"]);
        store.forget_vault().unwrap();
    }

    #[test]
    fn the_last_setting_changed_on_two_devices_can_be_read() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = [0, 1].map(|n| DocumentStore::new(dirs[n].path()).unwrap());
        let key = ".lettera-config/settings.json";
        let settings = |size: u32| format!("{{\n  \"every\": 1,\n  \"size\": {size}\n}}");
        let (_, bytes) = a.upsert_by_path(key, &settings(14)).unwrap().unwrap();
        b.merge_remote(&bytes).unwrap();
        let (_, from_a) = a.upsert_by_path(key, &settings(16)).unwrap().unwrap();
        let (_, from_b) = b.upsert_by_path(key, &settings(18)).unwrap().unwrap();
        a.merge_remote(&from_b).unwrap();
        b.merge_remote(&from_a).unwrap();
        let read = |store: &DocumentStore| store.get_by_path(key).unwrap().unwrap().content;
        assert_eq!(read(&a), read(&b));
        let both: serde_json::Value = serde_json::from_str(&read(&a)).unwrap();
        assert!(both["size"] == 16 || both["size"] == 18, "{both}");
    }

    #[test]
    fn a_change_of_a_document_that_was_deleted_does_not_make_it_again() {
        let dir = tempdir().unwrap();
        let a = DocumentStore::new(dir.path()).unwrap();
        assert!(a.mirror_by_path("uno.md", Some("uno"), false).unwrap().is_none());
        assert_eq!(a.list_files().unwrap().len(), 0);
    }

    #[test]
    fn what_was_there_before_the_state_of_the_files_is_not_taken_for_a_change() {
        let dir = tempdir().unwrap();
        let a = DocumentStore::new(dir.path()).unwrap();
        a.upsert_by_path("uno.md", "nuovo, di un altro dispositivo").unwrap();
        a.upsert_by_path("due.md", "due").unwrap();
        a.use_vault("/vault").unwrap();
        // The user deletes the old file, or gives it another name: the document is not of it.
        assert!(a.delete_by_path("uno.md").unwrap().is_empty());
        assert!(a.rename_path("uno.md", "x.md").unwrap().is_empty());
        let file = a.mirror_by_path("uno.md", Some("vecchio"), true).unwrap().unwrap();
        assert!(file.displaced && file.change.is_none());
        assert!(!a.mirror_by_path("due.md", Some("due"), true).unwrap().unwrap().displaced);
        assert_eq!(a.delete_by_path("due.md").unwrap().len(), 1);
    }

    /// Two devices with the same file, and the folder of the files of the second.
    fn two_with_a_file(dirs: &[tempfile::TempDir; 3]) -> [DocumentStore; 2] {
        let [a, b] = [0, 1].map(|n| DocumentStore::new(dirs[n].path()).unwrap());
        b.use_vault(dirs[2].path().to_str().unwrap()).unwrap();
        let (_, bytes) = a.upsert_by_path("uno.md", "uno\n").unwrap().unwrap();
        b.merge_remote(&bytes).unwrap();
        write_file(&b, dirs);
        [a, b]
    }

    fn write_file(b: &DocumentStore, dirs: &[tempfile::TempDir; 3]) {
        let file = b.receive_by_path("uno.md", None).unwrap().unwrap();
        fs::write(dirs[2].path().join("uno.md"), &file.content).unwrap();
        b.file_written(&file.id, &file.heads).unwrap();
    }

    fn all_of(store: &DocumentStore) -> Vec<u8> {
        store.export_all().unwrap().pop().unwrap().1
    }

    #[test]
    fn a_file_deleted_while_a_device_was_off_is_deleted_there_too() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_with_a_file(&dirs);
        // The second one is also behind: it does not have the last change of the first.
        a.upsert_by_path("uno.md", "uno e due\n").unwrap();
        let id = a.delete_by_path("uno.md").unwrap().remove(0).id;
        // Also after a restart.
        let a = DocumentStore::new(dirs[0].path()).unwrap();

        assert!(a.merge_remote(&all_of(&b)).unwrap().is_none());
        assert!(a.list_files().unwrap().is_empty());
        // It cannot tell what the first one knew, and sends what it has: the answer has heads that it knows.
        assert!(matches!(b.delete_for_peer(&id, &a.deleted_heads(&id).unwrap()).unwrap(), PeerDeletion::Unseen(_)));
        let heads = a.still_deleted(&id, &all_of(&b)).unwrap().unwrap();
        let PeerDeletion::Done(Some(meta)) = b.delete_for_peer(&id, &heads).unwrap() else { panic!("it stayed") };
        assert_eq!(meta.path.as_deref(), Some("uno.md"));
        assert!(b.list_files().unwrap().is_empty());
        // Now a third one can hear it from either.
        assert!(!b.deleted_heads(&id).unwrap().is_empty());
    }

    #[test]
    fn a_file_changed_where_the_deletion_was_not_known_comes_back() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_with_a_file(&dirs);
        let id = a.delete_by_path("uno.md").unwrap().remove(0).id;
        b.mirror_by_path("uno.md", Some("uno, ancora\n"), false).unwrap();
        assert!(a.still_deleted(&id, &all_of(&b)).unwrap().is_none());

        // The deletion comes first, or the document: it is the same.
        let heads = a.deleted_heads(&id).unwrap();
        let PeerDeletion::Unseen(bytes) = b.delete_for_peer(&id, &heads).unwrap() else { panic!("it was deleted") };
        assert!(a.merge_remote(&bytes).unwrap().is_some());
        assert_eq!(a.get_by_path("uno.md").unwrap().unwrap().content, "uno, ancora\n");

        // Deleted again, now with that change: this time it goes.
        a.receive_by_path("uno.md", None).unwrap();
        let file = a.mirror_by_path("uno.md", Some("uno, ancora\n"), false).unwrap().unwrap();
        a.file_written(&file.id, &file.heads).unwrap();
        fs::write(dirs[2].path().join("uno.md"), "uno, ancora\n").unwrap();
        a.delete_by_path("uno.md").unwrap();
        assert!(matches!(b.delete_for_peer(&id, &a.deleted_heads(&id).unwrap()).unwrap(), PeerDeletion::Done(Some(_))));
    }

    #[test]
    fn a_file_changed_out_of_the_app_is_not_deleted_for_a_peer() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_with_a_file(&dirs);
        let id = a.delete_by_path("uno.md").unwrap().remove(0).id;
        fs::write(dirs[2].path().join("uno.md"), "uno, da un altro programma\n").unwrap();
        // Also for a version that does not say what it knew.
        for heads in [a.deleted_heads(&id).unwrap(), Vec::new()] {
            assert!(matches!(b.delete_for_peer(&id, &heads).unwrap(), PeerDeletion::FileHasMore));
        }
        // Once compared, the change goes to the other one, and the file with it.
        let file = b.mirror_by_path("uno.md", Some("uno, da un altro programma\n"), true).unwrap().unwrap();
        assert!(a.merge_remote(&file.change.unwrap()).unwrap().is_some());
    }

    #[test]
    fn a_file_that_has_yet_to_get_a_change_is_deleted() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_with_a_file(&dirs);
        let (_, bytes) = a.upsert_by_path("uno.md", "uno e due\n").unwrap().unwrap();
        b.merge_remote(&bytes).unwrap();
        let id = a.delete_by_path("uno.md").unwrap().remove(0).id;
        assert!(matches!(b.delete_for_peer(&id, &a.deleted_heads(&id).unwrap()).unwrap(), PeerDeletion::Done(Some(_))));
    }

    #[test]
    fn who_forgets_the_vault_gets_its_files_again() {
        let dirs = [tempdir().unwrap(), tempdir().unwrap(), tempdir().unwrap()];
        let [a, b] = two_with_a_file(&dirs);
        a.delete_by_path("uno.md").unwrap();
        a.forget_vault().unwrap();
        assert!(a.merge_remote(&all_of(&b)).unwrap().is_some());

        b.forget_vault().unwrap();
        assert!(b.merge_remote(&all_of(&a)).unwrap().is_some());
    }
}
