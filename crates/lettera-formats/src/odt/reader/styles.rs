//! The styles of an ODT file, from `styles.xml` and `content.xml`: what each paragraph and text style says
//! once its parents are taken into account, and the levels of the list styles.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use crate::import::flow::{Align, BlockStyle};
use crate::import::inline::Style;
use crate::import::numbering::{ListDef, ListLevelDef, MarkerKind, NumberPattern, NumberText, LIST_LEVELS};
use crate::import::package::Element;

pub(super) const OFFICE: &str = "urn:oasis:names:tc:opendocument:xmlns:office:1.0";
pub(super) const STYLE: &str = "urn:oasis:names:tc:opendocument:xmlns:style:1.0";
pub(super) const TEXT: &str = "urn:oasis:names:tc:opendocument:xmlns:text:1.0";
pub(super) const TABLE: &str = "urn:oasis:names:tc:opendocument:xmlns:table:1.0";
pub(super) const DRAW: &str = "urn:oasis:names:tc:opendocument:xmlns:drawing:1.0";
pub(super) const FO: &str = "urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0";
pub(super) const XLINK: &str = "http://www.w3.org/1999/xlink";
pub(super) const SVG: &str = "urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0";
pub(super) const MANIFEST: &str = "urn:oasis:names:tc:opendocument:xmlns:manifest:1.0";
pub(super) const MATHML: &str = "http://www.w3.org/1998/Math/MathML";
pub(super) const XML: &str = "http://www.w3.org/XML/1998/namespace";

/// What a style says about characters; `None` leaves what is under it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Delta {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    superscript: Option<bool>,
    subscript: Option<bool>,
    highlight: Option<bool>,
    hidden: Option<bool>,
}

impl Delta {
    /// `self` with `over` on top of it.
    pub(super) fn with(self, over: Delta) -> Delta {
        Delta {
            bold: over.bold.or(self.bold),
            italic: over.italic.or(self.italic),
            underline: over.underline.or(self.underline),
            strike: over.strike.or(self.strike),
            superscript: over.superscript.or(self.superscript),
            subscript: over.subscript.or(self.subscript),
            highlight: over.highlight.or(self.highlight),
            hidden: over.hidden.or(self.hidden),
        }
    }

    pub(super) fn style(self) -> Style {
        Style {
            bold: self.bold == Some(true),
            italic: self.italic == Some(true),
            underline: self.underline == Some(true),
            strike: self.strike == Some(true),
            superscript: self.superscript == Some(true),
            subscript: self.subscript == Some(true),
            highlight: self.highlight == Some(true),
        }
    }

    pub(super) fn hidden(self) -> bool {
        self.hidden == Some(true)
    }

    fn of(style: Element) -> Delta {
        let Some(props) = style.find(STYLE, "text-properties") else { return Delta::default() };
        let position = props.attr(STYLE, "text-position").and_then(|p| p.split_whitespace().next()).map(|shift| {
            if shift == "super" {
                1
            } else if shift == "sub" {
                -1
            } else {
                let amount: f64 = shift.trim_end_matches('%').parse().unwrap_or(0.0);
                i32::from(amount > 0.0) - i32::from(amount < 0.0)
            }
        });
        let line = |style: &str, kind: &str| {
            props.attr(STYLE, style).or_else(|| props.attr(STYLE, kind)).map(|v| v != "none")
        };
        Delta {
            bold: props.attr(FO, "font-weight").map(|w| w == "bold" || w.parse::<u32>().is_ok_and(|n| n >= 600)),
            italic: props.attr(FO, "font-style").map(|s| s == "italic" || s == "oblique"),
            underline: line("text-underline-style", "text-underline-type"),
            strike: line("text-line-through-style", "text-line-through-type"),
            superscript: position.map(|p| p > 0),
            subscript: position.map(|p| p < 0),
            highlight: props.attr(FO, "background-color").map(|c| c != "transparent"),
            hidden: match props.attr(TEXT, "display") {
                Some("none") => Some(true),
                Some("condition") => Some(props.attr(TEXT, "is-hidden") == Some("true")),
                Some(_) => Some(false),
                None => None,
            },
        }
    }
}

/// A paragraph or text style, with what it takes from its parents.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Resolved {
    pub(super) text: Delta,
    /// The emphasis of the nearest style that has a name of its own, which a heading does not count as the
    /// author's: an automatic style holds what the author did by hand.
    pub(super) named: Delta,
    align: Option<Option<Align>>,
    /// The level of the heading that the style makes (from 1), 0 for none.
    outline: Option<u8>,
    pub(super) block: Option<BlockStyle>,
}

impl Resolved {
    pub(super) fn align(self) -> Option<Align> {
        self.align.flatten()
    }

    pub(super) fn outline(self) -> Option<u8> {
        self.outline.filter(|&n| n > 0)
    }
}

struct RawStyle<'x> {
    element: Element<'x>,
    automatic: bool,
}

/// The styles of one family.
#[derive(Default)]
struct Family<'x> {
    raw: HashMap<&'x str, RawStyle<'x>>,
    resolved: HashMap<&'x str, Resolved>,
    default: Resolved,
}

/// The name that the user sees: ODF writes a space in a name as `_20_`.
fn display_name(style: Element) -> String {
    match style.attr(STYLE, "display-name") {
        Some(name) => name.to_owned(),
        None => style.attr(STYLE, "name").unwrap_or("").replace("_20_", " "),
    }
}

impl<'x> Family<'x> {
    /// The style `name`, resolved. The chain of parents is followed once for all the styles in it, and a
    /// chain that goes in a circle stops where it closes.
    fn resolve(&mut self, name: &str) -> Resolved {
        let mut chain: Vec<&'x str> = Vec::new();
        let mut seen: HashSet<&'x str> = HashSet::new();
        let mut base = self.default;
        let mut cursor = self.raw.get_key_value(name).map(|(k, _)| *k);
        while let Some(current) = cursor {
            if let Some(known) = self.resolved.get(current) {
                base = *known;
                break;
            }
            if !seen.insert(current) {
                break;
            }
            chain.push(current);
            cursor = self
                .raw
                .get(current)
                .and_then(|raw| raw.element.attr(STYLE, "parent-style-name"))
                .and_then(|parent| self.raw.get_key_value(parent))
                .map(|(k, _)| *k);
        }
        for current in chain.into_iter().rev() {
            let Some(raw) = self.raw.get(current) else { continue };
            base = apply(base, raw);
            self.resolved.insert(current, base);
        }
        base
    }
}

fn apply(base: Resolved, raw: &RawStyle) -> Resolved {
    let element = raw.element;
    let text = base.text.with(Delta::of(element));
    let paragraph = element.find(STYLE, "paragraph-properties");
    let align = paragraph.and_then(|p| p.attr(FO, "text-align")).map(|a| match a {
        "center" => Some(Align::Center),
        "end" | "right" => Some(Align::Right),
        _ => None,
    });
    let mut outline = element.attr(STYLE, "default-outline-level").map(|v| v.parse::<u8>().unwrap_or(0));
    let mut block = base.block;
    if !raw.automatic {
        let name = display_name(element).to_ascii_lowercase();
        if outline.is_none() {
            outline = match name.as_str() {
                "title" => Some(1),
                _ => name.strip_prefix("heading ").and_then(|n| n.parse::<u8>().ok()).filter(|n| (1..=10).contains(n)),
            };
        }
        block = BlockStyle::from_style_name(&name).or(block);
    }
    Resolved {
        text,
        named: if raw.automatic { base.named } else { text },
        align: align.or(base.align),
        outline: outline.or(base.outline),
        block,
    }
}

/// The styles of the file.
#[derive(Default)]
pub(super) struct Styles<'x> {
    paragraph: Family<'x>,
    text: Family<'x>,
    lists: HashMap<&'x str, Rc<ListDef>>,
    /// The numbering of the headings (`text:outline-style`).
    outline: Option<Rc<ListDef>>,
}

impl<'x> Styles<'x> {
    /// Takes the styles under the document element of `styles.xml` or `content.xml`. Call it for
    /// `styles.xml` first.
    pub(super) fn collect(&mut self, document: Element<'x>) {
        for section in document.elements() {
            let automatic = section.is(OFFICE, "automatic-styles");
            if !automatic && !section.is(OFFICE, "styles") {
                continue;
            }
            for style in section.elements() {
                if style.is(STYLE, "default-style") {
                    let Some(family) = self.family(style) else { continue };
                    family.default = apply(Resolved::default(), &RawStyle { element: style, automatic: false });
                } else if style.is(STYLE, "style") {
                    let Some(family) = self.family(style) else { continue };
                    if let Some(name) = style.attr(STYLE, "name") {
                        family.raw.insert(name, RawStyle { element: style, automatic });
                    }
                } else if style.is(TEXT, "list-style") {
                    if let Some(name) = style.attr(STYLE, "name") {
                        self.lists.insert(name, Rc::new(list_def(style)));
                    }
                } else if style.is(TEXT, "outline-style") {
                    self.outline = Some(Rc::new(list_def(style)));
                }
            }
        }
    }

    fn family(&mut self, style: Element) -> Option<&mut Family<'x>> {
        match style.attr(STYLE, "family") {
            Some("paragraph") => Some(&mut self.paragraph),
            Some("text") => Some(&mut self.text),
            _ => None,
        }
    }

    pub(super) fn paragraph(&mut self, name: Option<&str>) -> Resolved {
        match name {
            Some(name) => self.paragraph.resolve(name),
            None => self.paragraph.default,
        }
    }

    /// What a text style adds to the paragraph that it is in (the default of the family is under the
    /// paragraph's own, so it does not count).
    pub(super) fn text(&mut self, name: Option<&str>) -> Delta {
        match name {
            Some(name) if self.text.raw.contains_key(name) => self.text.resolve(name).text,
            _ => Delta::default(),
        }
    }

    pub(super) fn list(&self, name: &str) -> Option<Rc<ListDef>> {
        self.lists.get(name).cloned()
    }

    pub(super) fn outline(&self) -> Option<Rc<ListDef>> {
        self.outline.clone()
    }
}

/// The levels of a `text:list-style` or `text:outline-style`. A level that the style does not describe,
/// or with a number of no format, has no marker.
fn list_def(style: Element) -> ListDef {
    let mut def = ListDef::default();
    for element in style.elements() {
        let Some(level) = element.attr(TEXT, "level").and_then(|v| v.parse::<usize>().ok()) else { continue };
        let Some(index) = level.checked_sub(1).filter(|&i| i < LIST_LEVELS) else { continue };
        let Some(slot) = def.levels.get_mut(index) else { continue };
        if !(element.is(TEXT, "list-level-style-number") || element.is(TEXT, "outline-level-style")) {
            continue;
        }
        let marker = match element.attr(STYLE, "num-format") {
            Some("a") => Some(MarkerKind::LowerAlpha),
            Some("A") => Some(MarkerKind::UpperAlpha),
            Some("i") => Some(MarkerKind::LowerRoman),
            Some("I") => Some(MarkerKind::UpperRoman),
            Some("") | None => None,
            Some(_) => Some(MarkerKind::Decimal),
        };
        *slot = ListLevelDef {
            marker,
            start: element.attr(TEXT, "start-value").and_then(parse_start).unwrap_or(1),
            pattern: Rc::new(pattern(element, index)),
        };
    }
    def
}

/// A number that the file gives to start from; capped, so that counting from it cannot overflow.
pub(super) fn parse_start(value: &str) -> Option<u64> {
    value.parse::<u64>().ok().map(|n| n.min(u64::from(u32::MAX)))
}

/// The text of the number of a level: its prefix, the numbers of the levels that it shows, its suffix.
fn pattern(element: Element, index: usize) -> NumberPattern {
    let mut text = Vec::new();
    // Capped: it is repeated in every heading.
    let literal = |name| {
        let s: String = element.attr(STYLE, name).unwrap_or("").chars().take(64).collect();
        (!s.is_empty()).then_some(NumberText::Literal(s))
    };
    text.extend(literal("num-prefix"));
    let shown = element.attr(TEXT, "display-levels").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1);
    let first = index + 1 - shown.clamp(1, index + 1);
    for level in first..=index {
        if level > first {
            text.push(NumberText::Literal(".".to_owned()));
        }
        text.push(NumberText::Level(u8::try_from(level).unwrap_or(0)));
    }
    text.extend(literal("num-suffix"));
    NumberPattern { text, legal: false }
}
