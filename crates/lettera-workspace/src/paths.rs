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

/// The name of a file without its extension: all of it for `.gitignore`.
pub fn title_of(path: &str) -> &str {
    let name = file_name(path);
    match name.rsplit_once('.') {
        Some((title, extension)) if !title.is_empty() && !extension.is_empty() => title,
        _ => name,
    }
}

/// The path of a file after the user wrote `name` as its title. The extension stays, and is not
/// needed in the name: in «Capitolo 1.2» the dot is not one.
pub fn renamed(path: &str, name: &str) -> String {
    let old = file_name(path);
    let extension = &old[title_of(path).len()..];
    // «Cap. 1/2» is not a file «2» in the folder «Cap. 1».
    let name = name.trim().replace(SEPARATORS, "-");
    let has_it = !extension.is_empty() && name.to_lowercase().ends_with(&extension.to_lowercase());
    let before = &path[..path.len() - old.len()];
    format!("{before}{name}{}", if has_it { "" } else { extension })
}

/// If a path is a folder, or something inside it.
pub fn is_in(path: &str, folder: &str) -> bool {
    let folder = folder.trim_end_matches(SEPARATORS);
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with(SEPARATORS))
}

/// The new path of a file, after `old`, which is that file or a folder around it, became `new`.
pub fn moved(path: &str, old: &str, new: &str) -> Option<String> {
    if old.is_empty() || new.is_empty() || old == new || !is_in(path, old) {
        return None;
    }
    let rest = &path[old.trim_end_matches(SEPARATORS).len()..];
    Some(if rest.is_empty() { new.into() } else { format!("{}{rest}", new.trim_end_matches(SEPARATORS)) })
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
    fn the_title_is_the_name_without_the_extension() {
        for (path, title) in
            [("/a/b.md", "b"), ("C:\\a\\v1.2 bozza.md", "v1.2 bozza"), ("/a/.gitignore", ".gitignore"), ("Makefile", "Makefile")]
        {
            assert_eq!(title_of(path), title);
        }
    }

    #[test]
    fn a_new_name_keeps_the_extension_and_its_own_dots() {
        for (path, name, new) in [
            ("/casa/uno.md", " Capitolo 1.2 ", "/casa/Capitolo 1.2.md"),
            ("/casa/uno.md", "due.md", "/casa/due.md"),
            ("C:\\casa\\uno.TXT", "due.txt", "C:\\casa\\due.txt"),
            ("/casa/uno.md", "Cap. 1/2", "/casa/Cap. 1-2.md"),
            ("/casa/uno.md", "../Bozza", "/casa/..-Bozza.md"),
            ("/casa/v1.2/Makefile", "Altro", "/casa/v1.2/Altro"),
        ] {
            assert_eq!(renamed(path, name), new);
        }
    }

    #[test]
    fn a_folder_with_the_same_beginning_is_another_one() {
        assert!(is_in("/Libro", "/Libro/") && is_in("/Libro/", "/Libro") && is_in("/Libro/Capitoli", "/Libro"));
        assert!(!is_in("/Libro secondo", "/Libro") && !is_in("/Appunti", "/Libro"));
        assert_eq!(moved("/Libro/a.md", "/Libro", "/Archivio/Libro").as_deref(), Some("/Archivio/Libro/a.md"));
        assert_eq!(moved("/Libro/a.md", "/Libro/a.md", "/b.md").as_deref(), Some("/b.md"));
        assert_eq!(moved("C:\\L\\a.md", "C:\\L", "D:\\").as_deref(), Some("D:\\a.md"));
        assert_eq!(moved("/Libro secondo/a.md", "/Libro", "/x"), None);
        assert_eq!(moved("/a.md", "/a.md", "/a.md"), None);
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
