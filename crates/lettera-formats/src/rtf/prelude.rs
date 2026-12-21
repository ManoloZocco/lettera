//! The tables at the start of the file, read into definitions before the body: the font table (for the
//! character set of each font), the style sheet (outline levels and block styles) and the list
//! tables. Numbering comes from the list tables, never from guessing what the text looks like.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use encoding_rs::Encoding;

use super::lexer::{destination_groups, Lexer, Token};
use super::text::charset_encoding;
use crate::import::flow::BlockStyle;
use crate::import::numbering::{ListDef, ListLevelDef, MarkerKind, NumberPattern, NumberText};

/// What a paragraph style says that matters here.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct StyleDef {
    /// The outline level, from 1: what makes a paragraph a heading.
    pub(super) outline: Option<u8>,
    pub(super) bold: Option<bool>,
    pub(super) italic: Option<bool>,
    /// The block that the name of the style stands for (quotation, code).
    pub(super) block: Option<BlockStyle>,
}

impl StyleDef {
    /// The style with the settings of `self` over those it is based on.
    fn over(self, base: StyleDef) -> StyleDef {
        StyleDef {
            outline: self.outline.or(base.outline),
            bold: self.bold.or(base.bold),
            italic: self.italic.or(base.italic),
            block: self.block.or(base.block),
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Prelude {
    /// Font number to encoding, from `\fcharsetN`.
    pub(super) fonts: HashMap<i32, &'static Encoding>,
    /// Paragraph style number (`\sN`) to its definition, with what it is based on resolved.
    pub(super) styles: HashMap<i32, StyleDef>,
    /// `\lsN` to the list it stands for, with the overrides applied.
    pub(super) lists: HashMap<i32, ListDef>,
}

pub(super) fn parse_prelude(bytes: &[u8], default_encoding: &'static Encoding) -> Prelude {
    let mut prelude = Prelude::default();
    for group in destination_groups(bytes, "fonttbl") {
        parse_fonttbl(group, &mut prelude.fonts, default_encoding);
    }
    let mut raw_styles = HashMap::new();
    for group in destination_groups(bytes, "stylesheet") {
        parse_stylesheet(group, &mut raw_styles, default_encoding);
    }
    prelude.styles = resolve_styles(raw_styles);
    let mut by_list_id: HashMap<i32, ListDef> = HashMap::new();
    for group in destination_groups(bytes, "listtable") {
        parse_listtable(group, &mut by_list_id, default_encoding);
    }
    for group in destination_groups(bytes, "listoverridetable") {
        parse_overrides(group, &by_list_id, &mut prelude.lists, default_encoding);
    }
    prelude
}

/// What a level of a list says, in the list table or in an override: what it does not say is `None`.
#[derive(Default)]
struct RawLevel {
    marker: Option<Option<MarkerKind>>,
    start: Option<u64>,
    /// The bytes of `\leveltext` and of `\levelnumbers`.
    text: Vec<u8>,
    numbers: Vec<u8>,
    legal: bool,
    /// The destination that is receiving bytes: true is `\leveltext`, false `\levelnumbers`.
    active: Option<bool>,
}

impl RawLevel {
    fn word(&mut self, name: &str, param: Option<i32>) {
        match name {
            "levelnfc" | "levelnfcn" => self.marker = Some(marker_for_nfc(param.unwrap_or(0))),
            "levelstartat" => self.start = param.map(|n| n.max(0) as u64),
            "leveltext" => self.active = Some(true),
            "levelnumbers" => self.active = Some(false),
            "levellegal" => self.legal = param != Some(0),
            _ => {}
        }
    }

    fn byte(&mut self, b: u8) {
        let bytes = match self.active {
            Some(true) => &mut self.text,
            Some(false) => &mut self.numbers,
            None => return,
        };
        // The text says its length in one byte, so there is nothing to read past this.
        if bytes.len() <= usize::from(u8::MAX) {
            bytes.push(b);
        }
    }

    /// Writes what the level says over a definition. A bullet has its glyph as text, not a pattern.
    fn apply(&self, level: &mut ListLevelDef, encoding: &'static Encoding) {
        level.marker = self.marker.unwrap_or(level.marker);
        level.start = self.start.unwrap_or(level.start);
        if !self.text.is_empty() && level.marker.is_some_and(MarkerKind::ordered) {
            let text = build_pattern(&self.text, &self.numbers, encoding);
            level.pattern = Rc::new(NumberPattern { text, legal: self.legal });
        }
    }
}

/// The pattern from the `\leveltext` bytes (a length, then the characters) and the places of the
/// numbers in it, from `\levelnumbers` (1-based). Each character of `\leveltext` that sits at one of
/// those places is the zero-based number of a level.
fn build_pattern(text: &[u8], positions: &[u8], encoding: &'static Encoding) -> Vec<NumberText> {
    let Some((&count, rest)) = text.split_first() else {
        return Vec::new();
    };
    let chars = rest.get(..rest.len().min(usize::from(count))).unwrap_or(&[]);
    let mut out: Vec<NumberText> = Vec::new();
    let mut literal: Vec<u8> = Vec::new();
    let flush = |literal: &mut Vec<u8>, out: &mut Vec<NumberText>| {
        if !literal.is_empty() {
            let (s, _, _) = encoding.decode(literal);
            out.push(NumberText::Literal(s.into_owned()));
            literal.clear();
        }
    };
    for (i, &b) in chars.iter().enumerate() {
        if b <= 8 && u8::try_from(i + 1).is_ok_and(|place| positions.contains(&place)) {
            flush(&mut literal, &mut out);
            out.push(NumberText::Level(b));
        } else {
            literal.push(b);
        }
    }
    flush(&mut literal, &mut out);
    out
}

fn parse_fonttbl(group: &[u8], fonts: &mut HashMap<i32, &'static Encoding>, default_encoding: &'static Encoding) {
    let mut lexer = Lexer::new(group);
    let mut current: Option<i32> = None;
    while let Some(token) = lexer.next_token() {
        if let Token::Word { name, param } = token {
            match name {
                "f" => current = param,
                "fcharset" => {
                    if let (Some(f), Some(charset)) = (current, param) {
                        fonts.insert(f, charset_encoding(charset, default_encoding));
                    }
                }
                _ => {}
            }
        }
    }
}

/// `\sbasedon222` means based on nothing.
const NULL_STYLE: i32 = 222;

/// The styles as they are written, each with the number of the style it is based on.
type RawStyles = HashMap<i32, (StyleDef, Option<i32>)>;

fn parse_stylesheet(group: &[u8], raw: &mut RawStyles, encoding: &'static Encoding) {
    let mut lexer = Lexer::new(group);
    let mut depth = 0usize;
    let mut current: Option<(i32, StyleDef, Option<i32>)> = None;
    // The name of a style is the text at the end of its group, before the `;`.
    let mut name: Vec<u8> = Vec::new();
    while let Some(token) = lexer.next_token() {
        match token {
            Token::Open => depth += 1,
            Token::Close => {
                if depth == 1 {
                    if let Some((id, mut def, base)) = current.take() {
                        let (text, _, _) = encoding.decode(&name);
                        // Word adds the other names of the style after a comma.
                        let name = text.trim_end_matches(';').split(',').next().unwrap_or_default().trim();
                        def.block = BlockStyle::from_style_name(name);
                        def.outline = def.outline.or_else(|| heading_level(name));
                        raw.insert(id, (def, base));
                    }
                }
                name.clear();
                depth = depth.saturating_sub(1);
            }
            Token::Hex(b) | Token::Byte(b) if depth == 1 && current.is_some() => name.push(b),
            Token::Word { name: word, param } => match word {
                "s" => {
                    current = Some((param.unwrap_or(0), StyleDef::default(), None));
                    name.clear();
                }
                "sbasedon" => {
                    if let Some((_, _, base)) = current.as_mut() {
                        *base = param.filter(|&b| b != NULL_STYLE);
                    }
                }
                "outlinelevel" => {
                    if let (Some((_, def, _)), Some(n)) = (current.as_mut(), param) {
                        if (0..9).contains(&n) {
                            def.outline = Some((n + 1) as u8);
                        }
                    }
                }
                "b" => {
                    if let Some((_, def, _)) = current.as_mut() {
                        def.bold = Some(param != Some(0));
                    }
                }
                "i" => {
                    if let Some((_, def, _)) = current.as_mut() {
                        def.italic = Some(param != Some(0));
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

/// The level of the heading styles, by the name that they have in every language (`heading 1`): some
/// producers do not write their `\outlinelevel`.
fn heading_level(name: &str) -> Option<u8> {
    let name = name.to_ascii_lowercase();
    name.strip_prefix("heading ")?.parse().ok().filter(|n| (1..=9).contains(n))
}

/// Follows every `\sbasedon` chain from the root to the style: what the style itself says wins over
/// what it inherits. Each style is resolved once, so a long chain costs no more than the number of
/// styles; a cycle is cut where it closes.
fn resolve_styles(raw: RawStyles) -> HashMap<i32, StyleDef> {
    let mut resolved: HashMap<i32, StyleDef> = HashMap::with_capacity(raw.len());
    let mut ids: Vec<i32> = raw.keys().copied().collect();
    ids.sort_unstable();
    for id in ids {
        // The styles from this one up to the first that is known, or to the end of the chain.
        let mut chain: Vec<i32> = Vec::new();
        let mut seen: HashSet<i32> = HashSet::new();
        let mut base = StyleDef::default();
        let mut cursor = Some(id);
        while let Some(cur) = cursor {
            if let Some(known) = resolved.get(&cur) {
                base = *known;
                break;
            }
            if !seen.insert(cur) {
                break;
            }
            let Some((_, parent)) = raw.get(&cur) else { break };
            chain.push(cur);
            cursor = *parent;
        }
        for &cur in chain.iter().rev() {
            if let Some((def, _)) = raw.get(&cur) {
                base = def.over(base);
                resolved.insert(cur, base);
            }
        }
    }
    resolved
}

fn parse_listtable(group: &[u8], by_list_id: &mut HashMap<i32, ListDef>, encoding: &'static Encoding) {
    let mut lexer = Lexer::new(group);
    let mut depth = 0usize;
    // The depth of the `\list` and of the `\listlevel` that are open.
    let mut list_depth: Option<usize> = None;
    let mut level_depth: Option<usize> = None;
    let mut list = ListDef::default();
    let mut list_id: Option<i32> = None;
    let mut level_index = 0usize;
    let mut raw = RawLevel::default();
    while let Some(token) = lexer.next_token() {
        match token {
            Token::Open => depth += 1,
            Token::Close => {
                // A `\leveltext` or `\levelnumbers` ends with its group.
                raw.active = None;
                if level_depth == Some(depth) {
                    level_depth = None;
                    if let Some(level) = list.levels.get_mut(level_index) {
                        raw.apply(level, encoding);
                    }
                    level_index += 1;
                }
                if list_depth == Some(depth) {
                    list_depth = None;
                    if let Some(id) = list_id.take() {
                        by_list_id.insert(id, std::mem::take(&mut list));
                    }
                }
                depth = depth.saturating_sub(1);
            }
            Token::Word { name, param } => match name {
                "list" => {
                    list_depth = Some(depth);
                    list_id = None;
                    list = ListDef::default();
                    level_index = 0;
                }
                "listid" if list_depth.is_some() => list_id = param,
                "listlevel" => {
                    level_depth = Some(depth);
                    raw = RawLevel::default();
                }
                _ if level_depth.is_some() => raw.word(name, param),
                _ => {}
            },
            Token::Hex(b) | Token::Byte(b) => raw.byte(b),
            _ => {}
        }
    }
}

/// What one `\listoverride` changes in the list that it points to.
#[derive(Default)]
struct Override {
    ls: Option<i32>,
    list_id: Option<i32>,
    levels: Vec<RawLevel>,
}

impl Override {
    /// Applies the override to a copy of its list and registers it as `\lsN`.
    fn finish(&mut self, by_list_id: &HashMap<i32, ListDef>, lists: &mut HashMap<i32, ListDef>, encoding: &'static Encoding) {
        let this = std::mem::take(self);
        let (Some(ls), Some(id)) = (this.ls, this.list_id) else { return };
        let mut def = by_list_id.get(&id).cloned().unwrap_or_default();
        for (level, raw) in def.levels.iter_mut().zip(&this.levels) {
            raw.apply(level, encoding);
        }
        lists.insert(ls, def);
    }
}

fn parse_overrides(
    group: &[u8],
    by_list_id: &HashMap<i32, ListDef>,
    lists: &mut HashMap<i32, ListDef>,
    encoding: &'static Encoding,
) {
    let mut lexer = Lexer::new(group);
    let mut depth = 0usize;
    let mut over_depth: Option<usize> = None;
    let mut level_depth: Option<usize> = None;
    let mut over = Override::default();
    let mut raw = RawLevel::default();
    while let Some(token) = lexer.next_token() {
        match token {
            Token::Open => depth += 1,
            Token::Close => {
                raw.active = None;
                if level_depth == Some(depth) {
                    level_depth = None;
                    over.levels.push(std::mem::take(&mut raw));
                }
                if over_depth == Some(depth) {
                    over.finish(by_list_id, lists, encoding);
                    over_depth = None;
                }
                depth = depth.saturating_sub(1);
            }
            Token::Word { name, param } => match name {
                "listoverride" => {
                    // An override that was not closed still counts.
                    over.finish(by_list_id, lists, encoding);
                    over_depth = Some(depth);
                }
                "listid" if over_depth.is_some() => over.list_id = param,
                "ls" if over_depth.is_some() => over.ls = param,
                "lfolevel" => {
                    level_depth = Some(depth);
                    raw = RawLevel::default();
                }
                _ if level_depth.is_some() => raw.word(name, param),
                _ => {}
            },
            Token::Hex(b) | Token::Byte(b) => raw.byte(b),
            _ => {}
        }
    }
    over.finish(by_list_id, lists, encoding);
}

/// The number formats of `\levelnfc` to markers; `None` is a level with no number.
fn marker_for_nfc(nfc: i32) -> Option<MarkerKind> {
    match nfc {
        1 => Some(MarkerKind::UpperRoman),
        2 => Some(MarkerKind::LowerRoman),
        3 => Some(MarkerKind::UpperAlpha),
        4 => Some(MarkerKind::LowerAlpha),
        23 => Some(MarkerKind::Bullet),
        255 => None,
        _ => Some(MarkerKind::Decimal),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn prelude(src: &str) -> Prelude {
        parse_prelude(src.as_bytes(), encoding_rs::WINDOWS_1252)
    }

    #[test]
    fn a_font_has_the_encoding_of_its_character_set() {
        let p = prelude(r"{\rtf1{\fonttbl{\f0\fcharset0 A;}{\f1\fcharset204 B;}{\f2\fcharset128 C;}}}");
        assert_eq!(p.fonts.get(&0), Some(&encoding_rs::WINDOWS_1252));
        assert_eq!(p.fonts.get(&1), Some(&encoding_rs::WINDOWS_1251));
        assert_eq!(p.fonts.get(&2), Some(&encoding_rs::SHIFT_JIS));
    }

    #[test]
    fn styles_inherit_and_the_child_wins() {
        let p = prelude(
            r"{\rtf1{\stylesheet{\s0 Normal;}{\s1\outlinelevel1\b Title;}{\s2\sbasedon1\b0 Sub;}{\s3\sbasedon222 Free;}}}",
        );
        let s1 = p.styles[&1];
        assert_eq!((s1.outline, s1.bold), (Some(2), Some(true)));
        let s2 = p.styles[&2];
        assert_eq!((s2.outline, s2.bold), (Some(2), Some(false)));
        assert_eq!(p.styles[&3].outline, None);
    }

    #[test]
    fn a_style_name_can_stand_for_a_block() {
        let p = prelude(r"{\rtf1{\stylesheet{\s1 Quote;}{\s2 Source Code;}{\s3 Body Text;}}}");
        assert_eq!(p.styles[&1].block, Some(BlockStyle::Quote));
        assert_eq!(p.styles[&2].block, Some(BlockStyle::Code));
        assert_eq!(p.styles[&3].block, None);
    }

    #[test]
    fn a_cycle_of_styles_ends() {
        let p = prelude(r"{\rtf1{\stylesheet{\s1\sbasedon2\b A;}{\s2\sbasedon1\i B;}}}");
        assert!(p.styles.contains_key(&1) && p.styles.contains_key(&2));
    }

    #[test]
    fn a_long_chain_of_styles_is_resolved() {
        // Style numbers from 1000: `\sbasedon222` means based on nothing.
        let mut src = String::from(r"{\rtf1{\stylesheet{\s1000\outlinelevel2 Root;}");
        for i in 1001..21_000 {
            src.push_str(&format!(r"{{\s{i}\sbasedon{} S;}}", i - 1));
        }
        src.push_str("}}");
        let p = prelude(&src);
        assert_eq!(p.styles[&20_999].outline, Some(3));
    }

    #[test]
    fn a_list_table_and_its_override_give_the_markers() {
        let p = prelude(
            r"{\rtf1{\*\listtable{\list\listtemplateid1{\listlevel\levelnfc0\levelstartat1{\leveltext\'02\'00.;}{\levelnumbers\'01;}}{\listlevel\levelnfc23{\leveltext\'01\u8226 ;}{\levelnumbers;}}\listid7}}
{\*\listoverridetable{\listoverride\listid7\listoverridecount0\ls3}{\listoverride\listid7\listoverridecount1{\lfolevel\listoverridestartat\levelstartat5}\ls4}}}",
        );
        let three = &p.lists[&3];
        assert_eq!(three.levels[0].marker, Some(MarkerKind::Decimal));
        assert_eq!(three.levels[0].start, 1);
        assert_eq!(three.levels[1].marker, Some(MarkerKind::Bullet));
        assert_eq!(p.lists[&4].levels[0].start, 5);
    }

    #[test]
    fn a_level_with_no_number_has_no_marker() {
        let p = prelude(
            r"{\rtf1{\*\listtable{\list{\listlevel\levelnfc255{\leveltext\'00;}{\levelnumbers;}}\listid1}}{\*\listoverridetable{\listoverride\listid1\ls1}}}",
        );
        assert_eq!(p.lists[&1].levels[0].marker, None);
    }

    #[test]
    fn a_pattern_reads_the_places_of_the_numbers() {
        // `\leveltext \'05\'00.\'01)`: level 0, a dot, level 1, a parenthesis; the numbers are at
        // places 1 and 3 (1-based).
        let text = [5, 0, b'.', 1, b')'];
        let pattern = build_pattern(&text, &[1, 3], encoding_rs::WINDOWS_1252);
        assert_eq!(
            pattern,
            [
                NumberText::Level(0),
                NumberText::Literal(".".into()),
                NumberText::Level(1),
                NumberText::Literal(")".into())
            ]
        );
    }

    #[test]
    fn a_byte_that_is_not_at_a_marked_place_is_text() {
        // The byte 1 at place 2 is a character, not the number of a level, because `\levelnumbers`
        // lists only place 1.
        let text = [2, 0, 1];
        let pattern = build_pattern(&text, &[1], encoding_rs::WINDOWS_1252);
        assert_eq!(pattern, [NumberText::Level(0), NumberText::Literal("\u{1}".into())]);
    }

    #[test]
    fn a_text_longer_than_its_length_byte_is_cut() {
        let pattern = build_pattern(&[1, b'a', b'b'], &[], encoding_rs::WINDOWS_1252);
        assert_eq!(pattern, [NumberText::Literal("a".into())]);
    }
}
