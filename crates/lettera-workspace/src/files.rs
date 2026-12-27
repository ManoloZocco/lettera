//! The kinds of files, from their names alone.

use lettera_project::binder::is_text_document;

use crate::paths::{extension, file_name, renamed, title_of};

/// Markdown documents, for the rich-text editor. MDX, R Markdown and Org stay out: the editor
/// would drop the components, or rewrite the syntax that it does not know.
pub use lettera_project::binder::MARKDOWN_EXTENSIONS as MARKDOWN;

/// Plain text that may be prose: the chapters of a project, notes.
pub use lettera_project::binder::PROSE_EXTENSIONS as PROSE;

/// Documents that become Markdown when they are opened.
pub const IMPORTED: &[&str] = &["docx", "odt", "rtf"];

/// What the dialogs and the system offer as code. Any other file opens as code too.
pub const CODE: &[&str] = &[
    "txt", "text", "mdx", "log", "csv", "tsv", "ini", "conf", "cfg", "env", "properties", "bat", "cmd", "ps1", "sh",
    "bash", "zsh", "fish", "py", "c", "h", "cpp", "cc", "cxx", "hpp", "hh", "rs", "go", "java", "kt", "js", "mjs",
    "cjs", "jsx", "ts", "tsx", "json", "jsonc", "yaml", "yml", "toml", "xml", "svg", "plist", "css", "scss", "less",
    "sql", "html", "htm", "php", "rb", "lua", "swift", "r", "pl",
];

const IMAGES: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "avif", "svg", "bmp", "ico"];

/// What else a file next to the documents may be.
const OTHER: &[&str] =
    &["org", "rmd", "qmd", "tex", "bib", "pdf", "epub", "doc", "xls", "xlsx", "heic", "tif", "tiff"];

/// The path of a file after the user wrote another name in the tree, where the extension is not
/// shown. «uno.txt» changes it; «Capitolo 1.2» has none, and the file keeps its own.
pub fn renamed_in_tree(path: &str, name: &str) -> String {
    let name = name.trim();
    let extension = extension(name);
    let known = [MARKDOWN, PROSE, IMPORTED, CODE, IMAGES, OTHER].iter().any(|list| list.contains(&extension.as_str()));
    // The name of «main.rs.md» is «main.rs»: to leave it as it is changes nothing.
    if !known || name == title_of(path) {
        return renamed(path, name);
    }
    let folder = &path[..path.len() - file_name(path).len()];
    format!("{folder}{}", name.replace(['/', '\\'], "-"))
}

/// The path of a new file with the name that the user wrote in the tree. «appunti» is Markdown, or it would open
/// as plain text. A hidden file, as `.gitignore`, is what it says.
pub fn new_in_tree(folder: &str, name: &str) -> String {
    let name = name.trim();
    // The separator of the folder: with another one, a file would have two paths on Windows.
    let bar = match folder {
        _ if folder.ends_with(['/', '\\']) => "",
        _ if folder.contains('\\') && !folder.contains('/') => "\\",
        _ => "/",
    };
    if name.starts_with('.') {
        return format!("{folder}{bar}{}", name.replace(['/', '\\'], "-"));
    }
    renamed_in_tree(&format!("{folder}{bar}x.md"), name)
}

/// How a file that is not a picture opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpenKind {
    Rich,
    Import,
    Code,
}

pub fn open_kind(path: &str) -> OpenKind {
    let extension = extension(path);
    if MARKDOWN.contains(&extension.as_str()) {
        OpenKind::Rich
    } else if IMPORTED.contains(&extension.as_str()) {
        OpenKind::Import
    } else {
        OpenKind::Code
    }
}

pub fn is_markdown(path: &str) -> bool {
    MARKDOWN.contains(&extension(path).as_str())
}

/// Plain text, which in a project may be a chapter.
pub fn is_prose(path: &str) -> bool {
    PROSE.contains(&extension(path).as_str())
}

/// What the search of the folder reads.
pub fn is_searched(path: &str) -> bool {
    is_text_document(&extension(path))
}

pub fn is_image(path: &str) -> bool {
    IMAGES.contains(&extension(path).as_str())
}

/// The icon beside the name of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Document,
    Image,
    Code,
    Table,
    Other,
}

pub fn icon(path: &str) -> Icon {
    if is_searched(path) {
        return Icon::Document;
    }
    if is_image(path) {
        return Icon::Image;
    }
    match extension(path).as_str() {
        "docx" | "doc" | "odt" | "rtf" | "pdf" => Icon::Document,
        "html" | "htm" | "xml" | "json" | "css" | "js" | "ts" | "tsx" | "jsx" => Icon::Code,
        "csv" | "xlsx" | "xls" => Icon::Table,
        _ => Icon::Other,
    }
}

/// The language that colors the code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    JavaScript,
    TypeScript,
    Jsx,
    Tsx,
    Python,
    Rust,
    Cpp,
    Json,
    Html,
    Css,
    Xml,
    Yaml,
    Sql,
    Java,
    Go,
    Shell,
    Toml,
    Ini,
    PowerShell,
    Markdown,
}

impl Language {
    /// The language of a file; `None` is plain text.
    pub fn of(path: &str) -> Option<Self> {
        Some(match extension(path).as_str() {
            "js" | "mjs" | "cjs" => Language::JavaScript,
            "ts" => Language::TypeScript,
            "jsx" => Language::Jsx,
            "tsx" => Language::Tsx,
            "py" => Language::Python,
            "rs" => Language::Rust,
            "c" | "h" | "cpp" | "cc" | "cxx" | "hpp" | "hh" => Language::Cpp,
            "json" | "jsonc" => Language::Json,
            "html" | "htm" => Language::Html,
            "css" | "scss" | "less" => Language::Css,
            "xml" | "svg" | "plist" => Language::Xml,
            "yaml" | "yml" => Language::Yaml,
            "sql" => Language::Sql,
            "java" => Language::Java,
            "go" => Language::Go,
            "sh" | "bash" | "zsh" | "fish" => Language::Shell,
            "toml" => Language::Toml,
            "ini" | "conf" | "cfg" | "env" | "properties" => Language::Ini,
            "ps1" => Language::PowerShell,
            "mdx" => Language::Markdown,
            _ if is_markdown(path) => Language::Markdown,
            _ => return None,
        })
    }

    /// The name in the status bar.
    pub fn label(self) -> &'static str {
        match self {
            Language::JavaScript => "JavaScript",
            Language::TypeScript => "TypeScript",
            Language::Jsx => "JSX",
            Language::Tsx => "TSX",
            Language::Python => "Python",
            Language::Rust => "Rust",
            Language::Cpp => "C / C++",
            Language::Json => "JSON",
            Language::Html => "HTML",
            Language::Css => "CSS",
            Language::Xml => "XML",
            Language::Yaml => "YAML",
            Language::Sql => "SQL",
            Language::Java => "Java",
            Language::Go => "Go",
            Language::Shell => "Shell",
            Language::Toml => "TOML",
            Language::Ini => "INI",
            Language::PowerShell => "PowerShell",
            Language::Markdown => "Markdown",
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn markdown_opens_in_the_editor_whatever_its_spelling() {
        for name in ["b.md", "b.markdown", "b.mdown", "b.MKD"] {
            assert_eq!(open_kind(name), OpenKind::Rich, "{name}");
        }
        for name in ["b.docx", "b.rtf", "b.odt"] {
            assert_eq!(open_kind(name), OpenKind::Import, "{name}");
        }
        for name in ["b.html", "b.txt", "b.ini", "Makefile", ".gitignore", "b.weird", "analisi.rmd", "note.org"] {
            assert_eq!(open_kind(name), OpenKind::Code, "{name}");
        }
        // The editor would drop its components and imports.
        assert_eq!(open_kind("b.MDX"), OpenKind::Code);
    }

    #[test]
    fn only_plain_text_may_be_a_chapter_and_the_search_reads_documents_only() {
        assert!(is_prose("/p/cap1.txt") && is_prose("/p/cap1.text"));
        assert!(!is_prose("/p/x.py") && !is_prose("/p/x.md"));
        assert!(["a.md", "b.mdown", "c.MKD", "d.text", "e.mdx"].into_iter().all(is_searched));
        assert!(!["e.py", "note.org", "Makefile"].into_iter().any(is_searched));
    }

    #[test]
    fn a_name_in_the_tree_changes_the_extension_only_if_it_has_one() {
        for (path, name, new) in [
            ("/casa/uno.md", " Capitolo 1.2 ", "/casa/Capitolo 1.2.md"),
            ("/casa/uno.md", "Lettera a Sig.Rossi", "/casa/Lettera a Sig.Rossi.md"),
            ("/casa/uno.md", "uno", "/casa/uno.md"),
            ("/casa/uno.md", "uno.TXT", "/casa/uno.TXT"),
            ("/casa/uno.md", "a/b.txt", "/casa/a-b.txt"),
            ("/casa/foto.jpeg", "foto.jpg", "/casa/foto.jpg"),
            ("/casa/Makefile", "uno.md", "/casa/uno.md"),
            ("/casa/main.rs.md", "main.rs", "/casa/main.rs.md"),
        ] {
            assert_eq!(renamed_in_tree(path, name), new);
        }
    }

    #[test]
    fn a_new_file_is_markdown_if_it_does_not_say() {
        for (name, new) in [
            ("appunti", "/casa/appunti.md"),
            (" Capitolo 1.2 ", "/casa/Capitolo 1.2.md"),
            ("uno.md", "/casa/uno.md"),
            ("main.rs", "/casa/main.rs"),
            (".gitignore", "/casa/.gitignore"),
        ] {
            assert_eq!(new_in_tree("/casa", name), new);
        }
        assert_eq!(new_in_tree("C:\\casa", "uno"), "C:\\casa\\uno.md");
        assert_eq!(new_in_tree("C:\\", ".env"), "C:\\.env");
    }

    #[test]
    fn icons_by_kind() {
        for name in ["a.md", "a.markdown", "a.mdx", "a.mdown", "a.MKD", "a.txt", "a.text", "a.pdf"] {
            assert_eq!(icon(name), Icon::Document, "{name}");
        }
        assert_eq!(icon("a.svg"), Icon::Image);
        assert_eq!(icon("a.json"), Icon::Code);
        assert_eq!(icon("a.csv"), Icon::Table);
        assert_eq!(icon("a.weird"), Icon::Other);
    }

    #[test]
    fn languages_by_extension() {
        let label = |path| Language::of(path).map(Language::label);
        for (path, expected) in [
            ("/a/x.py", "Python"),
            ("/a/x.rs", "Rust"),
            ("/a/x.cpp", "C / C++"),
            ("/a/x.h", "C / C++"),
            ("/a/x.ini", "INI"),
            ("/a/x.conf", "INI"),
            ("/a/x.html", "HTML"),
            ("/a/x.tsx", "TSX"),
            ("/a/x.sh", "Shell"),
            ("/a/x.ps1", "PowerShell"),
            ("/a/x.toml", "TOML"),
            ("/a/x.md", "Markdown"),
            ("/a/x.mdx", "Markdown"),
            ("/a/x.mkd", "Markdown"),
        ] {
            assert_eq!(label(path), Some(expected), "{path}");
        }
        for path in ["/a/x.bat", "/a/x.txt", "/a/x.weird", "/a/Makefile"] {
            assert_eq!(label(path), None, "{path}");
        }
    }

    #[test]
    fn the_lists_do_not_overlap() {
        assert!(MARKDOWN.iter().chain(IMPORTED).all(|extension| !CODE.contains(extension)));
        for extension in ["txt", "py", "rs", "html", "htm", "json", "sh", "tsx"] {
            assert!(CODE.contains(&extension), "{extension}");
        }
    }

    #[test]
    fn the_system_offers_lettera_for_the_same_files() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../../../src-tauri/tauri.conf.json")).unwrap();
        let associations = config["bundle"]["fileAssociations"].as_array().unwrap();
        let extensions = |association: &serde_json::Value| -> HashSet<String> {
            let list = association["ext"].as_array().unwrap().iter();
            list.map(|e| e.as_str().unwrap().to_owned()).collect()
        };
        let markdown = associations.iter().find(|a| a["name"] == "Markdown Document").unwrap();
        assert_eq!(extensions(markdown), MARKDOWN.iter().map(|e| e.to_string()).collect());
        let all: HashSet<String> = associations.iter().flat_map(extensions).collect();
        assert!(CODE.iter().all(|e| all.contains(*e)));
        // RTF is with the formatted documents, not with plain text.
        let rtf = associations.iter().map(extensions).find(|e| e.contains("rtf")).unwrap();
        assert!(rtf.contains("docx") && !rtf.contains("txt"));
    }
}
