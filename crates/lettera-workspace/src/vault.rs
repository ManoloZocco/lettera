//! The vault: which files are in it, and the key by which every device knows them.
//!
//! `ignore_case` is true where the file system does not tell cases apart: macOS and Windows.

use crate::files::{MARKDOWN, PROSE};
use crate::paths::{extension, file_name};

/// The folder of Lettera inside the vault: never a document.
const INTERNAL: &str = ".lettera";

/// The history of the versions, which stays on this device.
pub const HISTORY: &str = ".lettera/history";

/// With forward slashes, and none at the end except for the root.
pub fn normalize(path: &str) -> String {
    let unified = path.replace('\\', "/");
    let trimmed = unified.trim_end_matches('/');
    if trimmed.is_empty() && !unified.is_empty() {
        "/".into()
    } else {
        trimmed.into()
    }
}

/// The path of a file from the vault, with forward slashes and with its own case. `None` when there
/// is no vault, or the file is not inside it.
pub fn relative(vault: &str, file: &str, ignore_case: bool) -> Option<String> {
    if vault.is_empty() || file.is_empty() {
        return None;
    }
    let file = normalize(file);
    let mut rest = file.chars();
    // Character by character: in lowercase, some have another length.
    for expected in normalize(vault).trim_end_matches('/').chars().chain(['/']) {
        let found = rest.next()?;
        let same = found == expected || (ignore_case && found.to_lowercase().eq(expected.to_lowercase()));
        if !same {
            return None;
        }
    }
    Some(rest.as_str().to_owned()).filter(|relative| !relative.is_empty())
}

/// If a saved file is a guest: open, with a vault, but outside of it.
pub fn is_guest(vault: &str, file: &str, ignore_case: bool) -> bool {
    !vault.is_empty() && !file.is_empty() && relative(vault, file, ignore_case).is_none()
}

/// If the devices exchange files with this name: text that people write, also when it opens as code.
/// A file without an extension is more often a leftover of some program.
pub fn is_synced_name(name: &str) -> bool {
    let extension = extension(name);
    let extension = extension.as_str();
    MARKDOWN.contains(&extension) || PROSE.contains(&extension) || matches!(extension, "org" | "rmd")
}

/// If a key can become a path of this vault. Another device sent it: it must not lead outside. The
/// same rule as `is_valid_vault_key` in `sync-core`.
pub fn is_valid_key(key: &str) -> bool {
    key.len() <= 1024
        && !key.contains(['\\', '\0'])
        && key.as_bytes().get(1) != Some(&b':')
        && key.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// If a key is in the folder of Lettera.
pub fn is_internal_key(key: &str) -> bool {
    key.strip_prefix(INTERNAL).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The key of a saved file, or `None` when the devices do not exchange it.
pub fn key(vault: &str, file: &str, ignore_case: bool) -> Option<String> {
    relative(vault, file, ignore_case)
        .filter(|key| is_synced_name(file_name(key)) && !is_internal_key(key) && is_valid_key(key))
}

/// The path of a key on this device, with the separators of the vault. `None` for a key that could
/// lead outside.
pub fn path_of(vault: &str, key: &str) -> Option<String> {
    if vault.is_empty() || !is_valid_key(key) {
        return None;
    }
    let path = format!("{}/{key}", normalize(vault).trim_end_matches('/'));
    Some(if vault.contains('\\') { path.replace('/', "\\") } else { path })
}

/// Where a change that came from another device waits when its file cannot be written.
pub fn pending_path_of(vault: &str, key: &str) -> Option<String> {
    if !is_valid_key(key) {
        return None;
    }
    path_of(vault, &format!("{INTERNAL}/pending/{key}"))
}

/// Why the devices are not exchanging documents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pause {
    NoVault,
    /// The folder is not there now: a disk that is not connected.
    Missing,
}

/// `exists` is `None` while nobody knows yet: that is not a reason to warn at every start.
pub fn pause(vault: &str, exists: Option<bool>) -> Option<Pause> {
    if vault.is_empty() {
        Some(Pause::NoVault)
    } else if exists == Some(false) {
        Some(Pause::Missing)
    } else {
        None
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_normalized() {
        assert_eq!(normalize("C:\\Users\\me\\Vault"), "C:/Users/me/Vault");
        assert_eq!(normalize("/home/me/Vault/"), "/home/me/Vault");
        assert_eq!(normalize("/"), "/");
        assert_eq!(normalize(""), "");
    }

    #[test]
    fn a_file_is_inside_the_vault_or_not() {
        let relative = |vault, file| super::relative(vault, file, false);
        let vault = "/home/me/Vault";
        assert_eq!(relative(vault, "/home/me/Vault/uno.md").as_deref(), Some("uno.md"));
        assert_eq!(relative(vault, "/home/me/Vault/capitoli/uno.md").as_deref(), Some("capitoli/uno.md"));
        assert_eq!(relative("/", "/uno.md").as_deref(), Some("uno.md"));
        for outside in ["/home/me/Vault2/uno.md", "/home/me/Vault", "/home/me/Vault/", "/tmp/uno.md", "", "/home"] {
            assert_eq!(relative(vault, outside), None, "{outside}");
        }
        assert_eq!(relative("", "/home/me/Vault/uno.md"), None);
        assert_eq!(relative("/Home/Me/Vault", "/home/me/vault/uno.md"), None);
        let windows = super::relative("C:\\Vault", "C:\\Vault\\capitoli\\uno.md", true);
        assert_eq!(windows.as_deref(), Some("capitoli/uno.md"));
    }

    #[test]
    fn the_case_of_the_file_stays() {
        let relative = |vault, file| super::relative(vault, file, true);
        let file = relative("/home/me/vault", "/home/me/Vault/Capitoli/Uno.md");
        assert_eq!(file.as_deref(), Some("Capitoli/Uno.md"));
        // In lowercase this letter becomes two.
        assert_eq!(relative("/İstanbul", "/İSTANBUL/Uno.md").as_deref(), Some("Uno.md"));
    }

    #[test]
    fn guests_are_saved_files_outside_the_vault() {
        assert!(!is_guest("", "/tmp/uno.md", false));
        assert!(!is_guest("/home/me/Vault", "/home/me/Vault/uno.md", false));
        assert!(is_guest("/home/me/Vault", "/tmp/uno.md", false));
        assert!(!is_guest("/home/me/Vault", "", false));
    }

    #[test]
    fn the_devices_exchange_text_only() {
        for name in [
            "uno.md", "UNO.MD", "appunti.txt", "tesi.markdown", "note.org", "pagina.mdx", "vecchio.mdown",
            "vecchio.MKD", "note.text", "analisi.rmd",
        ] {
            assert!(is_synced_name(name), "{name}");
        }
        for name in ["foto.png", "libro.pdf", "archivio.zip", "Makefile", ".gitignore"] {
            assert!(!is_synced_name(name), "{name}");
        }
    }

    #[test]
    fn a_key_cannot_climb_out() {
        for key in ["uno.md", "capitoli/parte 1/uno.md", "appunti/città e memoria.md"] {
            assert!(is_valid_key(key), "{key}");
        }
        for key in [
            "", "/etc/passwd", "../fuori.md", "capitoli/../../fuori.md", "capitoli//uno.md", "capitoli/./uno.md",
            "capitoli/", "C:/Windows/evil.md", "capitoli\\uno.md", "uno\0.md",
        ] {
            assert!(!is_valid_key(key), "{key}");
            assert_eq!(path_of("/home/m/Scrittura", key), None, "{key}");
            assert_eq!(pending_path_of("/home/m/Scrittura", key), None, "{key}");
        }
        assert!(!is_valid_key(&"a".repeat(1025)));
    }

    #[test]
    fn the_key_of_a_file() {
        let vault = "/home/m/Scrittura";
        assert_eq!(key(vault, "/home/m/Scrittura/capitoli/uno.md", false).as_deref(), Some("capitoli/uno.md"));
        let other_case = key("/Users/m/Scrittura", "/users/m/Scrittura/Capitoli/Uno.md", true);
        assert_eq!(other_case.as_deref(), Some("Capitoli/Uno.md"));
        let windows = key("C:\\Users\\m\\Vault", "C:\\Users\\m\\Vault\\capitoli\\uno.md", true);
        assert_eq!(windows.as_deref(), Some("capitoli/uno.md"));
        for file in [
            "/home/m/Scrivania/ospite.md",
            "/home/m/Scrittura/foto.png",
            "/home/m/Scrittura/.lettera/history/uno.md/1.md",
        ] {
            assert_eq!(key(vault, file, false), None, "{file}");
        }
        assert_eq!(key("", "/home/m/uno.md", false), None);
        assert!(is_internal_key(".lettera") && is_internal_key(".lettera/pending/uno.md"));
        assert!(!is_internal_key("lettera/uno.md") && !is_internal_key("capitoli/.lettera.md"));
        assert!(!is_internal_key(".letterario/uno.md"));
    }

    #[test]
    fn the_path_of_a_key() {
        let path = |vault, key| path_of(vault, key).unwrap();
        assert_eq!(path("/home/m/Scrittura", "capitoli/uno.md"), "/home/m/Scrittura/capitoli/uno.md");
        assert_eq!(path("/home/m/Scrittura/", "uno.md"), "/home/m/Scrittura/uno.md");
        assert_eq!(path("/", "uno.md"), "/uno.md");
        assert_eq!(path("C:\\Users\\m\\Vault", "capitoli/uno.md"), "C:\\Users\\m\\Vault\\capitoli\\uno.md");
        let pending = pending_path_of("/home/m/Scrittura", "capitoli/uno.md");
        assert_eq!(pending.as_deref(), Some("/home/m/Scrittura/.lettera/pending/capitoli/uno.md"));
    }

    #[test]
    fn the_exchange_stops_without_a_vault() {
        assert_eq!(pause("", None), Some(Pause::NoVault));
        assert_eq!(pause("/Volumes/Esterno/Scrittura", Some(false)), Some(Pause::Missing));
        assert_eq!(pause("/home/m/Scrittura", None), None);
        assert_eq!(pause("/home/m/Scrittura", Some(true)), None);
    }
}
