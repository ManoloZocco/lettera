//! Card mode: a deck of cards in a Markdown file, with the look in the frontmatter, `---` between a card and the next,
//! and what only one card has in a comment before its text.

mod layout;
mod paginate;
mod settings;
mod yaml;

use std::fmt;

pub use layout::{fit, rgb, Fit, Zone, Zones, STRIP_FONT, STRIP_GAP, STRIP_HEIGHT, WIDTH};
use lettera_doc::{node_def, Fragment, Node};
use lettera_formats::markdown;
use lettera_model::NodeType;
use serde_json::{Map, Value};
pub use settings::*;
use yaml_rust2::yaml::Hash;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The look of the deck cannot be read: saving it, it would be lost.
    Settings,
    Text(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Settings => f.write_str("the settings of the cards cannot be read"),
            Self::Text(error) => f.write_str(error),
        }
    }
}

impl std::error::Error for Error {}

/// What one card has that the others do not.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Overrides {
    pub title: Option<String>,
    pub align: Option<Align>,
    pub hide_header: bool,
    pub hide_footer: bool,
    pub body_font: Option<String>,
    /// The size of the letters with which the text fits, if it is not that of the deck.
    pub font_size: Option<f64>,
    others: Map<String, Value>,
}

impl Overrides {
    fn read(mut json: Map<String, Value>) -> Self {
        let mut text = |key: &str| json.remove(key).and_then(|value| value.as_str().map(str::to_owned));
        let (title, align, body_font) = (text("title"), text("alignment"), text("bodyFont"));
        let mut is = |key: &str| json.remove(key).is_some_and(|value| value == true);
        let (hide_header, hide_footer) = (is("hideHeader"), is("hideFooter"));
        let font_size = json.remove("fontSize").and_then(|value| value.as_f64()).filter(|size| (1. ..=200.).contains(size));
        Self { title, align: align.and_then(|align| Align::of(&align)), hide_header, hide_footer, body_font, font_size, others: json }
    }

    fn write(&self) -> Option<String> {
        let mut json = self.others.clone();
        let mut put = |key: &str, value: Option<Value>| value.map(|value| json.insert(key.to_owned(), value));
        put("title", self.title.clone().map(Value::from));
        put("alignment", self.align.map(|align| align.name().into()));
        put("hideHeader", self.hide_header.then_some(true.into()));
        put("hideFooter", self.hide_footer.then_some(true.into()));
        put("bodyFont", self.body_font.clone().map(Value::from));
        // Whole numbers are written without a point.
        put("fontSize", self.font_size.map(|size| if size.fract() == 0. { (size as i64).into() } else { size.into() }));
        // The comment must not end in the middle of a text.
        (!json.is_empty()).then(|| Value::Object(json).to_string().replace("-->", "--\\u003e"))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub doc: Node,
    pub own: Overrides,
}

impl Card {
    /// A card with nothing in it.
    pub fn empty() -> Self {
        Self { doc: Self::document(Fragment::empty()), own: Overrides::default() }
    }

    /// The document with some blocks. There is always one, to write in.
    #[allow(clippy::expect_used)]
    fn document(blocks: Fragment) -> Node {
        // Both are in every schema: only a kind that is not of the schema has no definition.
        let def = |kind| node_def(&kind).expect("a kind of the schema");
        let blocks = match blocks.is_empty() {
            true => Fragment::from_nodes(vec![Node::new(def(NodeType::Paragraph), None, Fragment::empty(), Vec::new())]),
            false => blocks,
        };
        Node::new(def(NodeType::Doc), None, blocks, Vec::new())
    }

    pub fn is_empty(&self) -> bool {
        let mut empty = true;
        self.doc.descendants(|node, _| {
            empty &= !node.is_leaf() || node.is_textblock() || node.text().is_some_and(|text| text.trim().is_empty());
            empty
        });
        empty
    }

    /// Its first words, to name it.
    pub fn snippet(&self) -> String {
        let text = self.doc.text_between(0, self.doc.content().size(), " ");
        let words = text.split_whitespace().collect::<Vec<_>>().join(" ");
        match words.char_indices().nth(60) {
            Some((end, _)) => format!("{}…", &words[..end]),
            None => words,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Deck {
    pub settings: Settings,
    /// There is always one.
    pub cards: Vec<Card>,
    /// What the frontmatter has that is not of the cards.
    others: Hash,
}

/// If a file is a deck of cards.
pub fn is_deck(text: &str) -> bool {
    let text = text.replace("\r\n", "\n");
    frontmatter(&text).is_some_and(|(head, _)| {
        head.lines().any(|line| line.split_once(':').is_some_and(|(key, value)| key.trim() == "cardMode" && value.trim() == "true"))
    })
}

/// The frontmatter without its lines, and what is after it.
fn frontmatter(text: &str) -> Option<(&str, &str)> {
    let rest = text.strip_prefix("---\n")?;
    let end = rest.find("\n---\n").or_else(|| rest.ends_with("\n---").then(|| rest.len() - 4))?;
    Some((&rest[..end], rest[end + 4..].strip_prefix('\n').unwrap_or_default()))
}

/// The lines of a text that are only `---`, out of the blocks of code: from where to where each one is.
fn rules(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut found = Vec::new();
    let mut fence: Option<(char, usize)> = None;
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let end = start + line.len();
        let words = line.trim();
        let mark = words.chars().next().filter(|c| matches!(c, '`' | '~'));
        let long = mark.map_or(0, |mark| words.chars().take_while(|&c| c == mark).count());
        match (fence, mark) {
            (Some((open, length)), Some(mark)) if mark == open && long >= length && words.chars().all(|c| c == mark) => fence = None,
            (None, Some(mark)) if long >= 3 && !(mark == '`' && words[long..].contains('`')) => fence = Some((mark, long)),
            (None, None) if line.trim_end_matches('\n') == "---" => found.push(start..end),
            _ => {}
        }
        start = end;
    }
    found
}

fn read_text(text: &str) -> Result<Node, Error> {
    let model = markdown::read(text, None).map_err(|error| Error::Text(error.to_string()))?;
    let doc = Node::from_model(&model).map_err(|error| Error::Text(error.to_string()))?;
    Ok(Card::document(doc.content().clone()))
}

fn write_text(doc: &Node) -> Result<String, Error> {
    markdown::write(&doc.to_model(), None).map_err(|error| Error::Text(error.to_string()))
}

impl Deck {
    pub fn read(text: &str) -> Result<Self, Error> {
        let text = text.replace("\r\n", "\n");
        let (head, body) = frontmatter(&text).unwrap_or(("", &text));
        let yaml = if head.trim().is_empty() { yaml_rust2::Yaml::Null } else { yaml::read(head).ok_or(Error::Settings)? };
        let (settings, others) = Settings::read(&yaml);
        let mut cards = Vec::new();
        let mut start = 0;
        for rule in rules(body) {
            cards.push(Self::read_card(body[start..rule.start].trim())?);
            start = rule.end;
        }
        cards.push(Self::read_card(body[start..].trim())?);
        Ok(Self { settings, cards, others })
    }

    fn read_card(text: &str) -> Result<Card, Error> {
        let own = text.strip_prefix("<!--").and_then(|rest| {
            let (comment, rest) = rest.split_once("-->")?;
            let json = serde_json::from_str(comment.trim().strip_prefix("card:")?).ok()?;
            Some((Overrides::read(json), rest.trim()))
        });
        let (own, text) = own.unwrap_or((Overrides::default(), text));
        Ok(Card { doc: read_text(text)?, own })
    }

    pub fn write(&self) -> Result<String, Error> {
        let mut out = format!("---\n\n{}\n---\n\n", yaml::write(&self.settings.write(&self.others)));
        for (ix, card) in self.cards.iter().enumerate() {
            if ix > 0 {
                out.push_str("\n\n---\n\n");
            }
            if let Some(own) = card.own.write() {
                out.push_str(&format!("<!-- card: {own} -->\n\n"));
            }
            let mut text = write_text(&card.doc)?;
            // A line in a card is not the end of it.
            for rule in rules(&text).into_iter().rev() {
                text.replace_range(rule.start..rule.start + 3, "***");
            }
            out.push_str(&text);
        }
        Ok(out)
    }

    /// A text as cards: a new one at every line across it, and where one is full. `fits` is if a document is in one
    /// card, with the letters of the deck.
    pub fn of(doc: &Node, settings: Settings, mut fits: impl FnMut(&Node) -> bool) -> Self {
        let blocks: Vec<Node> = doc.content().iter().filter(|block| !is_blank(block)).cloned().collect();
        let sections = blocks.split(|block| *block.kind() == NodeType::HorizontalRule);
        let mut cards: Vec<_> = sections.filter(|section| !section.is_empty()).flat_map(|section| paginate::paginate(section, &mut fits)).collect();
        if cards.is_empty() {
            cards.push(Card::empty().doc);
        }
        let cards = cards.into_iter().map(|doc| Card { doc, own: Overrides::default() }).collect();
        Self { settings, cards, others: Hash::new() }
    }

    /// With the rest of the frontmatter that the text had, and its look if it was a deck before. `None` if it cannot be read: it would be lost.
    pub fn with_frontmatter(mut self, head: &str) -> Option<Self> {
        let head = format!("{}\n", head.trim_end());
        let head = frontmatter(&head).map_or("", |(head, _)| head);
        if head.lines().any(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#')) {
            let yaml = yaml::read(head)?;
            yaml.as_hash()?;
            self.others = Settings::read(&yaml).1;
        }
        Some(self)
    }

    /// If they have the same look and the same texts in the same cards. The empty paragraphs do not count, nor
    /// what each card has of its own, as the size of its letters: no document has them.
    pub fn says_the_same(&self, other: &Self) -> bool {
        fn blocks(card: &Card) -> impl Iterator<Item = &Node> {
            card.doc.content().iter().filter(|block| !is_blank(block))
        }
        self.settings == other.settings
            && self.cards.len() == other.cards.len()
            && self.cards.iter().zip(&other.cards).all(|(card, other)| blocks(card).eq(blocks(other)))
    }

    /// The texts of the cards again in as many as they need.
    pub fn repaginate(&mut self, mut fits: impl FnMut(&Node) -> bool) {
        let blocks: Vec<Node> = self.cards.iter().flat_map(|card| card.doc.content().iter()).filter(|block| !is_blank(block)).cloned().collect();
        self.cards = paginate::paginate(&blocks, &mut fits).into_iter().map(|doc| Card { doc, own: Overrides::default() }).collect();
    }

    /// A document with the texts of all the cards, and a line between a card and the next.
    pub fn document(&self) -> Node {
        let mut blocks = Vec::new();
        for (ix, card) in self.cards.iter().enumerate() {
            if ix > 0 {
                blocks.extend(node_def(&NodeType::HorizontalRule).map(|def| Node::new(def, None, Fragment::empty(), Vec::new())));
            }
            blocks.extend(card.doc.content().iter().cloned());
        }
        Card::document(Fragment::from_nodes(blocks))
    }

    /// The frontmatter of that document: what it has that is not of the cards.
    pub fn frontmatter(&self) -> Option<String> {
        (!self.others.is_empty()).then(|| format!("---\n{}---", yaml::write(&yaml_rust2::Yaml::Hash(self.others.clone()))))
    }
}

fn is_blank(block: &Node) -> bool {
    *block.kind() == NodeType::Paragraph && block.content().iter().all(|child| child.text().is_some_and(|text| text.trim().is_empty()))
}
