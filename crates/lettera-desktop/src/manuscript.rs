//! The manuscript of a project: its chapters one after the other, in one file.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;

use lettera_config::settings::Settings;
use lettera_disk::text_codec::decode_text;
use lettera_disk::{FileEntry, atomic_write, read_capped, read_folder};
use lettera_formats::export::{ExportOptions, LineSpacing, Margins, PageNumbers};
use lettera_formats::{docx, markdown, odt};
use lettera_model::{Node, NodeType, Value};
use lettera_pdf::Pages;
use lettera_project::binder::{DirEntry, MANIFEST_NAME, Manifest, new_manifest, project_candidates, sync};
use lettera_project::compile;
use lettera_project::json::{Json, Object};
use lettera_workspace::paths::folder;

use crate::export::{self, Format, PAGE_BREAK};

/// What is between two chapters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Separator {
    Page,
    Rule,
    Space,
}

/// The value of a variable, that may be a number. Not of a list, or of nothing.
fn as_text(value: &Json) -> Option<String> {
    match value {
        Json::String(text) => Some(text.lossy().into_owned()),
        Json::Number(number) => Some(lettera_model::js_number(*number)),
        Json::Bool(is_true) => Some(is_true.to_string()),
        _ => None,
    }
}

/// How the manuscript is made. The project remembers it.
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    pub separator: Separator,
    /// If each chapter begins with its title.
    pub titles: bool,
    /// The level of those titles, from 1 to 3.
    pub level: u8,
    pub font: String,
    pub size: f64,
    pub spacing: LineSpacing,
    pub margins: Margins,
    pub numbers: bool,
    pub numbers_at: PageNumbers,
    pub variables: BTreeMap<String, String>,
}

impl Style {
    /// The one that a project remembers. What it does not say is as in a new one.
    pub fn of(manifest: &Manifest) -> Self {
        let saved = |name: &str| manifest.json().get("compileConfig").and_then(|config| config.get(name));
        let word = |name: &str| saved(name).and_then(Json::as_str).unwrap_or_default();
        let is_on = |name: &str| !matches!(saved(name), Some(Json::Bool(false)));
        let number = |name: &str, least: f64, most: f64, usual: f64| match saved(name) {
            Some(Json::Number(number)) if number.is_finite() => number.clamp(least, most),
            _ => usual,
        };
        let variables = match saved("variables") {
            Some(Json::Object(all)) => {
                all.iter().filter_map(|(key, value)| Some((key.lossy().into_owned(), as_text(value)?))).collect()
            }
            _ => BTreeMap::new(),
        };
        Self {
            separator: match &*word("separator") {
                "horizontalRule" => Separator::Rule,
                "extraSpace" => Separator::Space,
                _ => Separator::Page,
            },
            titles: is_on("autoHeading"),
            level: number("headingLevel", 1., 3., 1.) as u8,
            font: Some(word("fontFamily").into_owned()).filter(|font| !font.is_empty()).unwrap_or("Literata".into()),
            size: number("fontSizePt", 6., 72., 11.),
            spacing: match &*word("lineSpacing") {
                "single" => LineSpacing::Single,
                "double" => LineSpacing::Double,
                _ => LineSpacing::OnePointFive,
            },
            margins: match &*word("margins") {
                "narrow" => Margins::Narrow,
                "wide" => Margins::Wide,
                _ => Margins::Normal,
            },
            numbers: is_on("pageNumbers"),
            numbers_at: match &*word("pageNumberPosition") {
                "bottomRight" => PageNumbers::BottomRight,
                _ => PageNumbers::BottomCenter,
            },
            variables,
        }
    }

    /// What the project remembers of it, with the chapters: the chosen ones, and all in their order.
    /// What `old` says of things that are not known here stays.
    fn to_json(&self, old: Option<&Json>, chosen: Vec<Json>, order: Vec<Json>) -> Json {
        let mut all = match old {
            Some(Json::Object(old)) => old.clone(),
            _ => Object::new(),
        };
        // Those that are not texts stay as they are, if nobody changed them.
        let mut variables = match all.get("variables") {
            Some(Json::Object(old)) => old.clone(),
            _ => Object::new(),
        };
        let texts: HashMap<_, _> = variables.iter().filter_map(|(key, value)| Some((key.lossy().into_owned(), as_text(value)?))).collect();
        variables.remove(|key| texts.contains_key(key) && !self.variables.contains_key(key));
        for (key, value) in self.variables.iter().filter(|(key, value)| texts.get(*key) != Some(*value)) {
            variables.set(key, Json::string(value));
        }
        let word = |name: &str, value: &str, all: &mut Object| all.set(name, Json::string(value));
        word("separator", match self.separator {
            Separator::Page => "pageBreak",
            Separator::Rule => "horizontalRule",
            Separator::Space => "extraSpace",
        }, &mut all);
        all.set("autoHeading", Json::Bool(self.titles));
        all.set("headingLevel", Json::Number(self.level.into()));
        word("fontFamily", &self.font, &mut all);
        all.set("fontSizePt", Json::Number(self.size));
        word("lineSpacing", match self.spacing {
            LineSpacing::Single => "single",
            LineSpacing::OnePointFive => "onePointFive",
            LineSpacing::Double => "double",
        }, &mut all);
        word("margins", match self.margins {
            Margins::Narrow => "narrow",
            Margins::Normal => "normal",
            Margins::Wide => "wide",
        }, &mut all);
        all.set("pageNumbers", Json::Bool(self.numbers));
        word("pageNumberPosition", match self.numbers_at {
            PageNumbers::BottomCenter => "bottomCenter",
            PageNumbers::BottomRight => "bottomRight",
        }, &mut all);
        all.set("selectedDocIds", Json::Array(chosen));
        all.set("docOrder", Json::Array(order));
        all.set("variables", Json::Object(variables));
        Json::Object(all)
    }

    fn inches(&self) -> f64 {
        match self.margins {
            Margins::Narrow => 0.7,
            Margins::Normal => 1.,
            Margins::Wide => 1.3,
        }
    }
}

/// Why there is no project to open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trouble {
    /// The file of the project is not one. It is not written over.
    Unreadable(String),
    /// A new one could not be made.
    NotMade(String),
}

/// If a folder is the one of a project.
pub fn is_project(folder: &Path) -> bool {
    folder.join(MANIFEST_NAME).exists()
}

/// How many folders above a document, or above the open folder, may be the one of the project.
const ABOVE: usize = 4;

/// The project that a folder is in: its own, or the one of a folder above it.
pub fn project_of(folder: &str) -> Option<PathBuf> {
    project_candidates(folder, ABOVE).into_iter().map(PathBuf::from).find(|folder| is_project(folder))
}

/// The title of a project, or the name of its folder.
pub fn title(folder: &Path) -> String {
    let name = || folder.file_name().map_or("Manuscript".into(), |name| name.to_string_lossy().into_owned());
    read_manifest(folder).ok().and_then(|manifest| title_in(&manifest)).unwrap_or_else(name)
}

fn title_in(manifest: &Manifest) -> Option<String> {
    let title = manifest.json().get("title").and_then(Json::as_str).filter(|title| !title.trim().is_empty());
    title.map(|title| title.into_owned())
}

/// A project that is open, to make its manuscript.
pub struct Project {
    pub folder: PathBuf,
    pub title: String,
    /// In the order of the manuscript.
    pub chapters: Vec<Arc<Chapter>>,
    /// The names of those that are in it.
    pub chosen: HashSet<String>,
    pub style: Style,
    manifest: Manifest,
}

/// How deep the folder of a project is read.
const LEVELS: usize = 12;

fn entries(folder: &Path) -> Result<Vec<DirEntry>, String> {
    fn entry(file: FileEntry) -> DirEntry {
        let children = file.children.unwrap_or_default().into_iter().map(entry).collect();
        DirEntry { name: file.name, is_directory: file.is_directory, children }
    }
    Ok(read_folder(folder, LEVELS)?.into_iter().map(entry).collect())
}

fn read_manifest(folder: &Path) -> Result<Manifest, String> {
    let bytes = read_capped(&folder.join(MANIFEST_NAME))?;
    let text = String::from_utf8(bytes).map_err(|error| error.to_string())?;
    let manifest = Manifest::parse(&text).map_err(|error| error.to_string())?;
    // Without a tree it is the file of something else.
    manifest.tree().map_err(|error| error.to_string())?;
    Ok(manifest)
}

fn write_manifest(folder: &Path, manifest: &Manifest) -> Result<(), String> {
    atomic_write(&folder.join(MANIFEST_NAME), manifest.to_json().as_bytes())
}

/// The values of the variables of a project, if it can be read.
pub fn variables(folder: &Path) -> Option<BTreeMap<String, String>> {
    Some(Style::of(&read_manifest(folder).ok()?).variables)
}

/// Changes the value of a variable in the file of a project. The rest stays as it is.
pub fn set_variable(folder: &Path, key: &str, value: &str) -> Result<(), String> {
    let mut manifest = read_manifest(folder)?;
    let object = |json: Option<&Json>| match json {
        Some(Json::Object(object)) => object.clone(),
        _ => Object::new(),
    };
    let mut config = object(manifest.json().get("compileConfig"));
    let mut variables = object(config.get("variables"));
    variables.set(key, Json::string(value));
    config.set("variables", Json::Object(variables));
    manifest.set_compile_config(Json::Object(config));
    write_manifest(folder, &manifest)
}

impl Project {
    /// Opens the project of a folder, or makes it. The texts that are not on the disk yet are in `unsaved`.
    pub fn open(folder: PathBuf, unsaved: &HashMap<PathBuf, String>) -> Result<Self, Trouble> {
        let name = folder.file_name().map_or("Manuscript".into(), |name| name.to_string_lossy().into_owned());
        let mut new_id = || uuid::Uuid::new_v4().to_string();
        let manifest = if is_project(&folder) {
            let mut manifest = read_manifest(&folder).map_err(Trouble::Unreadable)?;
            // The files that were written after it was made.
            let files = entries(&folder).unwrap_or_default();
            let repaired = manifest.repair_ids(&mut new_id);
            let added = sync(&mut manifest, &files, &mut new_id).map_err(|error| Trouble::Unreadable(error.to_string()))?;
            if (repaired || added)
                && let Err(error) = write_manifest(&folder, &manifest)
            {
                crate::report::complain!("the new chapters are not in the project: {error}");
            }
            manifest
        } else {
            let manifest = new_manifest(&name, &entries(&folder).map_err(Trouble::NotMade)?, &mut new_id);
            write_manifest(&folder, &manifest).map_err(Trouble::NotMade)?;
            manifest
        };
        let unreadable = |error: lettera_project::Error| Trouble::Unreadable(error.to_string());
        let mut all: HashMap<_, _> = HashMap::new();
        let mut names = Vec::new();
        for chapter in chapters(&folder, &manifest, unsaved).map_err(unreadable)? {
            names.push(chapter.file.id.clone());
            all.insert(chapter.file.id.clone(), Arc::new(chapter));
        }
        let (order, chosen) = compile::saved_choice(&manifest).map_err(unreadable)?;
        let choice = compile::selection(&names, &order, &chosen);
        Ok(Self {
            title: title_in(&manifest).unwrap_or(name),
            chapters: choice.order.iter().filter_map(|id| all.remove(id)).collect(),
            chosen: choice.selected.into_iter().collect(),
            style: Style::of(&manifest),
            manifest,
            folder,
        })
    }

    /// The chapters that go in the manuscript.
    pub fn wanted(&self) -> Vec<Arc<Chapter>> {
        let wanted = |chapter: &&Arc<Chapter>| !chapter.file.missing && self.chosen.contains(&chapter.file.id);
        self.chapters.iter().filter(wanted).cloned().collect()
    }

    /// Writes how the manuscript is made in the file of the project, if it changed.
    pub fn save(&mut self) -> Result<(), String> {
        let items = compile::flatten(&self.manifest).map_err(|error| error.to_string())?;
        // As they are in the file: they may not be texts.
        let ids: HashMap<_, _> = items.iter().filter_map(|item| Some((item.id(), item.field("id")?))).collect();
        let list = |all: bool| {
            let chapters = self.chapters.iter().map(|chapter| &chapter.file.id).filter(|id| all || self.chosen.contains(*id));
            chapters.filter_map(|id| ids.get(id).map(|id| (*id).clone())).collect()
        };
        let config = |manifest: &Manifest| self.style.to_json(manifest.json().get("compileConfig"), list(false), list(true));
        if self.manifest.json().get("compileConfig") == Some(&config(&self.manifest)) {
            return Ok(());
        }
        // Someone else may have written it since then.
        let mut now = read_manifest(&self.folder)?;
        now.set_compile_config(config(&now));
        write_manifest(&self.folder, &now)?;
        self.manifest = now;
        Ok(())
    }
}

/// A chapter, and what is in it. A file that is not there, or that is not a text, has nothing.
#[derive(Debug, Clone)]
pub struct Chapter {
    pub file: compile::Document,
    doc: Option<Node>,
}

/// The chapters of the project in a folder, in the order of its tree.
fn chapters(folder: &Path, manifest: &Manifest, unsaved: &HashMap<PathBuf, String>) -> Result<Vec<Chapter>, lettera_project::Error> {
    let items = compile::flatten(manifest)?;
    let whole = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
    let chapters = items.into_iter().filter_map(|item| {
        let path = item.path()?;
        // A project that comes from someone else does not take files from outside of it.
        let inside = Path::new(&path).components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        let path = folder.join(path);
        let on_disk = || Some(decode_text(&read_capped(&path).ok()?).ok()?.text.replace("\r\n", "\n"));
        // Nor through a link.
        let inside = inside && (!path.exists() || path.canonicalize().is_ok_and(|path| path.starts_with(&whole)));
        let text = inside.then(|| unsaved.get(&path).cloned().or_else(on_disk)).flatten();
        // The head of a file is not a part of the manuscript.
        let body = text.map(|text| markdown::split_frontmatter(&text).1.to_owned());
        let doc = body.as_deref().and_then(|body| markdown::read(body, None).ok());
        let file = compile::Document::new(item, body.filter(|_| doc.is_some()))?;
        Some(Chapter { file, doc })
    });
    Ok(chapters.collect())
}

/// Makes a chapter ready to be with the others: its pictures are looked for from its own folder, and
/// its notes are not those of another chapter with the same number: they are counted after the `notes`
/// of the chapters before. Gives the last number.
fn settle(node: &mut Node, home: &Path, chapter: usize, notes: f64) -> f64 {
    let mut last = notes;
    match (&node.kind, node.attrs.get("src"), node.attrs.get("id")) {
        (NodeType::Image, Some(Value::String(src)), _) if !export::is_data(src) && !src.contains("://") => {
            if let Some(path) = export::picture_path(Some(home), src) {
                node.attrs.insert("src", Value::String(path.to_string_lossy().into_owned()));
            }
        }
        (NodeType::FootnoteRef | NodeType::FootnoteContent, _, id) => {
            let own = match (id, node.attrs.get("index")) {
                (Some(Value::String(id)), _) if !id.is_empty() => id.clone(),
                (_, Some(Value::Number(index))) => format!("#{index}"),
                _ => String::new(),
            };
            node.attrs.insert("id", Value::String(format!("chapter-{chapter}:{own}")));
            if let Some(Value::Number(index)) = node.attrs.get("index") {
                last = notes + index;
                node.attrs.insert("index", Value::Number(last));
            }
        }
        _ => {}
    }
    node.content.iter_mut().fold(last, |last, child| last.max(settle(child, home, chapter, notes)))
}

/// One document with all the chapters.
fn join(root: &Path, chapters: &[Arc<Chapter>], style: &Style) -> Node {
    let mut all = Node::new(NodeType::Doc);
    let mut notes = 0.;
    let there = chapters.iter().filter_map(|chapter| Some((&chapter.file, chapter.doc.clone()?)));
    for (ix, (file, mut doc)) in there.enumerate() {
        if ix > 0 {
            match style.separator {
                Separator::Page => all.content.push(Node::new(NodeType::Other(PAGE_BREAK.into()))),
                Separator::Rule => all.content.push(Node::new(NodeType::HorizontalRule)),
                Separator::Space => all.content.extend([(); 3].map(|()| Node::new(NodeType::Paragraph))),
            }
        }
        if style.titles && !file.title.is_empty() {
            let mut text = Node::new(NodeType::Text);
            text.text = Some(file.title.clone());
            let mut title = Node::new(NodeType::Heading);
            title.attrs.insert("level", Value::Number(style.level.into()));
            title.content.push(text);
            all.content.push(title);
        }
        let path = root.join(&file.path);
        notes = settle(&mut doc, Path::new(folder(&path.to_string_lossy())), ix, notes);
        all.content.append(&mut doc.content);
    }
    all
}

/// Gives the pictures that are inside a folder their path from there, so that they are found also when the
/// folder goes somewhere else. What ends an address in Markdown is written with a code.
fn to_relative(node: &mut Node, folder: &Path) {
    if node.kind == NodeType::Image
        && let Some(Value::String(src)) = node.attrs.get("src")
        && Path::new(src).is_absolute()
    {
        let path = Path::new(src).strip_prefix(folder).unwrap_or(Path::new(src)).to_string_lossy().into_owned();
        let path = if cfg!(windows) { path.replace('\\', "/") } else { path };
        let code = |c: char| if " %()<>\"?#\\".contains(c) { format!("%{:02X}", c as u32) } else { c.to_string() };
        node.attrs.insert("src", Value::String(path.chars().map(code).collect()));
    }
    node.content.iter_mut().for_each(|child| to_relative(child, folder));
}

/// Puts their values in the place of the variables: a browser does not know them.
fn fill(node: &mut Node, variables: &BTreeMap<String, String>) {
    if node.kind == NodeType::Variable
        && let Some(Value::String(key)) = node.attrs.get("key")
        && let Some(value) = variables.get(key).filter(|value| !value.is_empty())
    {
        let mut text = Node::new(NodeType::Text);
        text.text = Some(value.clone());
        text.marks = std::mem::take(&mut node.marks);
        *node = text;
    }
    node.content.iter_mut().for_each(|child| fill(child, variables));
}

/// The file of the manuscript, from the chapters that the user wants, in their order.
pub fn bytes(folder: &Path, chapters: &[Arc<Chapter>], title: &str, style: &Style, format: Format, settings: &Settings) -> Result<Vec<u8>, String> {
    let doc = || join(folder, chapters, style);
    match format {
        Format::Markdown => {
            let mut doc = doc();
            // Markdown has no pages: a line divides the chapters.
            for node in doc.content.iter_mut().filter(|node| node.kind == NodeType::Other(PAGE_BREAK.into())) {
                *node = Node::new(NodeType::HorizontalRule);
            }
            to_relative(&mut doc, folder);
            markdown::write(&doc, None).map(String::into_bytes).map_err(|error| error.to_string())
        }
        Format::Html => {
            let mut doc = doc();
            fill(&mut doc, &style.variables);
            // It goes in a style, where it could end it.
            let font: String = style.font.chars().filter(|c| c.is_alphanumeric() || " -_".contains(*c)).collect();
            let height = match style.spacing {
                LineSpacing::Single => 1.4,
                LineSpacing::OnePointFive => 1.6,
                LineSpacing::Double => 2.,
            };
            let own = format!(
                "p:empty {{ min-height: 1em; }}\n@page {{ margin: {}in; }}\nbody {{ font-family: '{font}', Georgia, serif; font-size: {}pt; line-height: {height}; }}\n\
                 @media print {{ body {{ margin: 0; padding: 0; max-width: none; }} }}\n",
                style.inches(),
                style.size,
            );
            Ok(export::page(doc, title, None, &own, settings).into_bytes())
        }
        Format::Word | Format::Odt => {
            let doc = doc();
            let options = ExportOptions {
                variables: Some(style.variables.clone().into_iter().collect()),
                body_font: Some(style.font.clone()),
                font_size_pt: Some(style.size),
                line_spacing: Some(style.spacing),
                margins: style.margins,
                page_numbers: style.numbers.then_some(style.numbers_at),
                ..export::options(&doc, title, None, settings)
            };
            if format == Format::Word {
                docx::write(&doc, &options).map_err(|error| error.to_string())
            } else {
                odt::write(&doc, &options).map_err(|error| error.to_string())
            }
        }
        Format::Pdf => export::to_pdf(&pages(folder, chapters, title, style, settings)?),
    }
}

/// The pages of the manuscript.
pub fn pages(folder: &Path, chapters: &[Arc<Chapter>], title: &str, style: &Style, settings: &Settings) -> Result<Pages, String> {
    let options = lettera_pdf::Options {
        title: title.to_owned(),
        language: export::language(settings),
        size: style.size,
        line_height: match style.spacing {
            LineSpacing::Single => 1.,
            LineSpacing::OnePointFive => 1.5,
            LineSpacing::Double => 2.,
        },
        margin: 72. * style.inches(),
        page_numbers: style.numbers.then_some(match style.numbers_at {
            PageNumbers::BottomCenter => lettera_pdf::PageNumbers::Center,
            PageNumbers::BottomRight => lettera_pdf::PageNumbers::Right,
        }),
        font: Some(style.font.clone()),
        variables: style.variables.clone().into_iter().collect(),
        ..lettera_pdf::Options::default()
    };
    export::pages(&join(folder, chapters, style), None, &options)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const PROJECT: &str = r#"{"binderVersion":"1","title":"Libro","tree":[
        {"id":"a","type":"file","path":"uno.md","title":"Uno"},
        {"id":"p","type":"folder","title":"Parte","children":[{"id":"b","type":"file","path":"parte/due.md","title":"Due & <tre>"}]},
        {"id":"c","type":"file","path":"non-c-e.md","title":"Perso"},
        {"id":"d","type":"file","path":"../segreto.md","title":"Fuori"}],
        "compileConfig":{"separator":"pageBreak","autoHeading":true,"headingLevel":2,"fontFamily":"Inter","fontSizePt":12,
        "lineSpacing":"double","margins":"wide","pageNumbers":true,"pageNumberPosition":"bottomRight","variables":{"nome":"Ada"}}}"#;

    /// A project with two chapters that have a note with the same number, and a picture.
    fn project() -> (tempfile::TempDir, Vec<Arc<Chapter>>, Style) {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("libro");
        std::fs::create_dir_all(folder.join("parte")).unwrap();
        std::fs::write(root.path().join("segreto.md"), "segreto").unwrap();
        std::fs::write(folder.join("uno.md"), "---\ntesta: si\n---\n\nCiao {{nome}}[^1].\n\n[^1]: Nota di uno").unwrap();
        std::fs::write(folder.join("parte/due.md"), "Fine[^1].\n\n![foto](la%20citt%C3%A0.png)\n\n[^1]: Nota di due").unwrap();
        let mut picture = std::io::Cursor::new(Vec::new());
        image::DynamicImage::new_rgb8(2, 2).write_to(&mut picture, image::ImageFormat::Png).unwrap();
        std::fs::write(folder.join("parte/la città.png"), picture.into_inner()).unwrap();
        let manifest = Manifest::parse(PROJECT).unwrap();
        let chapters = chapters(&folder, &manifest, &HashMap::new()).unwrap().into_iter().map(Arc::new).collect();
        (root, chapters, Style::of(&manifest))
    }

    fn file(format: Format) -> Vec<u8> {
        let (root, chapters, style) = project();
        bytes(&root.path().join("libro"), &chapters, "Libro", &style, format, &Settings::default()).unwrap()
    }

    #[test]
    fn what_is_not_in_the_project_is_missing() {
        let (_root, chapters, _) = project();
        let missing: Vec<_> = chapters.iter().map(|chapter| (chapter.file.title.as_str(), chapter.file.missing)).collect();
        assert_eq!(missing, [("Uno", false), ("Due & <tre>", false), ("Perso", true), ("Fuori", true)]);
    }

    #[test]
    fn a_project_without_settings_has_those_of_a_new_one() {
        let new = lettera_project::binder::new_manifest("Libro", &[], &mut String::new);
        let none = Manifest::parse(r#"{"title":"Libro","tree":[]}"#).unwrap();
        assert_eq!(Style::of(&new), Style::of(&none));
    }

    #[test]
    fn a_project_remembers_what_was_chosen_and_what_it_does_not_know() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("Libro");
        std::fs::create_dir(&folder).unwrap();
        for name in ["a.md", "b.txt", "c.md", "foto.png"] {
            std::fs::write(folder.join(name), "due parole").unwrap();
        }
        let open = || Project::open(folder.clone(), &HashMap::new()).unwrap();
        let titles = |project: &Project| project.chapters.iter().map(|chapter| chapter.file.title.clone()).collect::<Vec<_>>();
        let mut project = open();
        assert_eq!((project.title.as_str(), titles(&project), project.chosen.len()), ("Libro", vec!["a".into(), "b".into(), "c".into()], 3));
        let file = folder.join(MANIFEST_NAME);
        let new = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, new.replacen("\"binderVersion\"", "\"futuro\": 1,\n  \"binderVersion\"", 1).replacen("\"separator\"", "\"nuovo\": 2, \"separator\"", 1)).unwrap();
        project.chapters.swap(0, 2);
        project.chosen.remove(&project.chapters[1].file.id);
        project.style.level = 3;
        project.style.variables.insert("nome".into(), "Ada".into());
        project.save().unwrap();
        let first = std::fs::read_to_string(&file).unwrap();
        std::fs::write(&file, first.replacen("\"nome\"", "\"anno\": 2026, \"lista\": [1], \"nome\"", 1)).unwrap();
        let mut with_a_number = open();
        assert_eq!(with_a_number.style.variables["anno"], "2026");
        with_a_number.style.variables.remove("nome");
        with_a_number.save().unwrap();
        let kept = std::fs::read_to_string(&file).unwrap();
        assert!(kept.contains("\"anno\": 2026") && kept.contains("\"lista\": [") && !kept.contains("\"nome\""), "{kept}");
        std::fs::write(&file, first).unwrap();
        // A chapter that is written later goes at the end.
        std::fs::write(folder.join("0.md"), "").unwrap();
        let again = open();
        assert_eq!(titles(&again), ["c", "b", "a", "0"]);
        assert_eq!((again.wanted().len(), &again.style), (3, &project.style));
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("\"futuro\": 1") && text.contains("\"nuovo\": 2"), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn a_link_does_not_lead_out_of_the_project() {
        let root = tempfile::tempdir().unwrap();
        let folder = root.path().join("libro");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(root.path().join("segreto.md"), "segreto").unwrap();
        std::fs::write(folder.join("vero.md"), "vero").unwrap();
        std::os::unix::fs::symlink("vero.md", folder.join("dentro.md")).unwrap();
        std::os::unix::fs::symlink("../segreto.md", folder.join("fuori.md")).unwrap();
        let manifest = r#"{"tree":[{"id":"1","type":"file","path":"dentro.md"},{"id":"2","type":"file","path":"fuori.md"}]}"#;
        let chapters = chapters(&folder, &Manifest::parse(manifest).unwrap(), &HashMap::new()).unwrap();
        assert_eq!(chapters.iter().map(|chapter| chapter.file.missing).collect::<Vec<_>>(), [false, true]);
    }

    #[test]
    fn a_ruined_project_is_not_written_over() {
        let root = tempfile::tempdir().unwrap();
        for ruined in ["{ \"title\": ", "[]", ""] {
            std::fs::write(root.path().join(MANIFEST_NAME), ruined).unwrap();
            assert!(matches!(Project::open(root.path().to_owned(), &HashMap::new()), Err(Trouble::Unreadable(_))));
            assert_eq!(std::fs::read_to_string(root.path().join(MANIFEST_NAME)).unwrap(), ruined);
        }
    }

    #[test]
    fn the_markdown_has_the_chapters_without_their_heads() {
        let text = String::from_utf8(file(Format::Markdown)).unwrap();
        assert!(text.starts_with("## Uno\n\nCiao {{nome}}[^"), "{text}");
        assert!(!text.contains("testa") && !text.contains("segreto") && !text.contains("Perso"));
        assert_eq!(text.matches("\n---\n").count(), 1);
        assert!(text.contains("](parte/la%20città.png)"), "{text}");
        // Each note is that of its own chapter.
        let again = markdown::read(&text, None).unwrap();
        let mut notes = Vec::new();
        fn find(node: &Node, notes: &mut Vec<(bool, String)>) {
            if matches!(node.kind, NodeType::FootnoteRef | NodeType::FootnoteContent) {
                let Some(Value::String(id)) = node.attrs.get("id") else { panic!("a note without a name") };
                notes.push((node.kind == NodeType::FootnoteRef, id.clone()));
            }
            node.content.iter().for_each(|child| find(child, notes));
        }
        find(&again, &mut notes);
        let of = |cited: bool| notes.iter().filter(|note| note.0 == cited).map(|note| &note.1).collect::<Vec<_>>();
        assert_eq!((of(true).len(), of(true)), (2, of(false)), "{text}");
        assert_ne!(of(true)[0], of(true)[1], "{text}");
    }

    #[test]
    fn the_page_has_pictures_values_and_the_notes_of_each_chapter() {
        let text = String::from_utf8(file(Format::Html)).unwrap();
        for part in ["Ciao Ada", "data:image/png;base64,", "Due &amp; &lt;tre&gt;", "Nota di uno", "Nota di due", "'Inter'", "12pt", "1.3in"] {
            assert!(text.contains(part), "{part} is not in {text}");
        }
        assert_eq!(text.matches("break-before: page").count(), 1);
        assert!(text.contains("chapter-0:") && text.contains("chapter-1:"));
        // They are clicked also in the chapters after the first.
        for part in ["id=\"cite-2\"", "href=\"#note-2\"", "id=\"note-2\"", "href=\"#cite-2\""] {
            assert_eq!(text.matches(part).count(), 1, "{part} in {text}");
        }
    }

    #[test]
    fn word_and_writer_read_the_chapters_again() {
        for (format, read) in [(Format::Word, docx::read as fn(&[u8], &str) -> _), (Format::Odt, odt::read)] {
            let again = read(&file(format), "").unwrap();
            let text = markdown::write(&again.document, None).unwrap();
            for part in ["## Uno", "Ciao Ada", "Nota di uno", "Nota di due"] {
                assert!(text.contains(part), "{part} is not in {text}");
            }
            assert_eq!(again.images.len(), 1);
        }
    }

    #[test]
    fn each_chapter_has_its_page_in_word_and_the_pages_have_a_number() {
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file(Format::Word))).unwrap();
        let names: Vec<String> = zip.file_names().map(|name| name.unwrap().into_owned()).collect();
        assert!(names.iter().any(|name| name.starts_with("word/footer")), "{names:?}");
        let mut body = String::new();
        std::io::Read::read_to_string(&mut zip.by_name("word/document.xml").unwrap(), &mut body).unwrap();
        assert_eq!(body.matches("<w:pageBreakBefore").count(), 1);
    }

    #[test]
    fn each_chapter_has_its_page_in_the_pdf() {
        let (root, chapters, mut style) = project();
        let folder = root.path().join("libro");
        // Also with a font that no system has.
        style.font = "Non \"esiste\"".into();
        for (separator, count) in [(Separator::Page, 2), (Separator::Rule, 1), (Separator::Space, 1)] {
            style.separator = separator;
            let file = bytes(&folder, &chapters, "Libro", &style, Format::Pdf, &Settings::default()).unwrap();
            let text = String::from_utf8_lossy(&file);
            assert!(text.contains(&format!("/Count {count}")), "{separator:?}");
            assert!(text.contains("/Subtype /Image") || text.contains("/Subtype/Image"), "the picture is there");
        }
    }
}
