//! The files of Lettera on the disk, for the app of today and for the native one: a write that is whole
//! or did not happen, the encodings of a text, the content of a folder.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::Serialize;

mod attributes;
pub mod pictures;
pub mod search;
pub mod text_codec;

/// A file or a folder.
#[derive(Debug, Serialize, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    #[serde(rename = "isDirectory")]
    pub is_directory: bool,
    pub children: Option<Vec<FileEntry>>,
    #[serde(rename = "modifiedAt")]
    pub modified_at: Option<u64>,
    /// In bytes. A folder has none.
    pub size: Option<u64>,
}

/// What is in a folder, down to `levels` folders inside it: the folders first, then by name. The
/// hidden files are left out, and so are the folders of the developers' tools.
pub fn read_folder(path: &Path, levels: usize) -> Result<Vec<FileEntry>, String> {
    let mut entries: Vec<FileEntry> = Vec::new();

    let read_dir = fs::read_dir(path).map_err(|e| format!("Failed to read directory: {}", e))?;

    for entry in read_dir {
        let entry = entry.map_err(|e| format!("Failed to read entry: {}", e))?;
        let entry_path = entry.path();
        let name = entry
            .file_name()
            .to_string_lossy()
            .to_string();

        // Skip hidden files and common non-relevant directories
        if name.starts_with('.') || name == "node_modules" || name == "target" {
            continue;
        }

        // At most one stat per entry: DirEntry::file_type usually comes with the
        // listing itself, and only a symlink has to be followed to learn what it
        // points to (a broken one ends up as a file without a date, as before).
        let file_type = entry.file_type().ok();
        let metadata = if file_type.is_some_and(|ft| ft.is_dir()) {
            None
        } else if file_type.is_some_and(|ft| !ft.is_symlink()) {
            entry.metadata().ok()
        } else {
            fs::metadata(&entry_path).ok()
        };
        let is_dir = file_type.is_some_and(|ft| ft.is_dir())
            || metadata.as_ref().is_some_and(|m| m.is_dir());
        // A folder that is too deep has none, not an empty list: who shows it reads it on its own.
        let children = (is_dir && levels > 0).then(|| read_folder(&entry_path, levels - 1).unwrap_or_default());

        let size = metadata.as_ref().filter(|_| !is_dir).map(|m| m.len());
        let modified_at = if !is_dir {
            metadata
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs())
        } else {
            None
        };

        entries.push(FileEntry {
            name,
            path: entry_path.to_string_lossy().to_string(),
            is_directory: is_dir,
            children,
            modified_at,
            size,
        });
    }

    // Sort: directories first, then alphabetically. The cached key lowercases
    // each name once, instead of twice per comparison.
    entries.sort_by_cached_key(|e| (!e.is_directory, e.name.to_lowercase()));

    Ok(entries)
}

/// How much of a file is read for its preview.
const PREVIEW_BYTES: u64 = 500;

/// The first two lines of a text, without its frontmatter and the marks of the headings.
/// `None` if there is nothing to show.
pub fn preview(path: &Path) -> Option<String> {
    use std::io::Read;
    let mut bytes = Vec::new();
    fs::File::open(path).ok()?.take(PREVIEW_BYTES).read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    // A letter that was cut in two at the end.
    let text = text.trim_end_matches('\u{fffd}');
    let body = text.strip_prefix("---").and_then(|rest| Some(&rest[rest.find("\n---")? + 4..])).unwrap_or(text);
    let lines = body.lines().map(str::trim).filter(|line| !line.is_empty() && *line != "---" && *line != "```");
    let lines = lines.map(|line| Some(line.trim_start_matches('#').trim()).filter(|line| !line.is_empty()).unwrap_or(line));
    let lines: Vec<&str> = lines.take(2).collect();
    (!lines.is_empty()).then(|| lines.join("\n"))
}

/// Distinguishes the temp files of concurrent writers within this process.
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// The error for an existing file the user cannot write; the frontend tells
/// them it is read-only.
pub const READ_ONLY_FILE: &str = "READ_ONLY_FILE";

/// The error of a rename to a name that another file has already.
pub const FILE_EXISTS: &str = "FILE_EXISTS";

/// Renames or moves a file or a folder. `fs::rename` writes over a file that has the new name
/// already, and that file would be lost: here it is an error, [`FILE_EXISTS`].
pub fn rename(old: &Path, new: &Path) -> Result<(), String> {
    // Links are looked at as they are: one that points to the other file is not that file.
    let real = |path: &Path| match fs::symlink_metadata(path) {
        Ok(found) if !found.file_type().is_symlink() => fs::canonicalize(path).ok(),
        _ => None,
    };
    let taken = fs::symlink_metadata(new).is_ok();
    // On a disk that does not tell «a» from «A» the new name may be of the file itself.
    if taken && (real(new).is_none() || real(new) != real(old)) {
        return Err(FILE_EXISTS.into());
    }
    fs::rename(old, new).map_err(|e| format!("Failed to rename {} to {}: {}", old.display(), new.display(), e))
}

/// The error of a disk without a trash, such as many of the network ones.
pub const NO_TRASH: &str = "NO_TRASH";

/// Moves a file or a folder to the trash. Where there is none it is an error, [`NO_TRASH`]: what the user
/// thinks is in the trash must be there.
pub fn move_to_trash(path: &Path) -> Result<(), String> {
    let moved = trash::delete(path);
    // The Finder is asked first, for its «Put Back», but the user may not let Lettera command it.
    #[cfg(target_os = "macos")]
    let moved = moved.or_else(|_| {
        use trash::macos::{DeleteMethod, TrashContextExtMacos};
        let mut context = trash::TrashContext::new();
        context.set_delete_method(DeleteMethod::NsFileManager);
        context.delete(path)
    });
    moved.map_err(|error| match can_delete(path) {
        Ok(()) => NO_TRASH.to_owned(),
        Err(reason) => format!("{error}: {reason}"),
    })
}

/// If a file is there and its folder lets it go. No system says plainly that there is no trash: when a
/// file could be deleted and yet not moved there, that is why.
fn can_delete(path: &Path) -> std::io::Result<()> {
    fs::symlink_metadata(path)?;
    let probe = path.with_file_name(format!(".lettera-{}", std::process::id()));
    fs::File::create_new(&probe)?;
    fs::remove_file(probe)
}

/// The path for a copy of a file, beside it: `name` makes the name of the copy, without the extension, from
/// that of the file and from how many copies there are already.
pub fn free_name(path: &Path, name: impl Fn(&str, usize) -> String) -> PathBuf {
    let stem = path.file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
    let extension = path.extension().map(|extension| format!(".{}", extension.to_string_lossy())).unwrap_or_default();
    let mut copies = 0;
    loop {
        let free = path.with_file_name(format!("{}{extension}", name(&stem, copies)));
        if fs::symlink_metadata(&free).is_err() {
            return free;
        }
        copies += 1;
    }
}

/// True when `error`, met opening a file for writing, means the user cannot
/// write it: no permission (read-only bits or attribute, another owner, an
/// ACL, a file locked in the Finder) or a read-only volume.
fn is_read_only_error(error: &std::io::Error) -> bool {
    // EROFS on Unix, ERROR_WRITE_PROTECT on Windows. ErrorKind names the
    // first only from Rust 1.83, newer than this crate's rust-version.
    #[cfg(not(windows))]
    const READ_ONLY_VOLUME: i32 = 30;
    #[cfg(windows)]
    const READ_ONLY_VOLUME: i32 = 19;
    error.kind() == std::io::ErrorKind::PermissionDenied
        || error.raw_os_error() == Some(READ_ONLY_VOLUME)
}

/// Creates the temp file for a write to `target`, next to it. The name is
/// predictable, so it is created as a new file (`create_new`, O_EXCL): a name
/// already taken, a link planted there included, is skipped rather than
/// followed into whatever it points at.
fn create_temp_file(target: &Path) -> Result<(fs::File, PathBuf), String> {
    let mut last_error = None;
    for _ in 0..1000 {
        let tmp_path = PathBuf::from(format!(
            "{}.{}.{}.tmp",
            target.display(),
            std::process::id(),
            TMP_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        match fs::OpenOptions::new().write(true).create_new(true).open(&tmp_path) {
            Ok(file) => return Ok((file, tmp_path)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => last_error = Some(e),
            Err(e) => {
                return Err(format!("Failed to write temp file {}: {}", tmp_path.display(), e))
            }
        }
    }
    Err(format!(
        "Failed to create a temp file next to {}: {}",
        target.display(),
        last_error.map(|e| e.to_string()).unwrap_or_default()
    ))
}

/// Writes `content` to `target` via a temporary file and a rename, so a reader
/// never observes a half-written file.
///
/// The temp name is unique per call. A shared one (`<target>.tmp`) looks
/// harmless but breaks under concurrent writers to the same target — which the
/// session snapshot does routinely: every writer truncates the same temp file,
/// so a rename can publish a blend of two payloads, and whoever renames second
/// fails with ENOENT because the first already moved it away.
pub fn atomic_write(target: &Path, content: &[u8]) -> Result<(), String> {
    // A fresh temp file gets default permissions; carry the existing file's over
    // so saving does not strip, say, the executable bit of a script. A new
    // target has nothing to carry. A target that exists but cannot be inspected
    // is an error, not something to paper over. A protected one is refused
    // before anything is written: the rename would replace it all the same on
    // macOS and Linux, and on Windows it fails. So the temp file is never
    // read-only, and Windows always lets it be deleted.
    let found = match fs::metadata(target) {
        Ok(meta) => {
            // Opening the file for writing (nothing is written or truncated)
            // asks the system itself whether the user may write it: no rule
            // here has to guess at owners, ACLs, Finder locks or volumes.
            // Only a regular file: opening a named pipe would wait for a reader.
            if meta.is_file() {
                if let Err(e) = fs::OpenOptions::new().write(true).open(target) {
                    if is_read_only_error(&e) {
                        return Err(READ_ONLY_FILE.to_string());
                    }
                }
            }
            Some(meta)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => return Err(format!("Failed to read permissions of {}: {}", target.display(), e)),
    };
    let (mut file, tmp_path) = create_temp_file(target)?;
    if let Err(e) = file.write_all(content) {
        // A write that fails halfway (a full disk) still leaves the file there.
        drop(file);
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to write temp file {}: {}", tmp_path.display(), e));
    }
    // On Unix through the handle (fchmod), so nothing can swap the file in
    // between. Windows keeps the path-based call it always used, once the file
    // is closed: SetFileAttributesW passes over attribute bits a new file
    // cannot take (compressed, cloud placeholders), where the handle-based
    // call gets the original's whole attribute mask.
    let permissions = found.as_ref().map(fs::Metadata::permissions);
    #[cfg(unix)]
    let set = permissions.map_or(Ok(()), |p| file.set_permissions(p));
    if let Some(found) = found.filter(fs::Metadata::is_file) {
        attributes::carry_over(target, &found, &file);
    }
    // Windows cannot rename a file that is still open.
    drop(file);
    #[cfg(not(unix))]
    let set = permissions.map_or(Ok(()), |p| fs::set_permissions(&tmp_path, p));
    if let Err(e) = set {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to set permissions on {}: {}", tmp_path.display(), e));
    }
    fs::rename(&tmp_path, target).map_err(|e| {
        // Leave no debris next to the user's file if the rename fails.
        let _ = fs::remove_file(&tmp_path);
        format!(
            "Failed to rename {} to {}: {}",
            tmp_path.display(),
            target.display(),
            e
        )
    })
}

/// Copies a file, and makes the folders for the copy.
///
/// What is at `to` already is replaced, never written over: it can be the same file as `from`, or one
/// that other backups have too under a second name (a hard link), and `fs::copy` would empty it
/// everywhere. Gives the size of the copy: the file may have changed since it was looked at.
pub fn copy(from: &Path, to: &Path) -> Result<u64, String> {
    let failed = |e: std::io::Error| format!("Failed to copy {} to {}: {}", from.display(), to.display(), e);
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(failed)?;
    }
    if fs::symlink_metadata(to).is_err() {
        // Straight there: this way some file systems share the content instead of writing it again.
        return fs::copy(from, to).map_err(|e| {
            let _ = fs::remove_file(to);
            failed(e)
        });
    }
    let (file, tmp_path) = create_temp_file(to)?;
    drop(file);
    fs::copy(from, &tmp_path).and_then(|size| fs::rename(&tmp_path, to).map(|()| size)).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        failed(e)
    })
}

/// Gives a file a second name, or copies it where the file system has only one for each. True if the
/// two are one file. An error if the file has not the size that it should: up to version 0.2.90 a
/// backup could be emptied, and the next ones must not have it.
pub fn link_or_copy(from: &Path, to: &Path, size: Option<u64>) -> Result<bool, String> {
    let found = fs::metadata(from).map_err(|e| format!("Failed to read {}: {}", from.display(), e))?.len();
    if size.is_some_and(|size| size != found) {
        return Err(format!("{} has another size", from.display()));
    }
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    if fs::hard_link(from, to).is_ok() {
        return Ok(true);
    }
    copy(from, to).map(|_| false)
}

/// The error of a backup that has not all the file.
pub const DAMAGED_COPY: &str = "DAMAGED_COPY";

/// Puts a file back as it is in a backup, byte for byte, with its folders if they are gone. `size` is what
/// the backup says of it: up to version 0.2.90 a copy could be emptied, and it must not take the place of a
/// good file.
pub fn restore(from: &Path, to: &Path, size: Option<u64>) -> Result<(), String> {
    let content = fs::read(from).map_err(|e| format!("Failed to read {}: {}", from.display(), e))?;
    if size.is_some_and(|size| size != content.len() as u64) {
        return Err(DAMAGED_COPY.to_owned());
    }
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder).map_err(|e| format!("Failed to create directory: {e}"))?;
    }
    atomic_write(to, &content)
}

/// A file of a folder, by its path from there with forward slashes.
#[derive(Debug, Serialize, Clone, PartialEq, Eq)]
pub struct VaultFile {
    pub key: String,
    pub size: u64,
    #[serde(rename = "modifiedAt")]
    pub modified_at: u64,
}

/// Every file of a folder, down to the last one, by key. The hidden ones are left out, with what
/// Lettera keeps in `.lettera`, and so are the folders of the developers' tools. The links are not
/// followed: one could lead back up, for ever, or out of the folder.
pub fn all_files(root: &Path) -> Result<Vec<VaultFile>, String> {
    walk(root, Err)
}

/// As [`all_files`], but a folder in it that cannot be read is left out: for who copies what there is,
/// and not for who takes a file that is missing for one that was deleted.
pub fn readable_files(root: &Path) -> Result<Vec<VaultFile>, String> {
    fs::read_dir(root).map_err(|e| format!("Failed to read directory: {e}"))?;
    walk(root, |_| Ok(()))
}

fn walk(root: &Path, unreadable: impl Fn(String) -> Result<(), String>) -> Result<Vec<VaultFile>, String> {
    let mut found = Vec::new();
    let mut folders = vec![(root.to_owned(), String::new())];
    while let Some((folder, prefix)) = folders.pop() {
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) => {
                unreadable(format!("Failed to read directory: {e}"))?;
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(e) => {
                    unreadable(format!("Failed to read entry: {e}"))?;
                    continue;
                }
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') || name == "node_modules" || name == "target" {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(entry.path()) else { continue };
            let key = format!("{prefix}{name}");
            if metadata.is_dir() {
                folders.push((entry.path(), format!("{key}/")));
            } else if metadata.is_file() {
                let modified = metadata.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok());
                found.push(VaultFile {
                    key,
                    size: metadata.len(),
                    modified_at: modified.map_or(0, |d| d.as_millis() as u64),
                });
            }
        }
    }
    found.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(found)
}

/// Largest file that is loaded into memory to be opened or imported.
pub const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;

/// Reads a whole file, or fails with `FILE_TOO_LARGE` before loading it.
pub fn read_capped(path: &Path) -> Result<Vec<u8>, String> {
    let failed = |e| format!("Failed to read file {}: {}", path.display(), e);
    if fs::metadata(path).map_err(failed)?.len() > MAX_FILE_BYTES {
        return Err("FILE_TOO_LARGE".to_string());
    }
    fs::read(path).map_err(failed)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn a_preview_has_the_first_two_lines() {
        let folder = tempdir().unwrap();
        let of = |text: &str| {
            let path = folder.path().join("uno.md");
            fs::write(&path, text).unwrap();
            preview(&path)
        };
        assert_eq!(of("---\ntitle: a --- b\n---\n\n# Uno\n\ndue\ntre").as_deref(), Some("Uno\ndue"));
        assert_eq!(of("---\n\nuno").as_deref(), Some("uno"));
        assert_eq!(of("\n---\n"), None);
        // The end of what is read is in the middle of a letter.
        assert_eq!(of(&format!("a{}", "è".repeat(400))), Some(format!("a{}", "è".repeat(249))));
        let files = read_folder(folder.path(), 0).unwrap();
        assert_eq!(files[0].size, Some(801));
    }

    #[test]
    fn a_file_that_cannot_be_deleted_is_not_for_want_of_a_trash() {
        let folder = tempdir().unwrap();
        assert!(can_delete(&folder.path().join("manca.md")).is_err());
        fs::write(folder.path().join("uno.md"), "uno").unwrap();
        assert!(can_delete(&folder.path().join("uno.md")).is_ok());
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_that_cannot_be_read_does_not_hide_the_others() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempdir().unwrap();
        fs::write(folder.path().join("uno.md"), "uno").unwrap();
        let closed = folder.path().join("chiusa");
        fs::create_dir(&closed).unwrap();
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000)).unwrap();
        // Who is root reads everything.
        let is_root = fs::read_dir(&closed).is_ok();
        let (all, readable) = (all_files(folder.path()), readable_files(folder.path()));
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(all.is_err(), !is_root);
        assert_eq!(readable.unwrap().iter().map(|file| file.key.as_str()).collect::<Vec<_>>(), ["uno.md"]);
        assert!(readable_files(&folder.path().join("manca")).is_err());
    }

    #[test]
    fn a_file_comes_back_from_a_backup_only_if_it_is_whole() {
        let folder = tempfile::tempdir().unwrap();
        let (copy, file) = (folder.path().join("copia.txt"), folder.path().join("libro/uno.txt"));
        // Not UTF-8, and its folder is gone.
        fs::write(&copy, b"perch\xe9").unwrap();
        restore(&copy, &file, Some(6)).unwrap();
        assert_eq!(fs::read(&file).unwrap(), b"perch\xe9");
        fs::write(&copy, "").unwrap();
        assert_eq!(restore(&copy, &file, Some(6)), Err(DAMAGED_COPY.to_owned()));
        assert_eq!(fs::read(&file).unwrap(), b"perch\xe9");
    }

    #[test]
    fn a_copy_never_writes_through_a_file_that_is_there() {
        let dir = tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        let read = |name: &str| fs::read_to_string(path(name)).unwrap();
        fs::write(path("vault.md"), "di oggi").unwrap();
        copy(&path("vault.md"), &path("1/uno.md")).unwrap();
        fs::write(path("vault.md"), "di domani").unwrap();
        // The second backup has the same file under another name.
        assert_eq!(link_or_copy(&path("1/uno.md"), &path("2/uno.md"), Some(7)), Ok(true));
        // Made again in the same minute: from itself to itself.
        assert_eq!(link_or_copy(&path("2/uno.md"), &path("2/uno.md"), None), Ok(false));
        assert_eq!((read("1/uno.md"), read("2/uno.md")), ("di oggi".into(), "di oggi".into()));
        // And with the file changed meanwhile: the first backup keeps its own.
        fs::remove_file(path("2/uno.md")).unwrap();
        assert!(link_or_copy(&path("1/uno.md"), &path("2/uno.md"), Some(0)).is_err());
        link_or_copy(&path("1/uno.md"), &path("2/uno.md"), None).unwrap();
        copy(&path("vault.md"), &path("2/uno.md")).unwrap();
        assert_eq!((read("1/uno.md"), read("2/uno.md")), ("di oggi".into(), "di domani".into()));
        assert!(copy(&path("manca.md"), &path("2/uno.md")).is_err());
        assert_eq!(read("2/uno.md"), "di domani");
        assert_eq!(fs::read_dir(path("2")).unwrap().count(), 1, "no debris");
    }

    #[test]
    fn all_the_files_of_a_folder() {
        let dir = tempdir().unwrap();
        for name in ["uno.md", "a/due.md", "a/b/tre.txt", ".lettera/history/uno.md", "node_modules/x.md"] {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, name).unwrap();
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path(), dir.path().join("a/su")).unwrap();
        let files = all_files(dir.path()).unwrap();
        let keys: Vec<_> = files.iter().map(|file| (file.key.as_str(), file.size)).collect();
        assert_eq!(keys, [("a/b/tre.txt", 11), ("a/due.md", 8), ("uno.md", 6)]);
        assert!(files[0].modified_at > 0);
    }

    #[test]
    fn renaming_never_writes_over_another_file() {
        let dir = tempdir().unwrap();
        let path = |name: &str| dir.path().join(name);
        fs::write(path("uno.md"), "uno").unwrap();
        fs::write(path("due.md"), "due").unwrap();
        fs::create_dir(path("cartella")).unwrap();
        fs::write(path("cartella/uno.md"), "altro").unwrap();

        assert_eq!(rename(&path("uno.md"), &path("due.md")), Err(FILE_EXISTS.into()));
        assert_eq!(rename(&path("uno.md"), &path("cartella/uno.md")), Err(FILE_EXISTS.into()));
        assert_eq!(rename(&path("uno.md"), &path("cartella")), Err(FILE_EXISTS.into()));
        assert_eq!(fs::read_to_string(path("due.md")).unwrap(), "due");
        assert_eq!(fs::read_to_string(path("cartella/uno.md")).unwrap(), "altro");

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(path("due.md"), path("link.md")).unwrap();
            assert_eq!(rename(&path("link.md"), &path("due.md")), Err(FILE_EXISTS.into()));
            assert_eq!(rename(&path("due.md"), &path("link.md")), Err(FILE_EXISTS.into()));
        }

        rename(&path("uno.md"), &path("Uno.md")).unwrap();
        rename(&path("Uno.md"), &path("cartella/tre.md")).unwrap();
        assert_eq!(fs::read_to_string(path("cartella/tre.md")).unwrap(), "uno");
        assert!(rename(&path("manca"), &path("altro")).is_err());
    }

    #[test]
    fn atomic_write_survives_concurrent_writers() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("session.json");
        let contents: Vec<String> = (0..8).map(|i| format!("{{\"n\":{}}}", i)).collect();

        let errors: Vec<String> = std::thread::scope(|scope| {
            let handles: Vec<_> = contents
                .iter()
                .map(|c| {
                    let target = target.clone();
                    scope.spawn(move || atomic_write(&target, c.as_bytes()))
                })
                .collect();
            handles
                .into_iter()
                .filter_map(|h| h.join().unwrap().err())
                .collect()
        });

        assert!(errors.is_empty(), "concurrent writers failed: {:?}", errors);

        // Whatever won the race must be one whole value, never a mix of two.
        let written = fs::read_to_string(&target).unwrap();
        assert!(contents.contains(&written), "corrupted content: {:?}", written);

        // No temp file may survive a successful write.
        let leftovers: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .filter(|n| n.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temp files left behind: {:?}", leftovers);
    }

    #[cfg(unix)]
    #[test]
    fn atomic_write_keeps_the_permissions_of_an_existing_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempdir().unwrap();
        let target = dir.path().join("run.sh");
        fs::write(&target, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();

        atomic_write(&target, b"#!/bin/sh\necho hi\n").unwrap();

        assert_eq!(fs::read(&target).unwrap(), b"#!/bin/sh\necho hi\n");
        let mode = fs::metadata(&target).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o755);
    }

    fn set_read_only(path: &Path, read_only: bool) {
        let mut permissions = fs::metadata(path).unwrap().permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(read_only);
        fs::set_permissions(path, permissions).unwrap();
    }

    fn temp_files_in(dir: &Path) -> Vec<String> {
        fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok().map(|e| e.file_name().to_string_lossy().into_owned()))
            .filter(|n| n.ends_with(".tmp"))
            .collect()
    }

    // On macOS and Linux the rename would replace a read-only file without a
    // word; on Windows it fails, and used to leave the temp file behind.
    #[test]
    fn atomic_write_refuses_a_read_only_file_and_leaves_no_temp() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("protetto.md");
        fs::write(&target, "originale").unwrap();
        set_read_only(&target, true);
        // Some users write past the permissions (root, for one): nothing to test then.
        if fs::OpenOptions::new().write(true).open(&target).is_ok() {
            set_read_only(&target, false);
            eprintln!("skipped: this user can write read-only files");
            return;
        }

        let result = atomic_write(&target, b"nuovo");

        // Writable again before the checks, so the temp dir can go on Windows too.
        set_read_only(&target, false);
        assert_eq!(result, Err("READ_ONLY_FILE".to_string()));
        assert_eq!(fs::read_to_string(&target).unwrap(), "originale");
        assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
    }

    // The temp name is predictable: whoever can write in the folder could plant
    // a link there, and a write through it would land on the link's target.
    #[cfg(unix)]
    #[test]
    fn atomic_write_does_not_follow_a_link_planted_at_the_temp_name() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("doc.md");
        let victim = dir.path().join("vittima.txt");
        fs::write(&target, "vecchio").unwrap();
        fs::write(&victim, "intatto").unwrap();
        // Enough links that the tests writing in parallel cannot use up the
        // range before this write starts, which would make the test pass vacuously.
        let next = TMP_SEQ.load(Ordering::Relaxed);
        let planted: Vec<PathBuf> = (next..next + 256)
            .map(|n| {
                PathBuf::from(format!(
                    "{}.{}.{}.tmp",
                    target.display(),
                    std::process::id(),
                    n
                ))
            })
            .collect();
        for link in &planted {
            std::os::unix::fs::symlink(&victim, link).unwrap();
        }

        let result = atomic_write(&target, b"nuovo");

        for link in &planted {
            let _ = fs::remove_file(link);
        }
        assert_eq!(result, Ok(()));
        assert_eq!(fs::read_to_string(&victim).unwrap(), "intatto");
        assert_eq!(fs::read_to_string(&target).unwrap(), "nuovo");
        assert!(!fs::symlink_metadata(&target).unwrap().file_type().is_symlink());
    }

    // Opening a named pipe for writing waits for a reader: the save would hang.
    #[cfg(unix)]
    #[test]
    fn atomic_write_does_not_wait_on_a_named_pipe() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("tubo.md");
        match std::process::Command::new("mkfifo").arg(&target).status() {
            Ok(status) if status.success() => {}
            _ => {
                eprintln!("skipped: mkfifo is not available");
                return;
            }
        }

        let (done, finished) = std::sync::mpsc::channel();
        let path = target.clone();
        std::thread::spawn(move || {
            let _ = done.send(atomic_write(&path, b"testo"));
        });
        let result = finished
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("atomic_write is stuck on the pipe");

        assert_eq!(result, Ok(()));
        assert_eq!(fs::read_to_string(&target).unwrap(), "testo");
    }

    #[test]
    fn a_read_only_volume_counts_as_read_only() {
        // EROFS on macOS and Linux, ERROR_WRITE_PROTECT on Windows.
        #[cfg(not(windows))]
        let read_only_volume = std::io::Error::from_raw_os_error(30);
        #[cfg(windows)]
        let read_only_volume = std::io::Error::from_raw_os_error(19);

        assert!(is_read_only_error(&read_only_volume));
        assert!(is_read_only_error(&std::io::Error::from(std::io::ErrorKind::PermissionDenied)));
        assert!(!is_read_only_error(&std::io::Error::from(std::io::ErrorKind::NotFound)));
    }

    #[cfg(target_os = "macos")]
    fn chflags(flags: &str, path: &Path) {
        let status = std::process::Command::new("/usr/bin/chflags")
            .arg(flags)
            .arg(path)
            .status()
            .unwrap();
        assert!(status.success(), "chflags {} failed", flags);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn atomic_write_refuses_a_file_locked_in_the_finder() {
        let dir = tempdir().unwrap();
        let target = dir.path().join("bloccato.md");
        fs::write(&target, "originale").unwrap();
        chflags("uchg", &target);

        let result = atomic_write(&target, b"nuovo");

        chflags("nouchg", &target);
        assert_eq!(result, Err("READ_ONLY_FILE".to_string()));
        assert_eq!(fs::read_to_string(&target).unwrap(), "originale");
        assert_eq!(temp_files_in(dir.path()), Vec::<String>::new());
    }

    #[test]
    fn read_dir_lists_folders_first_then_names_ignoring_case() {
        let dir = tempdir().unwrap();
        fs::write(dir.path().join("beta.md"), "b").unwrap();
        fs::write(dir.path().join("Alpha.md"), "a").unwrap();
        fs::create_dir(dir.path().join("zeta")).unwrap();
        fs::write(dir.path().join("zeta").join("inner.md"), "i").unwrap();
        fs::write(dir.path().join(".hidden"), "h").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(dir.path().join("zeta"), dir.path().join("link")).unwrap();

        let entries = read_folder(dir.path(), 3).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        #[cfg(unix)]
        assert_eq!(names, ["link", "zeta", "Alpha.md", "beta.md"]);
        #[cfg(not(unix))]
        assert_eq!(names, ["zeta", "Alpha.md", "beta.md"]);

        for entry in &entries {
            if entry.is_directory {
                assert!(entry.modified_at.is_none());
                assert_eq!(entry.children.as_ref().unwrap().len(), 1);
            } else {
                assert!(entry.modified_at.is_some(), "{} has no date", entry.name);
            }
        }
    }
}
