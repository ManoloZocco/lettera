//! The documents of Lettera as PDF pages, laid out by Typst.
//!
//! The document becomes a source for Typst ([`source`]), with one of the looks in `src/looks`. No
//! I/O: who calls gives the fonts and the pictures.

mod cards;
mod diagram;
mod drawing;
mod math;
mod source;
mod world;

use std::collections::{HashMap, HashSet};

pub use cards::{Background, Card, CardLook, Mark, Strip, lay_out_cards};
pub use drawing::{Drawer, Drawing};

use lettera_model::{Node, NodeType};
use typst::diag::SourceDiagnostic;
use typst_layout::PagedDocument;

/// How the pages look.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Look {
    /// Like a book: justified, with an indent at the start of the paragraphs.
    #[default]
    Classic,
    /// Like a report: without serifs, with a space between the paragraphs.
    Modern,
}

/// Where the numbers of the pages are, at the bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageNumbers {
    /// In the middle.
    Center,
    /// On the right.
    Right,
}

/// The settings of the pages.
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The look.
    pub look: Look,
    /// The title in the properties of the file.
    pub title: String,
    /// The language, as `it` or `en`: it decides where the words are divided.
    pub language: String,
    /// The size of the text, in points.
    pub size: f64,
    /// The height of the lines, in sizes of the text.
    pub line_height: f64,
    /// The margins, in points.
    pub margin: f64,
    /// How wide and high the pages are, in points.
    pub paper: (f64, f64),
    /// The numbers at the bottom of the pages.
    pub page_numbers: Option<PageNumbers>,
    /// The font of the text, if it is not that of the look. Its files are among the resources.
    pub font: Option<String>,
    /// What takes the place of the variables.
    pub variables: HashMap<String, String>,
}

/// The paper of most of the world, in points.
pub const A4: (f64, f64) = (595.276, 841.89);

impl Default for Options {
    fn default() -> Self {
        Options {
            look: Look::Classic,
            title: String::new(),
            language: "it".into(),
            size: 12.,
            line_height: 1.5,
            margin: 72.,
            paper: A4,
            page_numbers: Some(PageNumbers::Center),
            font: None,
            variables: HashMap::new(),
        }
    }
}

/// What the pages need, besides the document.
#[derive(Debug, Clone, Default)]
pub struct Resources {
    /// The files of the fonts. The looks want Literata, Inter and JetBrains Mono.
    pub fonts: Vec<Vec<u8>>,
    /// The files of the pictures, by their `src`. Without its file, a picture leaves its caption.
    pub pictures: HashMap<String, Vec<u8>>,
}

/// Why there are no pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error(pub String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Typst could not lay out the document: {}", self.0)
    }
}

impl std::error::Error for Error {}

impl Error {
    fn new(all: impl IntoIterator<Item = SourceDiagnostic>) -> Self {
        let all: Vec<_> = all.into_iter().map(|d| d.message.to_string()).collect();
        Error(all.join("; "))
    }
}

/// The pages of a document.
pub struct Pages(PagedDocument);

/// How a page looks, with four bytes for each pixel: red, green, blue, and how opaque it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// In pixels.
    pub width: u32,
    /// In pixels.
    pub height: u32,
    /// The rows from the top.
    pub pixels: Vec<u8>,
}

impl Pages {
    /// How many they are.
    pub fn count(&self) -> usize {
        self.0.pages().len()
    }

    /// The PDF file.
    pub fn to_pdf(&self) -> Result<Vec<u8>, Error> {
        let file = typst_pdf::pdf(&self.0, &typst_pdf::PdfOptions::default()).map_err(Error::new);
        typst::comemo::evict(0);
        file
    }

    /// A page as a picture, `width` pixels wide. `None` if it is not there.
    pub fn picture(&self, page: usize, width: u32) -> Option<Picture> {
        let page = self.0.pages().get(page)?;
        let scale = f64::from(width) / page.frame.width().to_pt();
        // More than what a screen has would only take the memory.
        let options = typst_render::RenderOptions {
            pixel_per_pt: scale.clamp(0.01, 12.).into(),
            ..Default::default()
        };
        let picture = typst_render::render(page, &options);
        Some(Picture {
            width: picture.width(),
            height: picture.height(),
            pixels: picture.take_demultiplied(),
        })
    }
}

/// The PDF file of a document, as [`lay_out`] makes its pages.
pub fn write(doc: &Node, options: &Options, resources: &Resources) -> Result<Vec<u8>, Error> {
    lay_out(doc, options, resources)?.to_pdf()
}

/// Makes the pages of a document. A formula or a diagram that is wrong leaves its source, and a
/// picture that it cannot read leaves its caption.
pub fn lay_out(doc: &Node, options: &Options, resources: &Resources) -> Result<Pages, Error> {
    // Paper is light.
    compile(
        &[doc],
        false,
        resources,
        &|has_picture, diagrams, refused| {
            source::source(doc, options, has_picture, diagrams, refused)
        },
    )
}

/// Makes a source: it is told which pictures there are, the files of the diagrams, and what Typst refused.
type Write<'a> =
    dyn Fn(&dyn Fn(&str) -> bool, &HashMap<String, String>, &HashSet<String>) -> String + 'a;

/// Lays out what `write` makes of some documents, without what Typst refuses of them.
fn compile(
    docs: &[&Node],
    is_dark: bool,
    resources: &Resources,
    write: &Write,
) -> Result<Pages, Error> {
    let mut world = world::Pages::new(resources)?;
    let mut doubtful = HashMap::new();
    docs.iter()
        .for_each(|doc| source::find_doubtful(doc, &mut doubtful));
    let mut diagrams = HashMap::new();
    let sources = doubtful
        .iter()
        .filter(|(_, node)| node.kind == NodeType::MermaidDiagram);
    for (ix, (source, _)) in sources.enumerate() {
        if let Ok(svg) = diagram::svg(source, is_dark, &world) {
            let name = format!("/diagram-{ix}.svg");
            world.set_picture(&name, svg)?;
            diagrams.insert(source.clone(), name);
        }
    }
    let has_picture = |src: &str| resources.pictures.contains_key(src);
    let mut lay_out = |write: &Write, refused: &HashSet<String>| {
        world.set_source(write(&has_picture, &diagrams, refused));
        typst::compile::<PagedDocument>(&world)
            .output
            .map_err(Error::new)
    };
    let pages = lay_out(write, &HashSet::new()).or_else(|error| {
        // Which ones, each in a document of its own.
        let mut refused = HashSet::new();
        let options = Options::default();
        for (name, node) in doubtful {
            let mut alone = Node::new(NodeType::Doc);
            let mut node = node.clone();
            if node.kind == NodeType::MathInline {
                node.kind = NodeType::MathBlock;
            }
            alone.content.push(node);
            let alone = |has_picture: &dyn Fn(&str) -> bool,
                         diagrams: &HashMap<String, String>,
                         refused: &HashSet<String>| {
                source::source(&alone, &options, has_picture, diagrams, refused)
            };
            if lay_out(&alone, &HashSet::new()).is_err() {
                refused.insert(name);
            }
        }
        if refused.is_empty() {
            return Err(error);
        }
        lay_out(write, &refused)
    });
    // What Typst remembers for the next time would stay in memory.
    typst::comemo::evict(0);
    pages.map(Pages)
}
