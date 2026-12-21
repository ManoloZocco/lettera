//! The styles of `styles.xml`: what each paragraph and character style says once the styles that it is based
//! on are taken into account.

use std::collections::{HashMap, HashSet};

use super::names::{attr, child, child_val, is_on, is_word, ns, Ns};
use crate::import::flow::{Align, BlockStyle};
use crate::import::inline::Style;
use crate::import::package::Element;

/// The longest name of a style that a list can be bound to: it is looked up again at every paragraph.
pub(super) const MAX_BOUND_NAME: usize = 256;

/// What `w:rPr` says about characters; `None` leaves what is under it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Delta {
    bold: Option<bool>,
    italic: Option<bool>,
    strike: Option<bool>,
    hidden: Option<bool>,
    underline: Option<bool>,
    /// 1 above the line, -1 below, 0 on it.
    position: Option<i8>,
    highlight: Option<bool>,
    shading: Option<bool>,
}

/// A toggle property between the paragraph style and the character style: what both turn on is off (ECMA-376
/// 17.7.3). One that neither names is that of the document.
fn toggle(paragraph: Option<bool>, character: Option<bool>, default: Option<bool>) -> Option<bool> {
    match (paragraph, character) {
        (Some(true), Some(true)) => Some(false),
        (Some(true), _) | (_, Some(true)) => Some(true),
        _ => character.or(paragraph).or(default),
    }
}

impl Delta {
    /// `self` with `over` on top of it.
    pub(super) fn with(self, over: Delta) -> Delta {
        Delta {
            bold: over.bold.or(self.bold),
            italic: over.italic.or(self.italic),
            strike: over.strike.or(self.strike),
            hidden: over.hidden.or(self.hidden),
            underline: over.underline.or(self.underline),
            position: over.position.or(self.position),
            highlight: over.highlight.or(self.highlight),
            shading: over.shading.or(self.shading),
        }
    }

    /// The formatting of a run of a paragraph: `defaults` under the style of the paragraph and the style
    /// of the characters. What is written on the run itself goes on top of this, with [`Delta::with`].
    pub(super) fn styled(defaults: Delta, paragraph: Delta, character: Delta) -> Delta {
        let mut out = defaults.with(paragraph).with(character);
        out.bold = toggle(paragraph.bold, character.bold, defaults.bold);
        out.italic = toggle(paragraph.italic, character.italic, defaults.italic);
        out.strike = toggle(paragraph.strike, character.strike, defaults.strike);
        out.hidden = toggle(paragraph.hidden, character.hidden, defaults.hidden);
        out
    }

    pub(super) fn style(self) -> Style {
        Style {
            bold: self.bold == Some(true),
            italic: self.italic == Some(true),
            strike: self.strike == Some(true),
            underline: self.underline == Some(true),
            superscript: self.position == Some(1),
            subscript: self.position == Some(-1),
            highlight: self.highlight == Some(true) || self.shading == Some(true),
        }
    }

    pub(super) fn hidden(self) -> bool {
        self.hidden == Some(true)
    }

    /// What a `w:rPr` says, and the character style that it names.
    pub(super) fn of(properties: Element<'_>) -> (Delta, Option<&str>) {
        let mut delta = Delta::default();
        let mut style = None;
        // `w:vertAlign` says more than the raised or lowered text that `w:position` gives.
        let (mut align, mut raised) = (None, None);
        let (mut strike, mut double) = (None, None);
        for element in properties.elements() {
            if ns(element) != Ns::Word {
                continue;
            }
            let value = attr(element, "val");
            match element.local() {
                "rStyle" => style = value,
                "b" => delta.bold = Some(is_on(element)),
                "i" => delta.italic = Some(is_on(element)),
                "strike" => strike = Some(is_on(element)),
                "dstrike" => double = Some(is_on(element)),
                "vanish" => delta.hidden = Some(is_on(element)),
                "u" => delta.underline = Some(value != Some("none")),
                "vertAlign" => {
                    align = Some(match value {
                        Some("superscript") => 1,
                        Some("subscript") => -1,
                        _ => 0,
                    });
                }
                "position" => {
                    // Half-points from the line, or a measure with its unit.
                    let number = value.unwrap_or("").trim_end_matches(|c: char| c.is_ascii_alphabetic());
                    let amount: f64 = number.parse().unwrap_or(0.0);
                    raised = Some(i8::from(amount > 0.0) - i8::from(amount < 0.0));
                }
                "highlight" => delta.highlight = Some(value != Some("none")),
                // A white background is how text copied from the web says that it has none.
                "shd" => {
                    let fill = attr(element, "fill").unwrap_or("auto");
                    delta.shading = Some(!fill.eq_ignore_ascii_case("auto") && !fill.eq_ignore_ascii_case("ffffff"));
                }
                _ => {}
            }
        }
        if strike.is_some() || double.is_some() {
            delta.strike = Some(strike == Some(true) || double == Some(true));
        }
        delta.position = align.or(raised);
        (delta, style)
    }
}

/// The alignment that a `w:pPr` gives, if it gives one.
pub(super) fn alignment(properties: Element) -> Option<Option<Align>> {
    Some(match child_val(properties, "jc")? {
        "center" => Some(Align::Center),
        "right" | "end" => Some(Align::Right),
        _ => None,
    })
}

/// The level of heading that `w:outlineLvl` gives, from 1; 0 for the value that says that there is none.
pub(super) fn outline_level(properties: Element) -> Option<u8> {
    let level: u8 = child_val(properties, "outlineLvl")?.parse().ok()?;
    Some(if level < 9 { level + 1 } else { 0 })
}

/// The list and the level that a `w:numPr` names.
pub(super) fn numbering(properties: Element) -> (Option<i32>, Option<usize>) {
    let Some(numbering) = child(properties, "numPr") else { return (None, None) };
    let list = child_val(numbering, "numId").and_then(|v| v.parse().ok());
    (list, child_val(numbering, "ilvl").and_then(|v| v.parse().ok()))
}

/// A paragraph or character style, with what it takes from the styles under it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Resolved<'x> {
    pub(super) run: Delta,
    align: Option<Option<Align>>,
    outline: Option<u8>,
    pub(super) block: Option<BlockStyle>,
    pub(super) list: Option<i32>,
    pub(super) level: Option<usize>,
    /// The style that names the list, which its levels can be bound to.
    pub(super) list_style: Option<&'x str>,
}

impl Resolved<'_> {
    pub(super) fn align_setting(self) -> Option<Option<Align>> {
        self.align
    }

    /// The level of the heading that the style makes (from 1), 0 for none.
    pub(super) fn outline(self) -> u8 {
        self.outline.unwrap_or(0)
    }
}

/// The styles of one type.
#[derive(Default)]
struct Family<'x> {
    raw: HashMap<&'x str, Element<'x>>,
    resolved: HashMap<&'x str, Resolved<'x>>,
}

impl<'x> Family<'x> {
    /// The style `name`, resolved on `default`. The chain of styles that it is based on is followed once for
    /// all the styles in it, and a chain that goes in a circle stops where it closes.
    fn resolve(&mut self, name: &str, default: Resolved<'x>) -> Option<Resolved<'x>> {
        let mut cursor = *self.raw.get_key_value(name)?.0;
        let mut chain: Vec<&'x str> = Vec::new();
        let mut seen: HashSet<&'x str> = HashSet::new();
        let mut base = default;
        loop {
            if let Some(known) = self.resolved.get(cursor) {
                base = *known;
                break;
            }
            if !seen.insert(cursor) {
                break;
            }
            chain.push(cursor);
            let parent = self.raw.get(cursor).and_then(|&style| child_val(style, "basedOn"));
            match parent.and_then(|parent| self.raw.get_key_value(parent)) {
                Some((&parent, _)) => cursor = parent,
                None => break,
            }
        }
        for name in chain.into_iter().rev() {
            let Some(&style) = self.raw.get(name) else { continue };
            base = apply(base, name, style);
            self.resolved.insert(name, base);
        }
        Some(base)
    }
}

fn apply<'x>(mut base: Resolved<'x>, id: &'x str, style: Element<'x>) -> Resolved<'x> {
    let name = child_val(style, "name").unwrap_or("").trim().to_ascii_lowercase();
    let properties = child(style, "pPr");
    let heading = match name.as_str() {
        "title" => Some(1),
        _ => name.strip_prefix("heading ").and_then(|n| n.trim().parse::<u8>().ok()).filter(|n| (1..=9).contains(n)),
    };
    base.outline = heading.or_else(|| properties.and_then(outline_level)).or(base.outline);
    base.block = BlockStyle::from_style_name(&name).or(base.block);
    if let Some(run) = child(style, "rPr") {
        base.run = base.run.with(Delta::of(run).0);
    }
    if let Some(properties) = properties {
        base.align = alignment(properties).or(base.align);
        let (list, level) = numbering(properties);
        if list.is_some() {
            base.list = list;
            base.list_style = (id.len() <= MAX_BOUND_NAME).then_some(id);
        }
        base.level = level.or(base.level);
    }
    base
}

/// The styles of the file.
#[derive(Default)]
pub(super) struct Styles<'x> {
    paragraph: Family<'x>,
    character: Family<'x>,
    /// The `w:numPr` of the list styles, which a list definition can point to.
    lists: HashMap<&'x str, i32>,
    /// What `w:docDefaults` says about characters.
    pub(super) defaults: Delta,
    /// What a paragraph has under its style: the alignment of `w:docDefaults`.
    base: Resolved<'x>,
    /// The style of a paragraph that names none, resolved.
    unnamed: Resolved<'x>,
    /// The name of that style, if it is one that lists can be bound to.
    pub(super) unnamed_id: Option<&'x str>,
}

impl<'x> Styles<'x> {
    /// Takes the styles of the root element of `styles.xml`.
    pub(super) fn collect(&mut self, root: Element<'x>) {
        let mut unnamed = None;
        for element in root.elements() {
            if is_word(element, "docDefaults") {
                self.doc_defaults(element);
                continue;
            }
            if !is_word(element, "style") {
                continue;
            }
            let Some(id) = attr(element, "styleId") else { continue };
            match attr(element, "type").unwrap_or("paragraph") {
                "paragraph" => {
                    self.paragraph.raw.insert(id, element);
                    if attr(element, "default").is_some_and(|v| !matches!(v, "0" | "false" | "off")) {
                        unnamed = Some(id);
                    }
                }
                "character" => {
                    self.character.raw.insert(id, element);
                }
                "numbering" => {
                    if let Some(list) = child(element, "pPr").and_then(|p| numbering(p).0) {
                        self.lists.insert(id, list);
                    }
                }
                _ => {}
            }
        }
        self.unnamed = unnamed.and_then(|id| self.paragraph.resolve(id, self.base)).unwrap_or(self.base);
        self.unnamed_id = unnamed.filter(|id| id.len() <= MAX_BOUND_NAME);
    }

    fn doc_defaults(&mut self, element: Element<'x>) {
        let run = child(element, "rPrDefault").and_then(|d| child(d, "rPr"));
        if let Some(run) = run {
            self.defaults = Delta::of(run).0;
        }
        let paragraph = child(element, "pPrDefault").and_then(|d| child(d, "pPr"));
        if let Some(paragraph) = paragraph {
            self.base.align = alignment(paragraph);
        }
    }

    pub(super) fn paragraph(&mut self, name: Option<&str>) -> Resolved<'x> {
        match name {
            Some(name) => self.paragraph.resolve(name, self.base).unwrap_or(self.base),
            None => self.unnamed,
        }
    }

    /// What a character style says.
    pub(super) fn character(&mut self, name: Option<&str>) -> Delta {
        let style = name.and_then(|name| self.character.resolve(name, Resolved::default()));
        style.map_or_else(Delta::default, |s| s.run)
    }

    /// The list that a list style names.
    pub(super) fn list_style(&self, name: &str) -> Option<i32> {
        self.lists.get(name).copied()
    }
}
