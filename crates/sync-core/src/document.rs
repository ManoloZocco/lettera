use std::collections::HashMap;
use std::ops::Range;

use automerge::{AutoCommit, ObjType, ReadDoc, transaction::Transactable, ROOT, ChangeHash};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::changes;

/// True when `id` is one of the UUIDs this app generates for its documents.
///
/// Every id becomes part of a file name, so anything else — a path separator, a
/// `..`, a Windows drive letter — is rejected at the door rather than sanitized:
/// the app only ever produces UUIDs, so nothing legitimate is turned away.
pub fn is_valid_document_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok()
}

/// True when `key` is a usable vault-relative document key.
///
/// The key is the identity a document carries across devices, and on the
/// receiving side it is joined onto that device's vault directory. A peer picks
/// its own keys, so anything that could climb out of the vault — an absolute
/// path, a `..` segment, a Windows drive letter — is refused here rather than
/// patched up later. Backslashes are refused too: the key is normalized to
/// forward slashes before it ever gets this far, so one left in is a bug or an
/// attempt to slip a separator past a platform that ignores it.
pub fn is_valid_vault_key(key: &str) -> bool {
    if key.is_empty() || key.len() > 1024 {
        return false;
    }
    if key.contains('\\') || key.contains('\0') || key.starts_with('/') || key.ends_with('/') {
        return false;
    }
    // `C:/...` and friends: a drive letter makes the path absolute on Windows.
    if key.as_bytes().get(1) == Some(&b':') {
        return false;
    }
    key.split('/')
        .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// Metadata for a synced document (stored alongside the CRDT binary).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentMeta {
    pub id: String,
    pub title: String,
    /// Vault-relative key, e.g. `capitoli/uno.md`. `None` for the documents
    /// created before the vault became the sync perimeter.
    #[serde(default)]
    pub path: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// A CRDT-backed document that stores title + content as Automerge objects.
///
/// Structure:
/// ```json
/// {
///   "id": "uuid-string",
///   "title": "text object",
///   "content": "text object",
///   "created_at": 1234567890,
///   "updated_at": 1234567890
/// }
/// ```
pub struct CrdtDocument {
    pub doc: AutoCommit,
    pub id: String,
    pub file: FileState,
    /// Where the file of this device is, while it has not followed the document
    /// to the key that a peer gave it.
    pub file_key: Option<String>,
    /// The heads of the last text given to the host for the file. If the app
    /// stopped before the host could say that it was written, the text tells.
    pub offered: Vec<ChangeHash>,
    /// The last change made on this device, to the file of it.
    pub mine: Option<ChangeHash>,
}

/// Two sides of a document that were changed at the same time: what this device had, and what came.
struct Apart {
    /// The heads of what both had.
    base: Vec<ChangeHash>,
    theirs: Vec<ChangeHash>,
    /// Whether the text of this device stays, of two that cannot stay together.
    wins: bool,
}

/// What the file of this device has of its document.
///
/// Peers change the document at once, and the file only later. A text saved in
/// between comes from the file: compared with the whole document, it would look
/// as if the user had deleted what the peers wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileState {
    /// All of it.
    Whole,
    /// What the document was at these heads.
    Behind(Vec<ChangeHash>),
    /// Nothing: the document came from a peer and was never written here, or the
    /// text of the file gave way to another. A file with its name has a text of
    /// its own, that is not to be taken into the document.
    Never,
}

impl CrdtDocument {
    /// Create a new document with the given title and initial content.
    // `new` returns Self, not Result: put_object on ROOT of a fresh document cannot fail.
    #[allow(clippy::unwrap_used)]
    pub fn new(title: &str, content: &str) -> Self {
        let id = Uuid::new_v4().to_string();
        let mut doc = AutoCommit::new();

        // Store document ID
        let _ = doc.put(ROOT, "id", id.as_str());

        // Create title as a Text object for character-level CRDT merge
        let title_obj = doc.put_object(ROOT, "title", ObjType::Text).unwrap();
        if !title.is_empty() {
            let _ = doc.splice_text(&title_obj, 0, 0, title);
        }

        // Create content as a Text object
        let content_obj = doc.put_object(ROOT, "content", ObjType::Text).unwrap();
        if !content.is_empty() {
            let _ = doc.splice_text(&content_obj, 0, 0, content);
        }

        // Timestamps
        let now = chrono::Utc::now().timestamp_millis();
        let _ = doc.put(ROOT, "created_at", now);
        let _ = doc.put(ROOT, "updated_at", now);

        Self::with(doc, id)
    }

    fn with(doc: AutoCommit, id: String) -> Self {
        Self { doc, id, file: FileState::Whole, file_key: None, offered: Vec::new(), mine: None }
    }

    /// Create a document that mirrors a vault file, keyed by its relative path.
    ///
    /// The title stays empty: for a vault file the name on disk is the title,
    /// and duplicating it inside the CRDT would give two things to keep in step.
    pub fn new_for_path(path: &str, content: &str) -> Self {
        let mut doc = Self::new("", content);
        doc.set_path(path);
        doc
    }

    /// Load a document from saved bytes.
    ///
    /// The bytes may come straight off the network, so the id is validated
    /// before anything else touches it: it ends up in a file name, and a peer
    /// that could put `../` in there would be writing wherever it liked.
    pub fn load(bytes: &[u8]) -> Result<Self, String> {
        let doc = AutoCommit::load(bytes).map_err(|e| format!("Failed to load CRDT document: {}", e))?;

        let id = doc.get(ROOT, "id")
            .map_err(|e| format!("Failed to read document ID: {}", e))?
            .and_then(|(v, _)| match v {
                automerge::Value::Scalar(s) => s.to_str().map(|s| s.to_string()),
                _ => None,
            })
            .ok_or_else(|| "Document missing ID field".to_string())?;

        if !is_valid_document_id(&id) {
            return Err(format!("Document has a malformed ID: {id}"));
        }

        let loaded = Self::with(doc, id);

        // The key is joined onto this device's vault when the file is written,
        // so a hostile one is refused with the whole snapshot.
        if let Some(path) = loaded.path() {
            if !is_valid_vault_key(&path) {
                return Err(format!("Document has a malformed vault key: {path}"));
            }
        }

        Ok(loaded)
    }

    /// Save the document to bytes.
    pub fn save(&mut self) -> Vec<u8> {
        self.doc.save()
    }

    /// Get the document ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Get the current title text.
    pub fn title(&self) -> String {
        self.get_text_field("title")
    }

    /// Get the current content text.
    pub fn content(&self) -> String {
        self.get_text_field("content")
    }

    /// Get the created_at timestamp.
    pub fn created_at(&self) -> i64 {
        self.get_i64_field("created_at").unwrap_or(0)
    }

    /// Get the updated_at timestamp.
    pub fn updated_at(&self) -> i64 {
        self.get_i64_field("updated_at").unwrap_or(0)
    }

    /// The vault-relative key, when this document mirrors a vault file.
    pub fn path(&self) -> Option<String> {
        let value = self.get_str_field("path")?;
        if value.is_empty() {
            None
        } else {
            Some(value)
        }
    }

    /// Point the document at a vault-relative key.
    ///
    /// A rename goes through here on the same document, so the CRDT history
    /// stays in one piece: peers see the key move, not a document die and
    /// another one appear.
    pub fn set_path(&mut self, path: &str) {
        let _ = self.doc.put(ROOT, "path", path);
        self.touch_updated_at();
    }

    /// Get document metadata.
    pub fn meta(&self) -> DocumentMeta {
        DocumentMeta {
            id: self.id.clone(),
            title: self.title(),
            path: self.path(),
            created_at: self.created_at(),
            updated_at: self.updated_at(),
        }
    }

    /// Set the title. This creates a character-level CRDT operation.
    /// Returns false, recording nothing, when the title is already `new_title`.
    pub fn set_title(&mut self, new_title: &str) -> bool {
        self.set_text_field("title", new_title)
    }

    /// Set the content. This creates character-level CRDT operations.
    /// Returns false, recording nothing, when the content is already `new_content`.
    pub fn set_content(&mut self, new_content: &str) -> bool {
        self.set_text_field("content", new_content)
    }

    /// Takes the text that the file has now, as a change to what the file had
    /// before. Returns false when the document stays as it was.
    pub fn take_from_file(&mut self, text: &str) -> Result<bool, String> {
        if !self.offered.is_empty() && self.content_at(&self.offered).as_deref() == Some(text) {
            self.file = FileState::Behind(std::mem::take(&mut self.offered));
        }
        match &self.file {
            _ if text == self.content() => {
                self.file = FileState::Whole;
                Ok(false)
            }
            FileState::Whole => {
                self.set_content(text);
                self.mine = self.doc.get_heads().first().copied();
                Ok(true)
            }
            FileState::Never => Ok(false),
            FileState::Behind(heads) => {
                let Ok(doc) = self.doc.fork_at(heads) else {
                    // Heads of another document: what the file had is not known any more.
                    self.file = FileState::Never;
                    return Ok(false);
                };
                let mut before = Self::with(doc, self.id.clone());
                if !before.set_content(text) {
                    return Ok(false);
                }
                let heads = before.doc.get_heads();
                self.doc.merge(&mut before.doc).map_err(|e| format!("Failed to merge the text of the file: {e}"))?;
                self.mine = heads.first().copied();
                self.file = if self.content() == text { FileState::Whole } else { FileState::Behind(heads) };
                Ok(true)
            }
        }
    }

    /// Takes out of the document what this device wrote and that cannot stay in one text with what came: see
    /// `changes::clashes`. Returns whether there was something. The file, that still has it, is then of a text of its
    /// own, and the host keeps it under another name.
    ///
    /// Only one device does it, and all agree on which: the one that wrote the text that gives way. `here` is the text
    /// of the file, that `take_from_file` has taken.
    pub fn give_way(&mut self, here: &str) -> Result<bool, String> {
        let (FileState::Behind(heads), Some(mine)) = (self.file.clone(), self.mine) else { return Ok(false) };
        let Some(apart) = self.apart(&heads, mine)? else { return Ok(false) };
        let (Some(base), Some(theirs)) = (self.content_at(&apart.base), self.content_at(&apart.theirs)) else {
            return Ok(false);
        };
        let clashes = changes::clashes(&base, here, &theirs, apart.wins);
        if clashes.is_empty() {
            return Ok(false);
        }

        // Where the text is only what this device had: what came is not touched.
        let doc = self.doc.fork_at(&heads).map_err(|e| format!("Failed to go back to the text of the file: {e}"))?;
        let mut before = Self::with(doc, self.id.clone());
        before.replace_parts("content", here, clashes.into_iter().map(|part| (part, "")));
        before.touch_updated_at();
        self.doc.merge(&mut before.doc).map_err(|e| format!("Failed to take a text out of the document: {e}"))?;
        self.file = FileState::Never;
        Ok(true)
    }

    /// Where the document parted between what this device has at `heads` and the rest. `None` if it did not, or if
    /// `mine` is not among what was changed here since: then it is for the device that did it.
    fn apart(&mut self, heads: &[ChangeHash], mine: ChangeHash) -> Result<Option<Apart>, String> {
        // What there is after some heads, each change with those it comes after.
        let mut after = |heads: &[ChangeHash]| -> Result<HashMap<ChangeHash, Vec<ChangeHash>>, String> {
            let changes = self.doc.get_changes(heads).map_err(|e| format!("Failed to read the changes: {e}"))?;
            Ok(changes.into_iter().map(|change| (change.hash(), change.deps().to_vec())).collect())
        };
        let theirs = after(heads)?;
        let base: Vec<ChangeHash> = theirs.values().flatten().filter(|dep| !theirs.contains_key(*dep)).copied().collect();
        let mut ours = after(&base)?;
        ours.retain(|hash, _| !theirs.contains_key(hash));
        if !ours.contains_key(&mine) {
            return Ok(None);
        }
        // The first change of each side: it stays the same while the side grows, and on the other device too.
        let first = |side: &HashMap<ChangeHash, Vec<ChangeHash>>| {
            side.iter().filter(|(_, deps)| deps.iter().all(|dep| !side.contains_key(dep))).map(|(hash, _)| *hash).min()
        };
        let wins = first(&ours) < first(&theirs);
        let theirs = self.doc.get_heads().into_iter().filter(|hash| theirs.contains_key(hash)).collect();
        Ok(Some(Apart { base, theirs, wins }))
    }

    fn set_text_field(&mut self, field: &str, new_text: &str) -> bool {
        let changed = self.replace_text_field(field, new_text);
        if changed {
            self.touch_updated_at();
        }
        changed
    }

    // ── Private helpers ─────────────────────────────────────

    fn get_text_field(&self, field: &str) -> String {
        match self.doc.get(ROOT, field) {
            Ok(Some((automerge::Value::Object(ObjType::Text), obj_id))) => {
                self.doc.text(&obj_id).unwrap_or_default()
            }
            _ => String::new(),
        }
    }

    /// If the document has something that who had these heads has not seen. Also when they are not known here: it is
    /// told what there is, and answers with those of this device.
    pub fn has_more_than(&mut self, heads: &[ChangeHash]) -> bool {
        heads.iter().any(|head| self.doc.get_change_by_hash(head).is_none()) || self.changes_after(heads).map_or(true, |after| !after.is_empty())
    }

    /// What was changed after some heads, or `None` if it cannot be read.
    pub fn changes_after(&mut self, heads: &[ChangeHash]) -> Option<Vec<ChangeHash>> {
        Some(self.doc.get_changes(heads).ok()?.iter().map(|change| change.hash()).collect())
    }

    pub fn content_at(&self, heads: &[ChangeHash]) -> Option<String> {
        match self.doc.get_at(ROOT, "content", heads) {
            Ok(Some((automerge::Value::Object(ObjType::Text), obj_id))) => self.doc.text_at(&obj_id, heads).ok(),
            _ => None,
        }
    }

    fn get_str_field(&self, field: &str) -> Option<String> {
        self.doc
            .get(ROOT, field)
            .ok()
            .flatten()
            .and_then(|(v, _)| match v {
                automerge::Value::Scalar(s) => s.to_str().map(|s| s.to_string()),
                _ => None,
            })
    }

    fn get_i64_field(&self, field: &str) -> Option<i64> {
        self.doc.get(ROOT, field).ok().flatten().and_then(|(v, _)| match v {
            automerge::Value::Scalar(s) => {
                if let automerge::ScalarValue::Int(i) = s.as_ref() {
                    Some(*i)
                } else {
                    None
                }
            }
            _ => None,
        })
    }

    /// Puts other texts in place of some parts of a field that has `old`: in order, in bytes.
    fn replace_parts<'a>(&mut self, field: &str, old: &str, parts: impl IntoIterator<Item = (Range<usize>, &'a str)>) {
        let Ok(Some((_, obj))) = self.doc.get(ROOT, field) else { return };
        // Automerge counts text positions in code points (its default
        // `TextEncoding::Utf8` measures `chars().count()`), not bytes.
        let (mut at, mut pos) = (0, 0);
        for (part, text) in parts {
            pos += old[at..part.start].chars().count();
            let _ = self.doc.splice_text(&obj, pos, old[part.clone()].chars().count(), text);
            pos += text.chars().count();
            at = part.end;
        }
    }

    /// Brings a Text field to `new_text` by splicing only the parts that changed.
    ///
    /// Replacing the whole Text object instead (what this used to do) looks the
    /// same locally but defeats the CRDT: two devices editing different parts
    /// of a document each produce a brand-new object, the merge keeps one of
    /// them and drops the other device's edit, and every save stores a full
    /// copy of the text in the history. Returns whether the text changed.
    fn replace_text_field(&mut self, field: &str, new_text: &str) -> bool {
        let obj = match self.doc.get(ROOT, field) {
            Ok(Some((automerge::Value::Object(ObjType::Text), obj))) => obj,
            _ => {
                self.put_fresh_text(field, new_text);
                return true;
            }
        };

        let old_text = self.doc.text(&obj).unwrap_or_default();
        if old_text == new_text {
            return false;
        }

        if self.path().is_some_and(|path| path.ends_with(".json")) {
            let (start, old_end, new_end) = whole_lines(&old_text, new_text, changed_span(&old_text, new_text));
            self.replace_parts(field, &old_text, [(start..old_end, &new_text[start..new_end])]);
        } else {
            let edits = changes::edits(&old_text, new_text);
            self.replace_parts(field, &old_text, edits.into_iter().map(|(was, is)| (was, &new_text[is])));
        }
        true
    }

    /// Replaces the field with a new Text object. Only for a field that is
    /// missing or not text, where there is nothing to merge with.
    fn put_fresh_text(&mut self, field: &str, text: &str) {
        if let Ok(obj) = self.doc.put_object(ROOT, field, ObjType::Text) {
            if !text.is_empty() {
                let _ = self.doc.splice_text(&obj, 0, 0, text);
            }
        }
    }

    fn touch_updated_at(&mut self) {
        let now = chrono::Utc::now().timestamp_millis();
        let _ = self.doc.put(ROOT, "updated_at", now);
    }
}

/// Widens a [`changed_span`] to the lines it touches.
///
/// The configuration travels as JSON with a value on each line. Two devices
/// that change the same value would merge its digits (2000 made 3000 and 5000
/// becomes 35000, which reads as a good value): with whole lines the key is
/// there twice, and everyone who reads it takes the last one.
fn whole_lines(old: &str, new: &str, (start, old_end, new_end): (usize, usize, usize)) -> (usize, usize, usize) {
    let is_line_start = |text: &str, at: usize| at == 0 || text[..at].ends_with('\n');
    let start = old[..start].rfind('\n').map_or(0, |at| at + 1);
    let rest = &old[old_end..];
    let more = if is_line_start(old, old_end) && is_line_start(new, new_end) {
        0
    } else {
        rest.find('\n').map_or(rest.len(), |at| at + 1)
    };
    (start, old_end + more, new_end + more)
}

/// The differing middle of `old` and `new`, as byte offsets on char
/// boundaries: `(start, old_end, new_end)`, where `old[start..old_end]` is
/// replaced by `new[start..new_end]` and everything around it is shared.
fn changed_span(old: &str, new: &str) -> (usize, usize, usize) {
    let start = old
        .char_indices()
        .zip(new.chars())
        .find(|((_, a), b)| a != b)
        .map(|((i, _), _)| i)
        .unwrap_or_else(|| old.len().min(new.len()));

    let (old_rest, new_rest) = (&old[start..], &new[start..]);
    let suffix: usize = old_rest
        .chars()
        .rev()
        .zip(new_rest.chars().rev())
        .take_while(|(a, b)| a == b)
        .map(|(a, _)| a.len_utf8())
        .sum();

    (start, old.len() - suffix, new.len() - suffix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_document() {
        let doc = CrdtDocument::new("Test Title", "Hello, world!");
        assert_eq!(doc.title(), "Test Title");
        assert_eq!(doc.content(), "Hello, world!");
        assert!(!doc.id().is_empty());
    }

    #[test]
    fn test_save_and_load() {
        let mut doc = CrdtDocument::new("My Doc", "Some content");
        let bytes = doc.save();

        let loaded = CrdtDocument::load(&bytes).unwrap();
        assert_eq!(loaded.id(), doc.id());
        assert_eq!(loaded.title(), "My Doc");
        assert_eq!(loaded.content(), "Some content");
    }

    #[test]
    fn test_merge_concurrent_edits() {
        // Create a document
        let mut doc = CrdtDocument::new("Title", "Hello");
        let bytes = doc.save();

        // Simulate two devices loading the same document
        let mut doc_a = CrdtDocument::load(&bytes).unwrap();
        let mut doc_b = CrdtDocument::load(&bytes).unwrap();

        // Device A changes the content
        doc_a.set_content("Hello from A");

        // Device B changes the title
        doc_b.set_title("New Title from B");

        // Merge B into A
        let mut b_doc = doc_b.doc.clone();
        doc_a.doc.merge(&mut b_doc).unwrap();

        // Both changes should be present
        assert_eq!(doc_a.title(), "New Title from B");
        assert_eq!(doc_a.content(), "Hello from A");
    }

    #[test]
    fn test_concurrent_edits_to_the_same_text_both_survive() {
        let mut doc = CrdtDocument::new("Title", "Perché è così, disse.");
        let bytes = doc.save();
        let mut doc_a = CrdtDocument::load(&bytes).unwrap();
        let mut doc_b = CrdtDocument::load(&bytes).unwrap();

        doc_a.set_content("Ma perché è così, disse.");
        doc_b.set_content("Perché è così, disse lei.");

        let mut b_doc = doc_b.doc.clone();
        doc_a.doc.merge(&mut b_doc).unwrap();
        assert_eq!(doc_a.content(), "Ma perché è così, disse lei.");
    }

    /// What two devices that changed `text` at the same time have, once they meet.
    fn merged(key: &str, text: &str, one: &str, two: &str) -> String {
        let bytes = CrdtDocument::new_for_path(key, text).save();
        let [mut a, mut b] = [one, two].map(|text| {
            let mut doc = CrdtDocument::load(&bytes).unwrap();
            doc.set_content(text);
            doc
        });
        let (mut to_a, mut to_b) = (b.doc.clone(), a.doc.clone());
        a.doc.merge(&mut to_a).unwrap();
        b.doc.merge(&mut to_b).unwrap();
        assert_eq!(a.content(), b.content());
        a.content()
    }

    #[test]
    fn the_same_setting_changed_on_two_devices_keeps_one_of_the_two_values() {
        let settings = |every: u32, size: u32| format!("{{\n  \"every\": {every},\n  \"size\": {size},\n  \"last\": true\n}}");
        let read = |text: String| serde_json::from_str::<serde_json::Value>(&text).unwrap();
        let key = ".lettera-config/settings.json";

        let both = read(merged(key, &settings(2000, 16), &settings(3000, 16), &settings(5000, 16)));
        assert!(both["every"] == 3000 || both["every"] == 5000, "{both}");
        // Two different ones are both kept.
        let both = read(merged(key, &settings(2000, 16), &settings(3000, 16), &settings(2000, 18)));
        assert_eq!((&both["every"], &both["size"]), (&3000.into(), &18.into()));
        // The text of a document still merges inside a line.
        assert_eq!(merged("uno.md", "uno due", "Uno due", "uno due!"), "Uno due!");
    }

    #[test]
    fn a_change_between_two_others_stays_where_it_was_made() {
        let text = "Uno.\n\nDue.\n\nTre.\n\nQuattro.\n";
        let ends = "Uno, prima.\n\nDue.\n\nTre.\n\nQuattro, dopo.\n";
        let middle = "Uno.\n\nDue bis.\n\nTre.\n\nQuattro.\n";
        assert_eq!(merged("uno.md", text, ends, middle), "Uno, prima.\n\nDue bis.\n\nTre.\n\nQuattro, dopo.\n");
        // In a sentence too.
        let (text, one, two) = ("Il vecchio cane dorme sotto il portico di casa.", "Il cane dorme sotto il portico di pietra.", "Il vecchio cane nero dorme sotto il portico di casa.");
        assert_eq!(merged("uno.md", text, one, two), "Il cane nero dorme sotto il portico di pietra.");
    }

    #[test]
    fn two_texts_in_place_of_one_do_not_mix_their_letters() {
        let (one, two) = ("La villa sembrava disabitata.\n", "Laggiù non viveva anima viva.\n");
        let both = merged("uno.md", "La casa era vuota.\n", one, two);
        assert!(both == format!("{one}{two}") || both == format!("{two}{one}"), "{both}");
    }

    #[test]
    fn a_change_takes_its_whole_lines() {
        let lines = |old: &str, new: &str| whole_lines(old, new, changed_span(old, new));
        assert_eq!(lines("a\nbcd\ne", "a\nbXd\ne"), (2, 6, 6));
        // A line more, a line less, and the last one.
        assert_eq!(lines("a\nc\n", "a\nb\nc\n"), (2, 2, 4));
        assert_eq!(lines("a\nb\nc\n", "a\nc\n"), (2, 4, 2));
        assert_eq!(lines("a\nbè", "a\nbé"), (2, 5, 5));
        assert_eq!(lines("", "a"), (0, 0, 1));
    }

    #[test]
    fn test_unchanged_content_adds_no_history() {
        let mut doc = CrdtDocument::new("Title", "Same text");
        let before = doc.doc.get_heads();
        doc.replace_text_field("content", "Same text");
        assert_eq!(doc.doc.get_heads(), before);
    }

    #[test]
    fn test_changed_span() {
        assert_eq!(changed_span("abc", "abc"), (3, 3, 3));
        assert_eq!(changed_span("abc", "abXc"), (2, 2, 3));
        assert_eq!(changed_span("aaa", "aa"), (2, 3, 2));
        assert_eq!(changed_span("è", "é"), (0, 2, 2));
        assert_eq!(changed_span("", "nuovo"), (0, 0, 5));
    }

    #[test]
    fn accepts_the_keys_a_vault_actually_produces() {
        for key in [
            "uno.md",
            "capitoli/uno.md",
            "capitoli/parte 1/uno.md",
            "appunti/città e memoria.md",
            ".lettera/settings.json",
            "a/b/c/d/e.txt",
        ] {
            assert!(is_valid_vault_key(key), "{key} should be a valid key");
        }
    }

    #[test]
    fn refuses_keys_that_could_leave_the_vault() {
        for key in [
            "",
            "/etc/passwd",
            "../fuori.md",
            "capitoli/../../fuori.md",
            "capitoli//uno.md",
            "capitoli/./uno.md",
            "capitoli/",
            "C:/Windows/system32/evil.md",
            "capitoli\\uno.md",
            "uno\0.md",
        ] {
            assert!(!is_valid_vault_key(key), "{key:?} should be refused");
        }
    }

    #[test]
    fn a_document_carries_its_vault_key() {
        let doc = CrdtDocument::new_for_path("capitoli/uno.md", "Testo");

        assert_eq!(doc.path().as_deref(), Some("capitoli/uno.md"));
        assert_eq!(doc.content(), "Testo");
        assert_eq!(doc.meta().path.as_deref(), Some("capitoli/uno.md"));
    }

    #[test]
    fn a_rename_keeps_the_same_document() {
        let mut doc = CrdtDocument::new_for_path("bozza.md", "Testo");
        let id_before = doc.id().to_string();

        doc.set_path("capitoli/uno.md");

        assert_eq!(doc.path().as_deref(), Some("capitoli/uno.md"));
        assert_eq!(doc.id(), id_before, "a rename must not fork the history");
    }

    /// A peer writes the key, and the receiver joins it onto its own vault.
    #[test]
    fn loading_refuses_a_snapshot_whose_key_escapes_the_vault() {
        let mut doc = CrdtDocument::new_for_path("innocuo.md", "Testo");
        let _ = doc.doc.put(ROOT, "path", "../../.ssh/authorized_keys");
        let bytes = doc.save();

        let Err(err) = CrdtDocument::load(&bytes) else {
            panic!("a key escaping the vault must be refused");
        };
        assert!(err.contains("malformed vault key"), "wrong reason: {err}");
    }

    /// Documents from before the vault have no key at all, and still load.
    #[test]
    fn a_document_without_a_key_still_loads() {
        let mut doc = CrdtDocument::new("Vecchio", "Testo");
        let bytes = doc.save();

        let loaded = CrdtDocument::load(&bytes).unwrap();
        assert_eq!(loaded.path(), None);
    }
}
