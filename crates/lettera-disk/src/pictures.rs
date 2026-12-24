//! The folder of the pictures of a document that comes from another format.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// How many names for the folder are tried before giving up.
const MAX_FOLDERS: usize = 1000;

/// Only characters that the address of a Markdown image holds as they are: with a space the image would be read
/// back as text, and an accent would not find its file.
pub fn address_safe(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect()
}

/// Writes some pictures, each with its name, next to the file they come from: in `<name>_assets`, or in `…-2`,
/// `…-3` if that folder already holds other pictures with the same names (from another import). What is there is
/// never overwritten. `allowed` says where a folder really is, or that it cannot be used. Returns the folder's name.
pub fn save(
    source: &Path,
    pictures: &[(&str, &[u8])],
    allowed: impl Fn(&Path) -> Option<PathBuf>,
) -> Result<String, String> {
    let parent = source.parent().ok_or("The file has no folder")?;
    let first_choice = format!("{}_assets", address_safe(&source.file_stem().unwrap_or_default().to_string_lossy()));
    for n in 1..=MAX_FOLDERS {
        let folder = if n == 1 { first_choice.clone() } else { format!("{first_choice}-{n}") };
        let Some(target) = allowed(&parent.join(&folder)) else { continue };
        if let Err(e) = fs::create_dir(&target) {
            if e.kind() != ErrorKind::AlreadyExists {
                return Err(format!("Failed to create directory: {e}"));
            }
        }
        if !target.is_dir() || pictures.iter().any(|(name, data)| holds_another(&target.join(name), data)) {
            continue;
        }
        for (name, data) in pictures {
            write_new(&target.join(name), data).map_err(|e| format!("Failed to write file: {e}"))?;
        }
        return Ok(folder);
    }
    Err("No free folder for the pictures".to_string())
}

fn holds_another(path: &Path, data: &[u8]) -> bool {
    match fs::symlink_metadata(path) {
        Ok(found) => !found.is_file() || found.len() != data.len() as u64 || !fs::read(path).is_ok_and(|b| b == data),
        Err(_) => false,
    }
}

/// Writes a file that is not there; one that is there already holds the same bytes.
fn write_new(path: &Path, data: &[u8]) -> std::io::Result<()> {
    match fs::File::create_new(path) {
        Ok(mut file) => file.write_all(data).inspect_err(|_| {
            // Half a picture would pass for another one at the next import.
            let _ = fs::remove_file(path);
        }),
        Err(e) if e.kind() == ErrorKind::AlreadyExists => Ok(()),
        Err(e) => Err(e),
    }
}
