//! The lists of `numbering.xml`: `w:num` names an abstract definition and may change some of its levels; an
//! abstract definition may only point to a list style, which names another list.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::names::{attr, branch, child, child_val, is_on, is_word, ns, Ns};
use super::styles::Styles;
use crate::import::numbering::{ListDef, ListLevelDef, MarkerKind, NumberPattern, NumberText, LIST_LEVELS};
use crate::import::package::Element;

/// The characters and pieces of the text of a number: it is repeated in every heading of the list.
const MAX_PATTERN: usize = 64;

struct Abstract {
    def: Rc<ListDef>,
    /// The levels that a paragraph style is bound to.
    bound: HashMap<String, usize>,
}

/// A list that paragraphs can be in.
pub(super) struct Instance {
    /// Which abstract definition it counts with: lists that share one go on from each other.
    pub(super) counter: i32,
    pub(super) def: Rc<ListDef>,
    /// The levels that this list starts again from their own start.
    pub(super) restarts: Vec<usize>,
    shared: Rc<Abstract>,
}

impl Instance {
    /// The level that the paragraph style `name` is bound to.
    pub(super) fn level_of(&self, name: &str) -> Option<usize> {
        self.shared.bound.get(name).copied()
    }
}

#[derive(Default)]
pub(super) struct Numbering<'x> {
    abstracts: HashMap<&'x str, Element<'x>>,
    lists: HashMap<i32, Element<'x>>,
    /// The definition that each abstract identifier leads to, once followed: its number and its element.
    targets: HashMap<&'x str, (i32, Element<'x>)>,
    parsed: HashMap<i32, Rc<Abstract>>,
    instances: HashMap<i32, Option<Rc<Instance>>>,
    count: i32,
}

fn level_index(element: Element) -> Option<usize> {
    attr(element, "ilvl").and_then(|v| v.parse::<usize>().ok()).filter(|&i| i < LIST_LEVELS)
}

/// A number to start from; capped, so that counting from it cannot overflow.
fn parse_start(value: &str) -> Option<u64> {
    value.parse::<i64>().ok().map(|n| n.clamp(0, i64::from(i32::MAX)) as u64)
}

/// The child `local` of a level, which a newer format may hide in an `mc:AlternateContent`.
fn level_child<'x>(level: Element<'x>, local: &str) -> Option<Element<'x>> {
    child(level, local).or_else(|| {
        let alternates = level.elements().filter(|e| e.local() == "AlternateContent" && ns(*e) == Ns::Compat);
        alternates.filter_map(branch).find_map(|b| child(b, local))
    })
}

fn level(element: Element) -> ListLevelDef {
    let value = |local| level_child(element, local).and_then(|e| attr(e, "val"));
    let marker = match value("numFmt").unwrap_or("decimal") {
        "none" => None,
        "bullet" => Some(MarkerKind::Bullet),
        "lowerLetter" => Some(MarkerKind::LowerAlpha),
        "upperLetter" => Some(MarkerKind::UpperAlpha),
        "lowerRoman" => Some(MarkerKind::LowerRoman),
        "upperRoman" => Some(MarkerKind::UpperRoman),
        _ => Some(MarkerKind::Decimal),
    };
    let start = value("start").and_then(parse_start).unwrap_or(1);
    // The text of a bullet is its glyph.
    let text = match marker {
        Some(m) if m.ordered() => value("lvlText").map(pattern).unwrap_or_default(),
        _ => Vec::new(),
    };
    let legal = child(element, "isLgl").is_some_and(is_on);
    ListLevelDef { marker, start, pattern: Rc::new(NumberPattern { text, legal }) }
}

/// `%1.%2)`: `%n` is the number of the level `n`.
fn pattern(value: &str) -> Vec<NumberText> {
    let mut out = Vec::new();
    let mut literal = String::new();
    let mut chars = value.chars().take(MAX_PATTERN).peekable();
    while let Some(c) = chars.next() {
        let level = (c == '%').then(|| chars.peek().and_then(|d| d.to_digit(10))).flatten();
        match level.and_then(|d| u8::try_from(d).ok()?.checked_sub(1)) {
            Some(level) => {
                chars.next();
                if !literal.is_empty() {
                    out.push(NumberText::Literal(std::mem::take(&mut literal)));
                }
                out.push(NumberText::Level(level));
            }
            None => literal.push(c),
        }
    }
    if !literal.is_empty() {
        out.push(NumberText::Literal(literal));
    }
    out
}

impl<'x> Numbering<'x> {
    /// Takes the root element of `numbering.xml`.
    pub(super) fn collect(&mut self, root: Element<'x>) {
        for element in root.elements() {
            if is_word(element, "abstractNum") {
                if let Some(id) = attr(element, "abstractNumId") {
                    self.abstracts.insert(id, element);
                }
            } else if is_word(element, "num") {
                if let Some(id) = attr(element, "numId").and_then(|v| v.parse::<i32>().ok()) {
                    self.lists.insert(id, element);
                }
            }
        }
    }

    /// The list `id`, if the file describes it.
    pub(super) fn instance(&mut self, id: i32, styles: &Styles) -> Option<Rc<Instance>> {
        if let Some(known) = self.instances.get(&id) {
            return known.clone();
        }
        let instance = self.build(id, styles).map(Rc::new);
        self.instances.insert(id, instance.clone());
        instance
    }

    fn build(&mut self, id: i32, styles: &Styles) -> Option<Instance> {
        let num = *self.lists.get(&id)?;
        let (counter, element) = self.target(child_val(num, "abstractNumId")?, styles)?;
        let shared = match self.parsed.get(&counter) {
            Some(known) => Rc::clone(known),
            None => {
                let mut def = ListDef::default();
                let mut bound = HashMap::new();
                for (index, lvl) in element.elements().filter(|e| is_word(*e, "lvl")).filter_map(indexed) {
                    if let Some(slot) = def.levels.get_mut(index) {
                        *slot = level(lvl);
                    }
                    if let Some(style) = child_val(lvl, "pStyle") {
                        bound.insert(style.to_owned(), index);
                    }
                }
                let parsed = Rc::new(Abstract { def: Rc::new(def), bound });
                self.parsed.insert(counter, Rc::clone(&parsed));
                parsed
            }
        };
        let mut def = Rc::clone(&shared.def);
        let mut restarts = Vec::new();
        for over in num.elements().filter(|e| is_word(*e, "lvlOverride")) {
            let Some(index) = level_index(over) else { continue };
            let start = child_val(over, "startOverride").and_then(parse_start);
            let replaced = child(over, "lvl").map(level);
            if start.is_none() && replaced.is_none() {
                continue;
            }
            let Some(slot) = Rc::make_mut(&mut def).levels.get_mut(index) else { continue };
            if let Some(replaced) = replaced {
                *slot = replaced;
            }
            if let Some(start) = start {
                slot.start = start;
                if !restarts.contains(&index) {
                    restarts.push(index);
                }
            }
        }
        Some(Instance { counter, def, restarts, shared })
    }

    /// The abstract definition that `id` stands for, following the list styles that definitions point to. The
    /// chain is followed once, and one that goes in a circle stops where it closes.
    fn target(&mut self, id: &str, styles: &Styles) -> Option<(i32, Element<'x>)> {
        let mut cursor = *self.abstracts.get_key_value(id)?.0;
        let mut chain: Vec<&'x str> = Vec::new();
        let mut seen: HashSet<&'x str> = HashSet::new();
        let found = loop {
            if let Some(known) = self.targets.get(cursor) {
                break *known;
            }
            let element = *self.abstracts.get(cursor)?;
            seen.insert(cursor);
            let link = child_val(element, "numStyleLink")
                .and_then(|style| styles.list_style(style))
                .and_then(|list| self.lists.get(&list))
                .and_then(|&num| child_val(num, "abstractNumId"))
                .and_then(|next| self.abstracts.get_key_value(next));
            chain.push(cursor);
            match link {
                Some((&next, _)) if !seen.contains(next) => cursor = next,
                _ => {
                    self.count = self.count.saturating_add(1);
                    break (self.count, element);
                }
            }
        };
        for name in chain {
            self.targets.insert(name, found);
        }
        Some(found)
    }
}

fn indexed(lvl: Element) -> Option<(usize, Element)> {
    Some((level_index(lvl)?, lvl))
}
