use lettera_disk::text_codec::{decode_text, encode_text, DecodedText, TextEncoding};
use lettera_disk::{atomic_write, read_capped, read_folder, FileEntry};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use base64::{Engine as _, engine::general_purpose};
use std::collections::HashSet;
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

/// Validates a path that is about to get another name, or to be deleted: its folder is resolved,
/// its name is not. A link stays the link and not the file it points at, and on a disk that does
/// not tell «a» from «A» the name keeps the case it was written in.
fn validate_entry(path: &str) -> Result<PathBuf, String> {
    let resolved = validate_path(path)?;
    let path = PathBuf::from(path);
    let entry = path.parent().zip(path.file_name());
    // A path with no name, such as `/`, is the resolved one.
    let Some((parent, name)) = entry else { return Ok(resolved) };
    let parent = parent.canonicalize().map_err(|e| format!("Invalid parent path: {}", e))?;
    Ok(parent.join(name))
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
        read_folder(&validated, 3)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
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
        let validated_old = validate_entry(&old_path)?;
        let validated_new = validate_entry(&new_path)?;
        lettera_disk::rename(&validated_old, &validated_new)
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
        let validated = validate_entry(&path)?;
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

#[tauri::command]
pub async fn atomic_write_file(path: String, content: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let validated = validate_write_path(&path)?;
        atomic_write(&validated, content.as_bytes())
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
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

    #[test]
    fn renaming_and_deleting_act_on_the_name_itself() {
        let dir = tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        add_trusted_scope(root.clone());
        let path = |name: &str| root.join(name).to_string_lossy().into_owned();
        let rename = |old: &str, new: &str| {
            tauri::async_runtime::block_on(rename_path(path(old), path(new)))
        };
        let names = || {
            let mut names: Vec<_> = fs::read_dir(&root)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .collect();
            names.sort();
            names
        };
        fs::write(path("uno.md"), "uno").unwrap();
        fs::write(path("due.md"), "due").unwrap();

        assert_eq!(rename("uno.md", "due.md"), Err(lettera_disk::FILE_EXISTS.into()));
        rename("uno.md", "Uno.md").unwrap();
        assert_eq!(names(), ["Uno.md", "due.md"]);

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(path("due.md"), path("link.md")).unwrap();
            rename("link.md", "altro.md").unwrap();
            assert_eq!(names(), ["Uno.md", "altro.md", "due.md"]);
            tauri::async_runtime::block_on(delete_path(path("altro.md"), Some(true))).unwrap();
            assert_eq!(names(), ["Uno.md", "due.md"]);
        }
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
