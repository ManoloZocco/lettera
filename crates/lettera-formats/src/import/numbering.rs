//! List markers and the text of a number (`1.1`, `(a)`), as the list table of the file describes them.

use std::collections::HashMap;
use std::rc::Rc;

/// The kind of marker that a list level uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkerKind {
    Bullet,
    /// `1`, `2`, `3`.
    Decimal,
    /// `a`, `b`, `c`.
    LowerAlpha,
    /// `A`, `B`, `C`.
    UpperAlpha,
    /// `i`, `ii`, `iii`.
    LowerRoman,
    /// `I`, `II`, `III`.
    UpperRoman,
}

impl MarkerKind {
    pub(crate) fn ordered(self) -> bool {
        self != MarkerKind::Bullet
    }

    /// The number `n` (from 1) as the marker writes it, with no punctuation: `3`, `c`, `iv`.
    pub(crate) fn ordinal(self, n: u64) -> String {
        match self {
            MarkerKind::Bullet => "-".to_owned(),
            MarkerKind::Decimal => n.to_string(),
            MarkerKind::LowerAlpha => alpha(n),
            MarkerKind::UpperAlpha => alpha(n).to_ascii_uppercase(),
            MarkerKind::LowerRoman => roman(n),
            MarkerKind::UpperRoman => roman(n).to_ascii_uppercase(),
        }
    }

    /// The number as a marker with its full stop: `3.`, `c.`, `iv.`.
    pub(crate) fn label(self, n: u64) -> String {
        format!("{}.", self.ordinal(n))
    }
}

/// 1 is `a`, 26 is `z`, 27 is `aa`.
fn alpha(mut n: u64) -> String {
    if n == 0 {
        return "0".to_owned();
    }
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'a' + (n % 26) as u8);
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// Roman numerals up to 3999; beyond them the number itself.
fn roman(mut n: u64) -> String {
    if n == 0 || n > 3999 {
        return n.to_string();
    }
    const NUMERALS: [(u64, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut out = String::new();
    for (value, numeral) in NUMERALS {
        while n >= value {
            out.push_str(numeral);
            n -= value;
        }
    }
    out
}

/// A piece of the text of a number: characters, or the number of one level.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NumberText {
    Literal(String),
    /// The current number of a level, counted from 0.
    Level(u8),
}

/// The text of a level's number.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct NumberPattern {
    /// Empty when the file gives none: the marker's own label is then enough.
    pub(crate) text: Vec<NumberText>,
    /// Legal numbering: the levels that are quoted are written in decimal whatever their own kind.
    pub(crate) legal: bool,
}

/// The text of the number, with the current numbers of the levels it quotes. `None` when it is the
/// plain label of the marker (`1.`), which needs no text of its own.
pub(crate) fn composite_label(
    pattern: &NumberPattern,
    own_marker: MarkerKind,
    own_value: u64,
    level_marker: impl Fn(usize) -> MarkerKind,
    level_value: impl Fn(usize) -> u64,
) -> Option<String> {
    if pattern.text.is_empty() {
        return None;
    }
    let mut out = String::new();
    for piece in &pattern.text {
        match piece {
            NumberText::Literal(s) => out.push_str(s),
            NumberText::Level(l) => {
                let l = usize::from(*l);
                let kind = if pattern.legal { MarkerKind::Decimal } else { level_marker(l) };
                out.push_str(&kind.ordinal(level_value(l)));
            }
        }
    }
    if out == own_marker.label(own_value) {
        None
    } else {
        Some(out)
    }
}

/// How many levels a list has.
pub(crate) const LIST_LEVELS: usize = 9;

/// How a list level is numbered.
#[derive(Debug, Clone)]
pub(crate) struct ListLevelDef {
    /// `None` for a level that has no number or bullet.
    pub(crate) marker: Option<MarkerKind>,
    pub(crate) start: u64,
    /// Shared, because a file can define the same list again thousands of times.
    pub(crate) pattern: Rc<NumberPattern>,
}

impl Default for ListLevelDef {
    fn default() -> Self {
        ListLevelDef { marker: Some(MarkerKind::Bullet), start: 1, pattern: Rc::default() }
    }
}

/// The definition of a list.
#[derive(Debug, Clone, Default)]
pub(crate) struct ListDef {
    pub(crate) levels: [ListLevelDef; LIST_LEVELS],
}

/// Which list of the file a paragraph is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum ListSource {
    /// The list that the file gives this number.
    Numbered(i32),
    /// One without a number: they are all the same list.
    Unnumbered,
    /// None: the paragraph has only the label of an item.
    LabelOnly,
    /// The numbering of the headings.
    Outline,
}

/// The numbers of the items, for each list of the file. A level starts again when a shallower one advances.
#[derive(Default)]
pub(crate) struct Counters {
    /// The last number of each level, if the level has begun.
    lists: HashMap<ListSource, [Option<u64>; LIST_LEVELS]>,
}

impl Counters {
    /// The number of the next item at a level (below `LIST_LEVELS`).
    pub(crate) fn next(&mut self, list: ListSource, level: usize, start: u64) -> u64 {
        let last = self.lists.get(&list).and_then(|levels| levels.get(level).copied().flatten());
        let number = last.map_or(start, |n| n.saturating_add(1));
        self.set(list, level, number);
        number
    }

    /// Starts a level and the deeper ones again: the next item takes the start of its level.
    pub(crate) fn restart(&mut self, list: ListSource, level: usize) {
        if let Some(levels) = self.lists.get_mut(&list) {
            levels.iter_mut().skip(level).for_each(|last| *last = None);
        }
    }

    /// Sets the number of the item that the file itself writes.
    pub(crate) fn set(&mut self, list: ListSource, level: usize, number: u64) {
        let levels = self.lists.entry(list).or_default();
        for (i, last) in levels.iter_mut().enumerate().skip(level) {
            *last = (i == level).then_some(number);
        }
    }

    /// The number of the next item, and its text where the file gives one that is not the plain `1.`.
    pub(crate) fn next_labeled(&mut self, list: ListSource, level: usize, def: &ListDef) -> Option<(u64, Option<String>)> {
        let own = def.levels.get(level)?;
        let marker = own.marker?;
        let number = self.next(list, level, own.start);
        let values = self.lists.get(&list)?;
        let label = composite_label(
            &own.pattern,
            marker,
            number,
            |l| def.levels.get(l).and_then(|d| d.marker).unwrap_or(MarkerKind::Decimal),
            |l| values.get(l).copied().flatten().or(def.levels.get(l).map(|d| d.start)).unwrap_or(1),
        );
        Some((number, label))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_count_in_letters_and_in_roman_numerals() {
        assert_eq!(MarkerKind::Decimal.label(7), "7.");
        assert_eq!(MarkerKind::LowerAlpha.ordinal(26), "z");
        assert_eq!(MarkerKind::LowerAlpha.ordinal(27), "aa");
        assert_eq!(MarkerKind::UpperAlpha.ordinal(2), "B");
        assert_eq!(MarkerKind::LowerRoman.ordinal(1994), "mcmxciv");
        assert_eq!(MarkerKind::UpperRoman.ordinal(9), "IX");
        assert_eq!(MarkerKind::LowerRoman.ordinal(4000), "4000");
    }

    #[test]
    fn the_plain_label_needs_no_text() {
        let pattern = NumberPattern {
            text: vec![NumberText::Level(0), NumberText::Literal(".".into())],
            legal: false,
        };
        let label = composite_label(&pattern, MarkerKind::Decimal, 3, |_| MarkerKind::Decimal, |_| 3);
        assert_eq!(label, None);
    }

    #[test]
    fn a_number_that_quotes_its_parents_is_written_out() {
        let pattern = NumberPattern {
            text: vec![
                NumberText::Level(0),
                NumberText::Literal("-".into()),
                NumberText::Level(1),
                NumberText::Literal(")".into()),
            ],
            legal: false,
        };
        let values = [2u64, 5];
        let label = composite_label(
            &pattern,
            MarkerKind::LowerAlpha,
            5,
            |l| if l == 0 { MarkerKind::Decimal } else { MarkerKind::LowerAlpha },
            |l| values.get(l).copied().unwrap_or(1),
        );
        assert_eq!(label.as_deref(), Some("2-e)"));
    }

    #[test]
    fn legal_numbering_writes_the_quoted_levels_in_decimal() {
        let pattern = NumberPattern {
            text: vec![NumberText::Level(0), NumberText::Literal(".".into()), NumberText::Level(1)],
            legal: true,
        };
        let label = composite_label(&pattern, MarkerKind::LowerRoman, 4, |_| MarkerKind::LowerRoman, |l| {
            if l == 0 {
                2
            } else {
                4
            }
        });
        assert_eq!(label.as_deref(), Some("2.4"));
    }
}
