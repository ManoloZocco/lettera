//! The spelling of a text: which words are wrong, and what they could be.
//!
//! The dictionaries are those of Hunspell, given by who calls: here nothing is read from the disk.

use std::collections::BTreeSet;
use std::fmt;
use std::ops::Range;

use lettera_lang::language::Language;
use spellbook::Dictionary;

/// How many suggestions are worth a look.
const SUGGESTIONS: usize = 6;

/// The dictionaries that make a language, by the name of their files: a word is right if one has it, so
/// that who writes "colour" and who writes "color" are both right.
pub fn dictionaries(language: Language) -> &'static [&'static str] {
    match language {
        Language::Italian => &["it_IT"],
        Language::English => &["en_US", "en_GB"],
        Language::French => &["fr_FR"],
        Language::Spanish => &["es_ES"],
        Language::German => &["de_DE"],
        Language::Portuguese => &["pt_PT", "pt_BR"],
    }
}

/// What comes before an apostrophe and is part of the word that follows only in writing.
fn elisions(language: Language) -> &'static [&'static str] {
    match language {
        Language::Italian => &[
            "l", "un", "d", "c", "s", "m", "t", "v", "n", "gl", "dell", "all", "nell", "sull", "dall", "coll", "quell",
            "quest", "bell", "sant", "tutt", "nient", "mezz", "anch", "neanch", "nessun", "ognun", "alcun", "ciascun",
            "com", "cos", "dov", "quand", "senz", "cent", "grand", "pover", "sott", "sopr", "contr", "null", "altr",
            "degl", "agl", "negl", "dagl", "sugl", "quegl", "begl", "ch", "quant", "cert", "vent",
        ],
        Language::French => &["l", "d", "j", "m", "t", "s", "n", "c", "qu", "jusqu", "lorsqu", "puisqu", "quoiqu", "quelqu", "presqu", "entr"],
        _ => &[],
    }
}

/// A dictionary that cannot be read.
#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "the dictionary cannot be read: {}", self.0)
    }
}

impl std::error::Error for Error {}

/// The words that the user taught: one for each line of a file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Taught(BTreeSet<String>);

impl Taught {
    pub fn read(text: &str) -> Self {
        let words = text.lines().map(plain).map(|word| word.trim().to_owned());
        Self(words.filter(|word| !word.is_empty()).collect())
    }

    pub fn write(&self) -> String {
        self.0.iter().map(|word| format!("{word}\n")).collect()
    }

    /// If it was not there.
    pub fn add(&mut self, word: &str) -> bool {
        self.0.insert(plain(word))
    }

    /// If it was there.
    pub fn remove(&mut self, word: &str) -> bool {
        self.0.remove(&plain(word))
    }

    pub fn contains(&self, word: &str) -> bool {
        self.0.contains(&plain(word))
    }

    /// A word that was taught is right at the start of a sentence and in capitals, too.
    fn accepts(&self, word: &str) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let lower = word.to_lowercase();
        self.0.contains(word)
            || self.0.contains(&lower)
            || is_capitals(word) && self.0.iter().any(|taught| taught.to_lowercase() == lower)
    }
}

/// The spelling of a language.
pub struct Speller {
    language: Language,
    dictionaries: Vec<Dictionary>,
}

impl fmt::Debug for Speller {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Speller").field("language", &self.language).finish_non_exhaustive()
    }
}

impl Speller {
    /// `files` are the rules (`.aff`) and the words (`.dic`) of each dictionary, in UTF-8.
    pub fn new<'a>(language: Language, files: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<Self, Error> {
        let without_mark = |text: &'a str| text.trim_start_matches('\u{feff}');
        let read = |(rules, words)| {
            Dictionary::new(without_mark(rules), without_mark(words)).map_err(|error| Error(error.to_string()))
        };
        let dictionaries = files.into_iter().map(read).collect::<Result<_, _>>()?;
        Ok(Self { language, dictionaries })
    }

    pub fn language(&self) -> Language {
        self.language
    }

    /// The bytes of the words that are wrong, in order.
    pub fn check(&self, text: &str, taught: &Taught) -> Vec<Range<usize>> {
        let mut wrong = Vec::new();
        for word in words(text) {
            if self.is_right(&text[word.clone()], taught) {
                continue;
            }
            // Of a word made of more words only some can be wrong.
            let mut from = word.start;
            for part in text[word].split('-') {
                if !self.is_right(part, taught) {
                    wrong.push(from..from + part.len());
                }
                from += part.len() + 1;
            }
        }
        wrong
    }

    /// If a word is right.
    pub fn is_right(&self, word: &str, taught: &Taught) -> bool {
        let word = &*plain(word);
        let mut letters = word.chars().filter(|c| c.is_alphabetic());
        // A single letter is a name, an item of a list, an unknown quantity.
        if letters.nth(1).is_none() || word.chars().any(char::is_numeric) || is_name_of_things(word) {
            return true;
        }
        let knows = |word: &str| taught.accepts(word) || self.dictionaries.iter().any(|d| d.check(word));
        if knows(word) {
            return true;
        }
        // The apostrophe at the end can be a quotation mark.
        if let Some(bare) = word.strip_suffix('\'') {
            return elisions(self.language).contains(&&*bare.to_lowercase()) || self.is_right(bare, taught);
        }
        if let Some((before, after)) = word.split_once('\'') {
            if elisions(self.language).contains(&&*before.to_lowercase()) {
                return self.is_right(after, taught);
            }
            if after == "s" && matches!(self.language, Language::English | Language::German) {
                return knows(before);
            }
        }
        false
    }

    /// What a wrong word could be, the best first.
    pub fn suggest(&self, word: &str) -> Vec<String> {
        let curly = word.contains('’');
        let word = plain(word);
        // What is before the apostrophe stays there.
        let (before, rest) = match word.split_once('\'') {
            Some((before, rest)) if rest.chars().count() > 1 && elisions(self.language).contains(&&*before.to_lowercase()) => {
                (&word[..=before.len()], rest)
            }
            _ => ("", &*word),
        };
        let mut found: Vec<String> = Vec::new();
        let lists = self.dictionaries.iter().map(|dictionary| {
            let mut list = Vec::new();
            dictionary.suggest(rest, &mut list);
            list
        });
        let mut lists: Vec<_> = lists.map(Vec::into_iter).collect();
        // One from each, in turn: a dictionary is not better than the others.
        loop {
            let mut turn = lists.iter_mut().filter_map(Iterator::next).peekable();
            if turn.peek().is_none() || found.len() >= SUGGESTIONS {
                break;
            }
            for word in turn {
                let word = format!("{before}{word}");
                let word = if curly { word.replace('\'', "’") } else { word };
                if !found.contains(&word) {
                    found.push(word);
                }
            }
        }
        found.truncate(SUGGESTIONS);
        found
    }
}

/// With the apostrophe of the dictionaries, and without what only says where a line can break.
fn plain(word: &str) -> String {
    let word = word.chars().filter(|c| *c != '\u{ad}');
    word.map(|c| if c == '’' { '\'' } else { c }).collect()
}

fn is_capitals(word: &str) -> bool {
    word.chars().any(char::is_uppercase) && !word.chars().any(char::is_lowercase)
}

/// An acronym, such as NATO, or a name with capitals inside, such as LaTeX: no dictionary has them.
fn is_name_of_things(word: &str) -> bool {
    let after = word.rsplit('\'').next().unwrap_or(word);
    is_capitals(after) || after.chars().zip(after.chars().skip(1)).any(|(a, b)| a.is_lowercase() && b.is_uppercase())
}

/// The bytes of the words of a text, without what is not one: addresses, names of files.
pub fn words(text: &str) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    for piece in text.split_inclusive(char::is_whitespace) {
        let start = from;
        from += piece.len();
        if !is_address(piece.trim_end()) {
            words_of(piece, start, &mut found);
        }
    }
    found
}

fn is_address(piece: &str) -> bool {
    let inside = |c: char| {
        let mut parts = piece.split(c).peekable();
        let mut before = false;
        while let Some(part) = parts.next() {
            let ends = part.chars().next_back().is_some_and(char::is_alphanumeric);
            let starts = parts.peek().and_then(|next| next.chars().next()).is_some_and(char::is_alphanumeric);
            before |= ends && starts;
        }
        before
    };
    piece.contains("://") || inside('@') || inside('.') || inside('_')
}

fn words_of(piece: &str, start: usize, found: &mut Vec<Range<usize>>) {
    // A mark that is written apart from its letter is part of it.
    let is_letter = |c: char| c.is_alphanumeric() || c == '\u{ad}' || ('\u{300}'..='\u{36f}').contains(&c);
    let mut word: Option<Range<usize>> = None;
    let mut chars = piece.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().is_some_and(|(_, c)| is_letter(*c));
        let goes_on = match c {
            _ if is_letter(c) => true,
            '\'' | '’' => word.is_some(),
            '-' => word.is_some() && next,
            _ => false,
        };
        if goes_on {
            let end = at + c.len_utf8();
            word = Some(word.map_or(at, |word| word.start)..end);
        } else if let Some(word) = word.take() {
            found.push(start + word.start..start + word.end);
        }
    }
    found.extend(word.map(|word| start + word.start..start + word.end));
}
