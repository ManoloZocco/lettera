//! Paths as text, with the separators of any system: a project can come from another computer.

/// The title of a new document that has no name yet.
pub const UNTITLED: &str = "Untitled";

const SEPARATORS: [char; 2] = ['/', '\\'];

pub fn file_name(path: &str) -> &str {
    path.rsplit(SEPARATORS).next().unwrap_or(path)
}

/// The path of the folder of a file. What has no folder stays as it is.
pub fn folder(path: &str) -> &str {
    match path.rfind(SEPARATORS) {
        Some(at) if at + 1 < path.len() => &path[..at],
        _ => path,
    }
}

/// The extension in lowercase, or nothing: `.gitignore` has none.
pub fn extension(path: &str) -> String {
    match file_name(path).rsplit_once('.') {
        Some((name, extension)) if !name.is_empty() => extension.to_lowercase(),
        _ => String::new(),
    }
}

/// What a tab is called. A document that was never saved may still have a name: that of the file
/// from which it was imported.
pub fn tab_label<'a>(title: &'a str, is_new: bool, untitled: &'a str) -> &'a str {
    if title.is_empty() || (is_new && title == UNTITLED) {
        untitled
    } else {
        title
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_of_any_system() {
        assert_eq!(file_name("/a/b.md"), "b.md");
        assert_eq!(file_name("C:\\a\\b.md"), "b.md");
        assert_eq!(folder("C:\\a\\b.md"), "C:\\a");
        assert_eq!(folder("b.md"), "b.md");
        assert_eq!(folder("/a/"), "/a/");
        assert_eq!(extension("/a.b/C.MD"), "md");
        assert_eq!(extension("/a.b/Makefile"), "");
        assert_eq!(extension("/a/.gitignore"), "");
    }

    #[test]
    fn a_tab_has_the_name_of_its_document() {
        assert_eq!(tab_label(UNTITLED, true, "Senza titolo"), "Senza titolo");
        assert_eq!(tab_label("", true, "Senza titolo"), "Senza titolo");
        assert_eq!(tab_label("Tesi finale", true, "Senza titolo"), "Tesi finale");
        assert_eq!(tab_label("v1.2 bozza", true, "Senza titolo"), "v1.2 bozza");
        // A file that is really called so.
        assert_eq!(tab_label(UNTITLED, false, "Senza titolo"), UNTITLED);
    }
}
