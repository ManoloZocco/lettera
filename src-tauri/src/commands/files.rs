use super::text_codec::{decode_text, encode_text, DecodedText, TextEncoding};
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use base64::{Engine as _, engine::general_purpose};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use once_cell::sync::Lazy;

static TRUSTED_SCOPES: Lazy<Arc<Mutex<HashSet<PathBuf>>>> = Lazy::new(|| {
    Arc::new(Mutex::new(HashSet::new()))
});

pub fn add_trusted_scope(path: PathBuf) {
    if let Ok(mut scopes) = TRUSTED_SCOPES.lock() {
        if let Ok(canonical) = path.canonicalize() {
            scopes.insert(canonical);
        } else if let (Some(parent), Some(name)) = (path.parent(), path.file_name()) {
            // A save target that does not exist yet: canonicalize its folder,
            // the way validate_path does, or a symlinked parent never matches.
            match parent.canonicalize() {
                Ok(canonical_parent) => scopes.insert(canonical_parent.join(name)),
                Err(_) => scopes.insert(path),
            };
        } else {
            scopes.insert(path);
        }
    }
}

pub fn is_path_trusted(path: &Path) -> bool {
    let canonical_path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    
    if let Ok(scopes) = TRUSTED_SCOPES.lock() {
        for scope in scopes.iter() {
            if canonical_path.starts_with(scope) {
                return true;
            }
        }
    }
    false
}

#[derive(Debug, Serialize, Clone)]
pub struct FileEntry {
    pub name: String,
    pub path: String,
    #[serde(rename = "isDirectory")]
    pub is_directory: bool,
    pub children: Option<Vec<FileEntry>>,
    #[serde(rename = "modifiedAt")]
    pub modified_at: Option<u64>,
}

// ── Path sandboxing ───────────────────────────────────────
// Reject paths that are not within a trusted scope.

pub(super) fn validate_path(path: &str) -> Result<PathBuf, String> {
    let p = PathBuf::from(path);
    
    // If the path exists, we can canonicalize it directly.
    // If not, we try to canonicalize the parent directory.
    // This is necessary for write operations on new files.
    let canonical = if p.exists() {
        p.canonicalize().map_err(|e| format!("Invalid path: {}", e))?
    } else {
        match p.parent() {
            Some(parent) if parent.exists() => {
                let canonical_parent = parent.canonicalize().map_err(|e| format!("Invalid parent path: {}", e))?;
                match p.file_name() {
                    Some(name) => canonical_parent.join(name),
                    None => canonical_parent,
                }
            }
            _ => {
                // If the parent doesn't exist either, we can't easily canonicalize.
                // For security, we reject paths that we can't verify.
                return Err(format!("Invalid path: {} (parent does not exist)", path));
            }
        }
    };

    if is_path_trusted(&canonical) {
        return Ok(canonical);
    }

    Err("Security Error: Path is not within a trusted scope. Please open the folder first.".to_string())
}

/// Validate a path for write/delete operations (must be within a trusted scope)
pub(crate) fn validate_write_path(path: &str) -> Result<PathBuf, String> {
    validate_path(path)
}

/// Validate a path whose parent directories do not exist yet.
///
/// `validate_path` canonicalizes, which needs the parent to be there already:
/// fine for writing a file into a folder that exists, useless for creating
/// `backup/2026-09-05_1432/capitoli/` from nothing. This walks up to the
/// nearest ancestor that does exist, checks *that* against the trusted scopes,
/// and rebuilds the rest on top of it.
///
/// A `..` anywhere is refused outright rather than resolved: on a path that
/// does not exist there is nothing to canonicalize it against, so the only
/// safe answer is no.
fn validate_new_path(path: &str) -> Result<PathBuf, String> {
    use std::path::Component;

    let p = PathBuf::from(path);
    if p.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err("Security Error: Path contains a parent-directory segment.".to_string());
    }

    let mut ancestor = p.parent();
    while let Some(dir) = ancestor {
        if dir.exists() {
            let canonical = dir
                .canonicalize()
                .map_err(|e| format!("Invalid path: {}", e))?;
            if !is_path_trusted(&canonical) {
                return Err(
                    "Security Error: Path is not within a trusted scope. Please open the folder first."
                        .to_string(),
                );
            }
            let rest = p
                .strip_prefix(dir)
                .map_err(|_| format!("Invalid path: {}", path))?;
            return Ok(canonical.join(rest));
        }
        ancestor = dir.parent();
    }

    Err(format!("Invalid path: {} (no existing ancestor)", path))
}

/// Mark a folder as one the user has opened, unlocking file access inside it.
///
/// The frontend chooses the path, so this is not a boundary against a hostile
/// webview — anything able to run script in the window could trust `/` and read
/// what it liked. What stops that is the CSP (`script-src 'self'`), which keeps
/// injected markup from executing. This scope list is the layer below: it keeps
/// the app itself from touching files outside the folders the user opened, so a
/// path bug cannot quietly reach the rest of the disk.
#[tauri::command]
pub fn register_trusted_scope(path: String) -> Result<(), String> {
    add_trusted_scope(PathBuf::from(path));
    Ok(())
}

#[tauri::command]
pub async fn read_directory(path: String) -> Result<Vec<FileEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_path(&path)?;
        if !validated.is_dir() {
            return Err(format!("Not a directory: {}", path));
        }
        read_dir_recursive(&validated, 0, 3)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

fn read_dir_recursive(path: &Path, depth: usize, max_depth: usize) -> Result<Vec<FileEntry>, String> {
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
        let children = if is_dir && depth < max_depth {
            Some(read_dir_recursive(&entry_path, depth + 1, max_depth).unwrap_or_default())
        } else if is_dir {
            Some(Vec::new())
        } else {
            None
        };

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
        });
    }

    // Sort: directories first, then alphabetically. The cached key lowercases
    // each name once, instead of twice per comparison.
    entries.sort_by_cached_key(|e| (!e.is_directory, e.name.to_lowercase()));

    Ok(entries)
}

#[tauri::command]
pub async fn read_file(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_path(&path)?;
        fs::read_to_string(&validated)
            .map_err(|e| format!("Failed to read file {}: {}", path, e))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn write_file(path: String, content: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_write_path(&path)?;
        fs::write(&validated, &content)
            .map_err(|e| format!("Failed to write file {}: {}", path, e))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn create_file(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_write_path(&path)?;
        if validated.exists() {
            return Err(format!("File already exists: {}", path));
        }
        fs::write(&validated, "")
            .map_err(|e| format!("Failed to create file {}: {}", path, e))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn read_image_base64(path: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_path(&path)?;
        if !validated.exists() {
            return Err(format!("File not found: {}", path));
        }

        let ext = validated
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_lowercase();

        let mime = match ext.as_str() {
            "png" => "image/png",
            "jpg" | "jpeg" => "image/jpeg",
            "gif" => "image/gif",
            "svg" => "image/svg+xml",
            "webp" => "image/webp",
            "bmp" => "image/bmp",
            "ico" => "image/x-icon",
            "avif" => "image/avif",
            _ => return Err(format!("Unsupported image format: {}", ext)),
        };

        let bytes = fs::read(&validated)
            .map_err(|e| format!("Failed to read image {}: {}", path, e))?;
        let b64 = general_purpose::STANDARD.encode(&bytes);

        Ok(format!("data:{};base64,{}", mime, b64))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn write_binary_file(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let path = request.headers().get("path").and_then(|p| p.to_str().ok()).ok_or("The path is missing")?;
    let path = percent_encoding::percent_decode_str(path)
        .decode_utf8()
        .map_err(|e| format!("Invalid path: {}", e))?
        .into_owned();
    let data = match request.body() {
        tauri::ipc::InvokeBody::Raw(bytes) => bytes.clone(),
        // Where the webview cannot send bytes, Tauri turns them into a list of numbers.
        tauri::ipc::InvokeBody::Json(list) => {
            serde_json::from_value(list.clone()).map_err(|e| format!("Invalid data: {}", e))?
        }
    };
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_write_path(&path)?;
        fs::write(&validated, &data)
            .map_err(|e| format!("Failed to write binary file {}: {}", path, e))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn create_directory(path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = if PathBuf::from(&path).exists() {
            validate_write_path(&path)?
        } else {
            validate_new_path(&path)?
        };
        fs::create_dir_all(&validated)
            .map_err(|e| format!("Failed to create directory {}: {}", path, e))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn rename_path(old_path: String, new_path: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated_old = validate_write_path(&old_path)?;
        let validated_new = validate_write_path(&new_path)?;
        fs::rename(&validated_old, &validated_new)
            .map_err(|e| format!("Failed to rename {} to {}: {}", old_path, new_path, e))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

/// Moves a path to the OS trash so the user can recover it. Falls back to
/// permanent removal only when the platform trash is unavailable.
/// Pass `permanently: true` for internal cleanup (e.g. backup retention)
/// that should not clutter the user's trash.
#[tauri::command]
pub async fn delete_path(path: String, permanently: Option<bool>) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_write_path(&path)?;
        let remove_permanently = |p: &std::path::Path| {
            if p.is_dir() {
                fs::remove_dir_all(p)
                    .map_err(|e| format!("Failed to delete directory {}: {}", path, e))
            } else {
                fs::remove_file(p).map_err(|e| format!("Failed to delete file {}: {}", path, e))
            }
        };

        if permanently.unwrap_or(false) {
            return remove_permanently(&validated);
        }

        match trash::delete(&validated) {
            Ok(()) => Ok(()),
            // Trash unavailable (e.g. headless/odd mount) — fall back so the
            // user's explicit delete still succeeds.
            Err(_) => remove_permanently(&validated),
        }
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

/// Distinguishes the temp files of concurrent writers within this process.
static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// The error for an existing file the user cannot write; the frontend tells
/// them it is read-only.
const READ_ONLY_FILE: &str = "READ_ONLY_FILE";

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
pub(super) fn atomic_write(target: &Path, content: &[u8]) -> Result<(), String> {
    // A fresh temp file gets default permissions; carry the existing file's over
    // so saving does not strip, say, the executable bit of a script. A new
    // target has nothing to carry. A target that exists but cannot be inspected
    // is an error, not something to paper over. A protected one is refused
    // before anything is written: the rename would replace it all the same on
    // macOS and Linux, and on Windows it fails. So the temp file is never
    // read-only, and Windows always lets it be deleted.
    let permissions = match fs::metadata(target) {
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
            Some(meta.permissions())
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
    #[cfg(unix)]
    let set = permissions.map_or(Ok(()), |p| file.set_permissions(p));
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

#[tauri::command]
pub async fn atomic_write_file(path: String, content: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_write_path(&path)?;
        atomic_write(&validated, content.as_bytes())
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

/// Largest file that is loaded into memory to be opened or imported.
pub(super) const MAX_FILE_BYTES: u64 = 50 * 1024 * 1024;

/// Reads a whole file, or fails with `FILE_TOO_LARGE` before loading it.
pub(super) fn read_capped(path: &Path) -> Result<Vec<u8>, String> {
    let failed = |e| format!("Failed to read file {}: {}", path.display(), e);
    if fs::metadata(path).map_err(failed)?.len() > MAX_FILE_BYTES {
        return Err("FILE_TOO_LARGE".to_string());
    }
    fs::read(path).map_err(failed)
}

/// Reads a source/plain-text file verbatim and reports the encoding it was
/// stored in, so `write_text_file` can put it back byte-for-byte.
#[tauri::command]
pub async fn read_text_file(path: String) -> Result<DecodedText, String> {
    tauri::async_runtime::spawn_blocking(move || {
        decode_text(&read_capped(&validate_path(&path)?)?)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn write_text_file(
    path: String,
    text: String,
    encoding: TextEncoding,
    bom: bool,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_write_path(&path)?;
        let bytes = encode_text(&text, encoding, bom)?;
        atomic_write(&validated, &bytes)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn file_exists(path: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_path(&path)?;
        Ok(validated.exists())
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

/// Last-modified time in milliseconds since the Unix epoch.
/// Used by the frontend to detect files changed outside the editor.
#[tauri::command]
pub async fn get_file_mtime(path: String) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_path(&path)?;
        let metadata = fs::metadata(&validated)
            .map_err(|e| format!("Failed to get metadata for {}: {}", path, e))?;
        let modified = metadata
            .modified()
            .map_err(|e| format!("Failed to get mtime for {}: {}", path, e))?;
        modified
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .map_err(|e| format!("Invalid mtime for {}: {}", path, e))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn get_file_size(path: String) -> Result<u64, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_path(&path)?;
        let metadata = fs::metadata(&validated)
            .map_err(|e| format!("Failed to get file size for {}: {}", path, e))?;
        Ok(metadata.len())
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub fn reveal_path(path: String) -> Result<(), String> {
    let validated = validate_path(&path)?;
    
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(validated)
            .spawn()
            .map_err(|e| format!("Failed to open file manager: {}", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg("/select,")
            .arg(validated)
            .spawn()
            .map_err(|e| format!("Failed to open file manager: {}", e))?;
    }

    #[cfg(target_os = "linux")]
    {
        if let Some(parent) = validated.parent() {
            std::process::Command::new("xdg-open")
                .arg(parent)
                .spawn()
                .map_err(|e| format!("Failed to open file manager: {}", e))?;
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn get_file_previews(paths: Vec<String>) -> Result<std::collections::HashMap<String, String>, String> {
    tauri::async_runtime::spawn_blocking(move || get_file_previews_sync(paths))
        .await
        .map_err(|e| e.to_string())?
}

fn get_file_previews_sync(paths: Vec<String>) -> Result<std::collections::HashMap<String, String>, String> {
    use std::io::Read;
    let mut result = std::collections::HashMap::new();

    for path_str in &paths {
        let path = match validate_path(path_str) {
            Ok(p) => p,
            Err(_) => continue,
        };

        if !crate::document_formats::is_text_document(&path) {
            continue;
        }

        // Read first 500 bytes
        let mut file = match fs::File::open(&path) {
            Ok(f) => f,
            Err(_) => continue,
        };
        let mut buf = vec![0u8; 500];
        let n = file.read(&mut buf).unwrap_or(0);
        buf.truncate(n);

        let text = String::from_utf8_lossy(&buf);

        // Skip YAML frontmatter
        // `end` is relative to the text after the opening fence, so the body
        // starts three bytes further on — past the closing fence itself.
        let content = if let Some(after_open) = text.strip_prefix("---") {
            match after_open.find("---") {
                Some(end) => &after_open[end + 3..],
                None => &text[..],
            }
        } else {
            &text[..]
        };

        // Extract first 2 non-empty meaningful lines
        let lines: Vec<&str> = content
            .lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty() && *l != "---" && *l != "```")
            .map(|l| {
                // Strip markdown heading markers
                let stripped = l.trim_start_matches('#').trim();
                if stripped.is_empty() { l } else { stripped }
            })
            .take(2)
            .collect();

        if !lines.is_empty() {
            result.insert(path_str.clone(), lines.join("\n"));
        }
    }

    Ok(result)
}

#[tauri::command]
pub fn get_pending_open_files() -> Vec<String> {
    crate::get_pending_open_files_internal()
}

/// Validate a URL before handing it to an OS-level opener.
///
/// Enforces an allow-list of safe schemes (http/https/mailto) and rejects any
/// string carrying characters that never appear unencoded in a legitimate URL
/// (ASCII control chars, whitespace, and the RFC 3986 "unsafe" set). This last
/// check is the defense against shell-metacharacter injection on platforms
/// whose opener could re-parse the argument (e.g. Windows `start`). Note that
/// `&` is intentionally allowed: it is legal in query strings, and injection is
/// prevented structurally by never passing the URL through a shell.
pub fn validate_external_url(url: &str) -> Result<(), String> {
    // Reject characters that must be percent-encoded in a valid URL. Their
    // presence indicates either a malformed URL or an injection attempt.
    if url.chars().any(|c| {
        c.is_control()
            || c == ' '
            || matches!(c, '"' | '<' | '>' | '\\' | '^' | '`' | '{' | '}' | '|')
    }) {
        return Err("URL contains illegal characters".to_string());
    }

    let parsed = url::Url::parse(url).map_err(|_| "Invalid URL".to_string())?;

    match parsed.scheme() {
        "http" | "https" | "mailto" => Ok(()),
        _ => Err("Only http, https, and mailto links are allowed".to_string()),
    }
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    validate_external_url(&url)?;

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open URL on macOS: {}", e))?;
    }

    #[cfg(target_os = "windows")]
    {
        // Use rundll32's FileProtocolHandler instead of `cmd /c start`: it
        // receives the URL as a single argv entry with no shell re-parsing,
        // eliminating the `&`/`|`/`^` command-injection vector.
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .spawn()
            .map_err(|e| format!("Failed to open URL on Windows: {}", e))?;
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        std::process::Command::new("xdg-open")
            .arg(&url)
            .spawn()
            .map_err(|e| format!("Failed to open URL on Linux: {}", e))?;
    }

    Ok(())
}

// ── Vault walking and snapshot plumbing ───────────────────

/// One file inside the vault, named by the key every device knows it by.
#[derive(Debug, Serialize, Clone)]
pub struct VaultFileEntry {
    /// Path relative to the vault root, with forward slashes.
    pub key: String,
    pub size: u64,
    #[serde(rename = "modifiedAt")]
    pub modified_at: u64,
}

/// Every file in the vault, walked to the bottom.
///
/// `read_directory` stops at three levels and feeds the sidebar; sync and
/// backup need the whole thing, so they come here instead. Hidden entries are
/// skipped, Lettera's own `.lettera/` included: history and parked content are
/// per-device and have no business travelling or landing in a snapshot.
#[tauri::command]
pub async fn list_vault_files(root: String) -> Result<Vec<VaultFileEntry>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_path(&root)?;
        if !validated.is_dir() {
            return Err(format!("Not a directory: {}", root));
        }

        let mut entries = Vec::new();
        walk_vault(&validated, &validated, &mut entries)?;
        entries.sort_by(|a: &VaultFileEntry, b: &VaultFileEntry| a.key.cmp(&b.key));
        Ok(entries)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

fn walk_vault(root: &Path, dir: &Path, out: &mut Vec<VaultFileEntry>) -> Result<(), String> {
    let read_dir = fs::read_dir(dir).map_err(|e| format!("Failed to read directory: {}", e))?;

    for entry in read_dir {
        let entry = entry.map_err(|e| format!("Failed to read entry: {}", e))?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || name == "node_modules" || name == "target" {
            continue;
        }

        let path = entry.path();
        // Symlinks are not followed: a link pointing back up the tree would
        // walk forever, and one pointing outside would quietly widen the vault.
        let metadata = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };

        if metadata.is_dir() {
            walk_vault(root, &path, out)?;
        } else if metadata.is_file() {
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let key = relative
                .components()
                .map(|c| c.as_os_str().to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join("/");

            out.push(VaultFileEntry {
                key,
                size: metadata.len(),
                modified_at: metadata
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
            });
        }
    }

    Ok(())
}

/// Copy a file, creating the destination directory when it is missing.
#[tauri::command]
pub async fn copy_file(source: String, destination: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let from = validate_path(&source)?;
        let to = validate_new_path(&destination)?;

        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {}", e))?;
        }

        fs::copy(&from, &to).map_err(|e| format!("Failed to copy file: {}", e))?;
        Ok(())
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

/// Hard-link a file, falling back to a copy when the filesystem refuses.
///
/// This is what makes an incremental snapshot cheap: a file that has not
/// changed since the last one costs a directory entry instead of a second
/// copy. Filesystems that have no hard links (exFAT, most network shares) fall
/// back to copying, so a snapshot is never lost over an optimisation.
#[tauri::command]
pub async fn hard_link_file(source: String, destination: String) -> Result<bool, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let from = validate_path(&source)?;
        let to = validate_new_path(&destination)?;

        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("Failed to create directory: {}", e))?;
        }

        match fs::hard_link(&from, &to) {
            Ok(()) => Ok(true),
            Err(_) => {
                fs::copy(&from, &to).map_err(|e| format!("Failed to copy file: {}", e))?;
                Ok(false)
            }
        }
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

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
    fn previews_cover_every_markdown_spelling_and_plain_text() {
        let dir = tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        add_trusted_scope(root.clone());
        let names = ["a.md", "b.mdx", "c.mdown", "d.MKD", "e.text", "f.py"];
        let paths: Vec<String> = names
            .iter()
            .map(|name| {
                let path = root.join(name);
                fs::write(&path, "# Titolo\nPrima riga\n").unwrap();
                path.to_string_lossy().into_owned()
            })
            .collect();

        let previews = get_file_previews_sync(paths.clone()).unwrap();

        let with_preview: Vec<&str> = names
            .iter()
            .zip(&paths)
            .filter(|(_, path)| previews.contains_key(*path))
            .map(|(name, _)| *name)
            .collect();
        assert_eq!(
            with_preview,
            ["a.md", "b.mdx", "c.mdown", "d.MKD", "e.text"]
        );
        assert_eq!(previews[&paths[2]], "Titolo\nPrima riga");
    }

    // The write commands canonicalize the path (validate_write_path) before
    // calling atomic_write, so a symlink is written through to its target.
    #[cfg(unix)]
    #[test]
    fn writing_through_a_symlink_path_keeps_the_link() {
        let dir = tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        add_trusted_scope(root.clone());
        let real = root.join("real.txt");
        let link = root.join("link.txt");
        fs::write(&real, "old").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let validated = validate_write_path(link.to_str().unwrap()).unwrap();
        atomic_write(&validated, b"new").unwrap();

        assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
        assert_eq!(fs::read_to_string(&link).unwrap(), "new");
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

        let entries = read_dir_recursive(dir.path(), 0, 3).unwrap();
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

    #[test]
    fn test_trusted_scopes() {
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let subpath = path.join("test.txt");
        
        // Create the file so canonicalize() works as expected
        fs::write(&subpath, "test").unwrap();
        
        // Initially not trusted
        assert!(!is_path_trusted(&subpath));
        
        // Add scope
        add_trusted_scope(path.clone());
        
        // Now trusted
        assert!(is_path_trusted(&subpath));
        
        // Outside path not trusted
        let other_dir = tempdir().unwrap();
        let other_path = other_dir.path().to_path_buf();
        assert!(!is_path_trusted(&other_path));
    }

    #[test]
    fn test_trusting_a_file_that_does_not_exist_yet() {
        // What a save dialog hands back: a file that is not there yet, in a
        // folder that was never opened. On macOS the temp dir sits behind the
        // /var -> /private/var symlink, so the path is not canonical either.
        let dir = tempdir().unwrap();
        let target = dir.path().join("export.odt");
        let sibling = dir.path().join("other.txt");

        assert!(validate_write_path(target.to_str().unwrap()).is_err());

        add_trusted_scope(target.clone());

        let validated = validate_write_path(target.to_str().unwrap()).unwrap();
        fs::write(&validated, b"ok").unwrap();
        // Overwriting it once it exists must work too.
        assert!(validate_write_path(target.to_str().unwrap()).is_ok());
        // Only that file: the rest of the folder stays closed.
        assert!(validate_write_path(sibling.to_str().unwrap()).is_err());
    }

    #[test]
    fn test_validate_path() {
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let subpath = path.join("test.txt");
        fs::write(&subpath, "test").unwrap();
        
        let path_str = subpath.to_str().unwrap();
        
        // Initially fails because not trusted
        let result = validate_path(path_str);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("Security Error"));
        
        // Add scope
        add_trusted_scope(path);
        
        // Now succeeds
        let result = validate_path(path_str);
        assert!(result.is_ok());
        assert_eq!(result.unwrap(), subpath.canonicalize().unwrap());
    }

    #[test]
    fn test_path_traversal_blocked() {
        // Try to access /etc/passwd (or equivalent on non-unix)
        let malicious_path = if cfg!(windows) { "C:\\Windows\\System32\\drivers\\etc\\hosts" } else { "/etc/passwd" };
        
        // It should fail because it's not in a trusted scope
        let result = validate_path(malicious_path);
        
        // Even if the file exists, it should be blocked by our scope check
        if let Err(e) = result {
            assert!(e.contains("Security Error"));
        } else {
            panic!("Malicious path {} was not blocked!", malicious_path);
        }
    }

    #[test]
    fn test_relative_path_traversal_blocked() {
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let subpath = path.join("test.txt");
        fs::write(&subpath, "test").unwrap();
        add_trusted_scope(path.clone());
        
        // Construct a path that tries to escape the scope using ..
        let malicious_path = format!("{}/../../../../etc/passwd", subpath.to_str().unwrap());
        
        let result = validate_path(&malicious_path);
        
        // It should be blocked because canonicalize() resolves the .. and we check against scope
        if let Err(e) = result {
            assert!(e.contains("Security Error") || e.contains("Invalid path"));
        } else {
            panic!("Relative path traversal {} was not blocked!", malicious_path);
        }
    }

    #[test]
    fn test_app_functionality_with_scope() {
        let dir = tempdir().unwrap();
        let path = dir.path().to_path_buf();
        let path_str = path.to_str().unwrap().to_string();
        
        // Register scope
        register_trusted_scope(path_str.clone()).unwrap();
        
        let file_path = path.join("test_save.txt");
        let file_path_str = file_path.to_str().unwrap().to_string();
        
        tauri::async_runtime::block_on(async {
            // Write file
            write_file(file_path_str.clone(), "hello world".to_string()).await.unwrap();
            
            // Read file
            let content = read_file(file_path_str).await.unwrap();
            assert_eq!(content, "hello world");
        });
    }

    /// The whole point of `validate_new_path`: a snapshot directory several
    /// levels deep, none of which exists yet, inside a folder the user opened.
    #[test]
    fn accepts_a_path_whose_parents_do_not_exist_yet() {
        let dir = tempfile::tempdir().unwrap();
        add_trusted_scope(dir.path().to_path_buf());

        let target = dir.path().join("backup/2026-09-05_1432/capitoli/uno.md");
        let validated = validate_new_path(target.to_str().unwrap()).unwrap();

        assert!(validated.ends_with("capitoli/uno.md"));
    }

    #[test]
    fn refuses_a_new_path_outside_every_trusted_scope() {
        let dir = tempfile::tempdir().unwrap();
        // Deliberately not trusted.
        let target = dir.path().join("nuovo/uno.md");

        assert!(validate_new_path(target.to_str().unwrap()).is_err());
    }

    /// With nothing on disk to canonicalize against, `..` cannot be resolved
    /// away, so it is refused rather than interpreted.
    #[test]
    fn refuses_a_new_path_that_climbs_out_with_dot_dot() {
        let dir = tempfile::tempdir().unwrap();
        add_trusted_scope(dir.path().to_path_buf());

        let target = dir.path().join("backup/../../fuori/uno.md");

        assert!(validate_new_path(target.to_str().unwrap()).is_err());
    }

    #[test]
    fn test_validate_external_url_allows_safe_schemes() {
        assert!(validate_external_url("https://google.com").is_ok());
        assert!(validate_external_url("http://localhost:3000").is_ok());
        assert!(validate_external_url("mailto:test@example.com").is_ok());
        // Case-insensitive scheme must also be accepted.
        assert!(validate_external_url("HTTPS://google.com").is_ok());
    }

    #[test]
    fn test_validate_external_url_rejects_dangerous_schemes() {
        assert!(validate_external_url("ftp://malicious.com").is_err());
        assert!(validate_external_url("file:///etc/passwd").is_err());
        assert!(validate_external_url("javascript:alert(1)").is_err());
        assert!(validate_external_url("not-a-url").is_err());
    }

    #[test]
    fn test_validate_external_url_rejects_shell_metacharacters() {
        // Regression for Windows `cmd /c start` command injection: a URL whose
        // scheme is allowed must still be rejected if it carries raw shell
        // metacharacters or control/whitespace that a real URL never contains
        // unencoded. e.g. https://evil.com & calc.exe
        assert!(validate_external_url("https://evil.com & calc.exe").is_err());
        assert!(validate_external_url("https://evil.com\n& calc").is_err());
        assert!(validate_external_url("https://evil.com\"&calc&\"").is_err());
        assert!(validate_external_url("https://evil.com|calc").is_err());
        assert!(validate_external_url("https://evil.com\0calc").is_err());
    }
}
