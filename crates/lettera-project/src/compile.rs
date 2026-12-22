//! The compilation of a manuscript: the chapters in their order, and the Markdown and the page made
//! of them. The port of the pure part of `src/lib/compile.ts`; the HTML of the chapters comes from
//! the app.

use std::collections::HashSet;
use std::hash::Hash;

use lettera_model::js::is_space;
use lettera_model::js_number;

use crate::binder::{id_key, walk, Item, Manifest};
use crate::js::{escape_html, is_truthy, to_js_string, to_number};
use crate::json::Json;
use crate::Error;

/// The most `#` a heading is given.
const MAX_HEADING_LEVEL: f64 = 10_000.0;

/// The files of the tree of a manifest, in order, without the folders (`flattenBinderTree`).
pub fn flatten(manifest: &Manifest) -> Result<Vec<Item<'_>>, Error> {
    let mut files = Vec::new();
    walk(manifest.tree()?, &mut |item| {
        if item.is_file() {
            files.push(item);
        }
    })?;
    Ok(files)
}

/// The number of words of a chapter: what is between white space.
pub fn count_words(text: &str) -> usize {
    text.split(is_space).filter(|w| !w.is_empty()).count()
}

/// A chapter, with what its file holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Document {
    pub id: String,
    pub title: String,
    pub path: String,
    pub markdown: String,
    pub word_count: usize,
    /// The file is not there, or cannot be read.
    pub missing: bool,
}

impl Document {
    /// The chapter of a file of the tree, given its text if it could be read. `None` for an item
    /// without a path, which has no chapter.
    pub fn new(item: Item<'_>, text: Option<String>) -> Option<Self> {
        let path = item.path().filter(|_| item.is_file())?;
        let missing = text.is_none();
        let markdown = text.unwrap_or_default();
        let word_count = count_words(&markdown);
        Some(Document { id: item.id(), title: item.title(), path, markdown, word_count, missing })
    }
}

/// The chapters of the manuscript in their order, and the ones it takes in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection<T> {
    pub order: Vec<T>,
    /// Without repetitions.
    pub selected: Vec<T>,
}

/// `compileSelection`: from the chapters there are now and what was chosen last time. A chapter
/// written since then goes at the end, chosen; one that is gone drops out of the order.
pub fn selection<T: Clone + Eq + Hash>(ids: &[T], saved_order: &[T], saved_selected: &[T]) -> Selection<T> {
    fn unique<'a, T: Clone + Eq + Hash + 'a>(items: impl Iterator<Item = &'a T>) -> Vec<T> {
        let mut seen = HashSet::new();
        items.filter(|i| seen.insert(*i)).cloned().collect()
    }
    if saved_order.is_empty() {
        let chosen = if saved_selected.is_empty() { ids } else { saved_selected };
        return Selection { order: ids.to_vec(), selected: unique(chosen.iter()) };
    }
    let known: HashSet<&T> = ids.iter().collect();
    let ordered: HashSet<&T> = saved_order.iter().collect();
    let added: Vec<&T> = ids.iter().filter(|i| !ordered.contains(i)).collect();
    let order = saved_order.iter().filter(|i| known.contains(i)).chain(added.iter().copied()).cloned().collect();
    let selected = if saved_selected.is_empty() {
        unique(ids.iter())
    } else {
        unique(saved_selected.iter().chain(added.iter().copied()))
    };
    Selection { order, selected }
}

/// The saved order and choice of a manifest, for [`selection`], with identifiers as [`Item::id`]
/// gives them.
pub fn saved_choice(manifest: &Manifest) -> Result<(Vec<String>, Vec<String>), Error> {
    let list = |name: &'static str, strict: bool| {
        match manifest.json().get("compileConfig").and_then(|c| c.get(name)) {
            Some(Json::Array(items)) => Ok(items.iter().map(|i| id_key(Some(i))).collect()),
            // A string is taken apart into characters by a `Set`; as an order it cannot be filtered.
            Some(Json::String(s)) if !strict || s.lossy().is_empty() => {
                Ok(s.lossy().chars().map(String::from).collect())
            }
            None | Some(Json::Null) => Ok(Vec::new()),
            _ if !strict => Ok(Vec::new()),
            _ => Err(Error::NotAList(name)),
        }
    };
    Ok((list("docOrder", true)?, list("selectedDocIds", false)?))
}

/// The settings of the compilation that shape the text and the page. Unknown or missing values are
/// kept as the app sees them.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    /// `pageBreak`, `horizontalRule` or `extraSpace`.
    pub separator: String,
    pub auto_heading: bool,
    pub heading_level: f64,
    pub font_family: String,
    /// The value as written, if any.
    pub font_size_pt: Option<Json>,
    /// `single`, `onePointFive` or `double`.
    pub line_spacing: String,
    /// `narrow`, `normal` or `wide`.
    pub margins: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            separator: "pageBreak".to_owned(),
            auto_heading: true,
            heading_level: 1.0,
            font_family: "Literata".to_owned(),
            font_size_pt: Some(Json::Number(11.0)),
            line_spacing: "onePointFive".to_owned(),
            margins: "normal".to_owned(),
        }
    }
}

impl Config {
    /// The settings of a manifest: the default ones if it has none.
    pub fn of(manifest: &Manifest) -> Self {
        let Some(c) = manifest.json().get("compileConfig").filter(|c| **c != Json::Null) else {
            return Config::default();
        };
        let word = |name: &str| c.get(name).and_then(Json::as_str).unwrap_or_default().into_owned();
        Config {
            separator: word("separator"),
            auto_heading: is_truthy(c.get("autoHeading")),
            heading_level: to_number(c.get("headingLevel")),
            font_family: to_js_string(c.get("fontFamily")),
            font_size_pt: c.get("fontSizePt").cloned(),
            line_spacing: word("lineSpacing"),
            margins: word("margins"),
        }
    }
}

/// `"#".repeat(level)`.
fn hashes(level: f64) -> Result<String, Error> {
    let level = if level.is_nan() { 0.0 } else { level.trunc() };
    if !(0.0..=MAX_HEADING_LEVEL).contains(&level) {
        return Err(Error::HeadingLevel);
    }
    Ok("#".repeat(level as usize))
}

/// The manuscript in Markdown (`buildCompiledMarkdown`), from the chosen chapters in their order.
pub fn markdown(documents: &[Document], config: &Config) -> Result<String, Error> {
    let mut parts: Vec<String> = Vec::new();
    for (i, document) in documents.iter().enumerate() {
        if document.missing {
            continue;
        }
        // Also before the first chapter printed, if those before it are missing, as in the app.
        if i > 0 {
            match config.separator.as_str() {
                "pageBreak" | "horizontalRule" => parts.push("\n\n---\n\n".to_owned()),
                "extraSpace" => parts.push("\n\n\n".to_owned()),
                _ => {}
            }
        }
        if config.auto_heading {
            parts.push(format!("{} {}\n\n", hashes(config.heading_level)?, document.title));
        }
        parts.push(document.markdown.clone());
    }
    Ok(parts.join("\n"))
}

/// Page and text settings, shared by the HTML page and by printing.
#[derive(Debug, Clone, PartialEq)]
pub struct PrintLayout {
    pub margin: &'static str,
    pub font_family: String,
    pub font_size_pt: Option<Json>,
    pub line_height: f64,
}

/// `compilePrintLayout`.
pub fn print_layout(config: &Config) -> PrintLayout {
    PrintLayout {
        margin: match config.margins.as_str() {
            "narrow" => "0.7in",
            "wide" => "1.3in",
            _ => "1in",
        },
        font_family: format!("'{}', Georgia, serif", config.font_family),
        font_size_pt: config.font_size_pt.clone(),
        line_height: match config.line_spacing.as_str() {
            "single" => 1.4,
            "double" => 2.0,
            _ => 1.6,
        },
    }
}

/// The compiled manuscript as a page of its own (`buildCompiledHtmlPage`); `html` is its body.
pub fn html_page(html: &str, title: &str, config: &Config) -> String {
    let PrintLayout { margin, font_family, font_size_pt, line_height } = print_layout(config);
    let title = escape_html(title);
    let font_size = to_js_string(font_size_pt.as_ref());
    let line_height = js_number(line_height);
    format!(
        "<!DOCTYPE html>
<html lang=\"en\">
<head>
  <meta charset=\"UTF-8\">
  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">
  <title>{title}</title>
  <style>
    @page {{ margin: {margin}; }}
    body {{
      font-family: {font_family};
      font-size: {font_size}pt;
      line-height: {line_height};
      color: #1a1a1a;
      max-width: 65ch;
      margin: 2rem auto;
      padding: 0 1rem;
    }}
    h1 {{ font-size: 2rem; font-weight: 700; margin-top: 2.5rem; }}
    h2 {{ font-size: 1.5rem; font-weight: 600; margin-top: 2rem; }}
    h3 {{ font-size: 1.25rem; font-weight: 600; margin-top: 1.5rem; }}
    blockquote {{ border-left: 3px solid #e5e7eb; padding-left: 1rem; color: #6b7280; font-style: italic; }}
    code {{ background: #f5f5f5; padding: 0.15em 0.35em; border-radius: 4px; font-size: 0.85em; }}
    pre {{ background: #f5f5f5; padding: 1rem; border-radius: 8px; overflow-x: auto; }}
    pre code {{ background: none; padding: 0; }}
    hr {{ border: none; border-top: 1px solid #e5e7eb; margin: 2rem 0; }}
    img {{ max-width: 100%; height: auto; }}
    mark {{ background-color: rgba(255, 213, 79, 0.4); border-radius: 2px; }}
    @media print {{
      body {{ margin: 0 !important; padding: 0 !important; max-width: none !important; }}
    }}
  </style>
</head>
<body>
{html}
</body>
</html>"
    )
}
