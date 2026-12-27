//! The binder: the manifest of a project, `lettera.json`, and the tree of its documents. The port of
//! the pure part of `src/lib/binder.ts`.

use std::collections::HashSet;

use crate::compile::Config;
use crate::js::{is_truthy, to_js_string};
use crate::json::{self, Json, Object, Text, MAX_DEPTH};
use crate::Error;

/// Name of the manifest, in the folder of the project.
pub const MANIFEST_NAME: &str = "lettera.json";

/// The version of a new manifest.
pub const BINDER_VERSION: &str = "1";

/// `MARKDOWN_EXTENSIONS` of `document-formats.ts`.
pub const MARKDOWN_EXTENSIONS: &[&str] = &["md", "markdown", "mdown", "mkd"];

/// `PROSE_TEXT_EXTENSIONS` of `document-formats.ts`.
pub const PROSE_EXTENSIONS: &[&str] = &["txt", "text"];

/// What is read as a written document, however it opens: MDX too, that opens as code because the
/// editor would drop its components. `TEXT_DOCUMENT_EXTENSIONS` of `document-formats.ts`.
pub fn is_text_document(extension: &str) -> bool {
    MARKDOWN_EXTENSIONS.contains(&extension) || PROSE_EXTENSIONS.contains(&extension) || extension == "mdx"
}

/// A manifest, kept whole as it was read, so that writing it again keeps the order of its keys and
/// the fields this version does not know.
#[derive(Debug, Clone, PartialEq)]
pub struct Manifest(Json);

/// A node of the tree of a manifest.
#[derive(Debug, Clone, Copy)]
pub struct Item<'a>(&'a Json);

impl<'a> Item<'a> {
    pub fn field(&self, name: &str) -> Option<&'a Json> {
        self.0.get(name)
    }

    /// The identifier, as text to compare it with: a value that is not a string cannot be mistaken
    /// for one.
    pub fn id(&self) -> String {
        id_key(self.field("id"))
    }

    pub fn is_file(&self) -> bool {
        self.field("type").and_then(Json::as_str).as_deref() == Some("file")
    }

    /// The path relative to the project, if there is one; a value that is not a string is turned
    /// into one, as when the app joins it to the folder.
    pub fn path(&self) -> Option<String> {
        let path = self.field("path").filter(|p| is_truthy(Some(p)))?;
        Some(to_js_string(Some(path)))
    }

    /// The title as it gets printed: a missing one is `undefined`, as in the app.
    pub fn title(&self) -> String {
        to_js_string(self.field("title"))
    }

    /// The children. A string has characters for children, which are nothing.
    pub fn children(&self) -> Result<&'a [Json], Error> {
        match self.field("children") {
            Some(Json::Array(items)) => Ok(items),
            Some(Json::String(_)) => Ok(&[]),
            other if !is_truthy(other) => Ok(&[]),
            _ => Err(Error::NotAList("children")),
        }
    }
}

pub(crate) fn id_key(id: Option<&Json>) -> String {
    match id {
        Some(Json::String(s)) => s.lossy().into_owned(),
        Some(other) => format!("\0{}", other.to_pretty()),
        None => "\0undefined".to_owned(),
    }
}

/// Calls `visit` on every item of a tree, parents before children.
pub(crate) fn walk<'a>(items: &'a [Json], visit: &mut impl FnMut(Item<'a>)) -> Result<(), Error> {
    for value in items {
        if *value == Json::Null {
            return Err(Error::NotAList("tree"));
        }
        let item = Item(value);
        visit(item);
        walk(item.children()?, visit)?;
    }
    Ok(())
}

impl Manifest {
    /// Reads `lettera.json`. Any JSON is taken; see [`Manifest::is_project`].
    pub fn parse(source: &str) -> Result<Self, Error> {
        json::parse(source).map(Manifest)
    }

    /// False for `null`, `false`, `0` and `""`, which the app takes as no project.
    pub fn is_project(&self) -> bool {
        is_truthy(Some(&self.0))
    }

    pub fn json(&self) -> &Json {
        &self.0
    }

    pub fn title(&self) -> String {
        to_js_string(self.0.get("title"))
    }

    /// The top of the tree. A string, which the app would take apart into characters, is an error
    /// here, so that it is never rewritten that way.
    pub fn tree(&self) -> Result<&[Json], Error> {
        match self.0.get("tree") {
            Some(Json::Array(items)) => Ok(items),
            _ => Err(Error::NotAList("tree")),
        }
    }

    /// Gives a new name to the files that have none, or that have the one of another file before them: they
    /// could not be told apart. True if there were some.
    pub fn repair_ids(&mut self, new_id: &mut impl FnMut() -> String) -> bool {
        fn repair(items: &mut [Json], seen: &mut HashSet<String>, new_id: &mut dyn FnMut() -> String) -> bool {
            let mut some = false;
            for value in items {
                let item = Item(value);
                let has_name = !matches!(item.field("id"), None | Some(Json::Null));
                let bad = item.is_file() && !(has_name && seen.insert(item.id()));
                let Json::Object(object) = value else { continue };
                if bad {
                    object.set("id", Json::string(&new_id()));
                }
                some |= bad;
                if let Some(Json::Array(children)) = object.get_mut("children") {
                    some |= repair(children, seen, new_id);
                }
            }
            some
        }
        match &mut self.0 {
            Json::Object(object) => match object.get_mut("tree") {
                Some(Json::Array(tree)) => repair(tree, &mut HashSet::new(), new_id),
                _ => false,
            },
            _ => false,
        }
    }

    /// Puts the settings of the compilation in place of those it has. The rest stays as it is.
    pub fn set_compile_config(&mut self, config: Json) {
        if let Json::Object(object) = &mut self.0 {
            object.set("compileConfig", config);
        }
    }

    /// The text to write, `JSON.stringify(manifest, null, 2)`.
    pub fn to_json(&self) -> String {
        self.0.to_pretty()
    }
}

/// An entry of a folder, as `read_directory` gives it.
#[derive(Debug, Clone, Default)]
pub struct DirEntry {
    pub name: String,
    pub is_directory: bool,
    pub children: Vec<DirEntry>,
}

/// A new node of the tree.
#[derive(Debug, Clone, PartialEq)]
pub enum BinderItem {
    File { id: String, path: String, title: String },
    Folder { id: String, title: String, children: Vec<BinderItem> },
}

impl BinderItem {
    pub fn to_value(&self) -> Json {
        let mut o = Object::new();
        match self {
            BinderItem::File { id, path, title } => {
                o.push("id", Json::string(id));
                o.push("type", Json::string("file"));
                o.push("path", Json::string(path));
                o.push("title", Json::string(title));
            }
            BinderItem::Folder { id, title, children } => {
                o.push("id", Json::string(id));
                o.push("type", Json::string("folder"));
                o.push("title", Json::string(title));
                o.push("children", Json::Array(children.iter().map(BinderItem::to_value).collect()));
            }
        }
        Json::Object(o)
    }
}

/// The tree of the text documents of a folder, and of the folders that contain some. Paths are
/// relative to the project. `new_id` is called once per item, after those of its children.
pub fn build_tree(entries: &[DirEntry], new_id: &mut impl FnMut() -> String) -> Vec<BinderItem> {
    build_level(entries, "", 0, new_id)
}

fn build_level(
    entries: &[DirEntry],
    parent: &str,
    depth: usize,
    new_id: &mut dyn FnMut() -> String,
) -> Vec<BinderItem> {
    let mut items = Vec::new();
    for entry in entries {
        let name = entry.name.as_str();
        let path = if parent.is_empty() { name.to_owned() } else { format!("{parent}/{name}") };
        if entry.is_directory {
            // The tree has to stay readable: each level is two of JSON.
            if depth >= MAX_DEPTH / 2 - 2 {
                continue;
            }
            let children = build_level(&entry.children, &path, depth + 1, new_id);
            if !children.is_empty() {
                items.push(BinderItem::Folder { id: new_id(), title: name.to_owned(), children });
            }
        } else {
            // Without a dot the whole name counts as the extension, as in the app.
            let extension = name.rsplit('.').next().unwrap_or(name).to_lowercase();
            if !is_text_document(&extension) {
                continue;
            }
            let title = match name.rfind('.') {
                Some(dot) if dot > 0 => &name[..dot],
                _ => name,
            };
            items.push(BinderItem::File { id: new_id(), path, title: title.to_owned() });
        }
    }
    items
}

fn new_files<'a>(items: &'a [BinderItem], known: &HashSet<Text>, out: &mut Vec<&'a BinderItem>) {
    for item in items {
        match item {
            BinderItem::File { path, .. } => {
                if !path.is_empty() && !known.contains(&Text::Utf8(path.clone())) {
                    out.push(item);
                }
            }
            BinderItem::Folder { children, .. } => new_files(children, known, out),
        }
    }
}

/// Appends to the top of the tree the documents of the folder that it does not have yet, leaving the
/// rest as it is. True if something was added. The pure part of `syncManifestWithFolder`.
pub fn sync(
    manifest: &mut Manifest,
    entries: &[DirEntry],
    new_id: &mut impl FnMut() -> String,
) -> Result<bool, Error> {
    let mut known = HashSet::new();
    walk(manifest.tree()?, &mut |item| {
        if item.is_file() {
            if let Some(Json::String(path)) = item.field("path") {
                known.insert(path.clone());
            }
        }
    })?;
    let fresh = build_tree(entries, new_id);
    let mut added = Vec::new();
    new_files(&fresh, &known, &mut added);
    if added.is_empty() {
        return Ok(false);
    }
    if let Json::Object(o) = &mut manifest.0 {
        if let Some(Json::Array(tree)) = o.get_mut("tree") {
            tree.extend(added.into_iter().map(BinderItem::to_value));
        }
    }
    Ok(true)
}

/// `DEFAULT_COMPILE_CONFIG`, as written in a new manifest.
fn default_compile_config() -> Json {
    let config = Config::default();
    let mut o = Object::new();
    o.push("separator", Json::string(&config.separator));
    o.push("autoHeading", Json::Bool(config.auto_heading));
    o.push("headingLevel", Json::Number(config.heading_level));
    o.push("fontFamily", Json::string(&config.font_family));
    o.push("fontSizePt", config.font_size_pt.unwrap_or(Json::Null));
    o.push("lineSpacing", Json::string(&config.line_spacing));
    o.push("margins", Json::string(&config.margins));
    o.push("pageNumbers", Json::Bool(true));
    o.push("pageNumberPosition", Json::string("bottomCenter"));
    o.push("selectedDocIds", Json::Array(Vec::new()));
    o.push("docOrder", Json::Array(Vec::new()));
    o.push("variables", Json::Object(Object::new()));
    Json::Object(o)
}

/// The manifest of a new project on a folder (the pure part of `createProjectFromFolder`; whether
/// there is one already is for the caller to check).
pub fn new_manifest(title: &str, entries: &[DirEntry], new_id: &mut impl FnMut() -> String) -> Manifest {
    let tree = build_tree(entries, new_id).iter().map(BinderItem::to_value).collect();
    let mut o = Object::new();
    o.push("binderVersion", Json::string(BINDER_VERSION));
    o.push("title", Json::string(title));
    o.push("tree", Json::Array(tree));
    o.push("compileConfig", default_compile_config());
    Manifest(Json::Object(o))
}

/// The folders where `findProjectRoot` looks for a manifest, from `start` upwards, at most
/// `max_depth` of them (the app asks for 2, or 4).
pub fn project_candidates(start: &str, max_depth: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut dir = start;
    for _ in 0..max_depth {
        out.push(dir.to_owned());
        match dir.rfind(['/', '\\']) {
            // A separator at the very end is not removed: there the walk stops.
            Some(at) if at + 1 < dir.len() => dir = &dir[..at],
            _ => break,
        }
    }
    out
}
