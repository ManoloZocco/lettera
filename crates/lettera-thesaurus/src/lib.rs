//! Thesaurus: synonyms for the word under the cursor, in Italian and English.
//!
//! The data ships with the app (resources/thesaurus, built by
//! scripts/thesaurus/build.py) and is read the first time a language is
//! looked up, on a blocking thread, then kept for the session. Nothing goes
//! over the network: a lookup is a word and a language, both validated here, and
//! the app says where its files are.
//!
//! A lookup brings the word back to its lemma ("cantavamo" → cantare) and,
//! when asked to, puts every synonym in the same form ("canticchiavamo"). A
//! form is only ever produced from the morphology data or from regular
//! English rules; when it cannot be, the synonym comes back in its base form
//! marked `Form::Base`, so the editor can say so instead of inserting a wrong
//! word silently.

mod english;
mod italian;
mod table;

use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use serde::Serialize;
use unicode_normalization::UnicodeNormalization;

use english::English;
use italian::Italian;

/// Longest word or phrase accepted, in characters.
const MAX_QUERY_CHARS: usize = 64;
const MAX_QUERY_WORDS: usize = 4;
const MAX_ENTRIES: usize = 4;
const MAX_GROUPS: usize = 16;

/// How a synonym relates to the form of the word it would replace.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Form {
    /// The word was already in its base form, or the synonym never changes.
    Unchanged,
    /// `insert` is the synonym put in the same form as the word.
    Adapted,
    /// The synonym could not be put in that form: `insert` is its base form.
    Base,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// The synonym as the dictionary lists it.
    pub word: String,
    /// What replacing the word would insert (before restoring capitals).
    pub insert: String,
    pub form: Form,
    /// A broader term rather than a synonym (English, for thin senses).
    pub broader: bool,
    /// A noun whose gender differs from the word's, so articles and
    /// adjectives around it may need to change.
    pub gender_differs: bool,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    /// n, v, a, r, o or - (unknown).
    pub pos: String,
    /// Sense, register or definition notes, in the language of the data.
    pub labels: Vec<String>,
    pub items: Vec<Item>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub lemma: String,
    pub groups: Vec<Group>,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Lookup {
    pub lang: String,
    pub entries: Vec<Entry>,
}

/// One group of a .syn line, still borrowing from the table.
pub(crate) struct RawGroup<'a> {
    pub pos: char,
    pub labels: Vec<&'a str>,
    pub words: Vec<&'a str>,
}

pub(crate) fn parse_groups(rest: &str) -> Vec<RawGroup<'_>> {
    rest.split('\t')
        .filter_map(|g| {
            let mut parts = g.splitn(3, '|');
            let pos = parts.next()?.chars().next().unwrap_or('-');
            let labels = parts.next()?.split(';').filter(|l| !l.is_empty()).collect();
            let words: Vec<&str> = parts.next()?.split(';').filter(|w| !w.is_empty()).collect();
            (!words.is_empty()).then_some(RawGroup { pos, labels, words })
        })
        .collect()
}

/// Lower case, with ’ written as ', as the data files store their keys.
pub(crate) fn normalize(word: &str) -> String {
    word.trim().replace('’', "'").to_lowercase()
}

fn valid_query(word: &str) -> bool {
    let chars = word.chars().count();
    (1..=MAX_QUERY_CHARS).contains(&chars)
        && word.split(' ').filter(|w| !w.is_empty()).count() <= MAX_QUERY_WORDS
        && word.chars().any(char::is_alphabetic)
        && word
            .chars()
            .all(|c| c.is_alphabetic() || matches!(c, ' ' | '\'' | '’' | '-') || is_combining_mark(c))
}

/// Decomposed accents ("e" + U+0300) are letters too.
fn is_combining_mark(c: char) -> bool {
    matches!(c as u32, 0x0300..=0x036F)
}

// ── Data loading ──────────────────────────────────────────────────────────

// Kept once loaded. A failed load is not kept: the next lookup tries again.
// Holding the lock while loading makes a second first lookup wait for the
// first instead of loading twice.
static ITALIAN: Mutex<Option<Arc<Italian>>> = Mutex::new(None);
static ENGLISH: Mutex<Option<Arc<English>>> = Mutex::new(None);

fn cached<T>(
    slot: &Mutex<Option<Arc<T>>>,
    lang: &str,
    load: impl FnOnce() -> Result<T, String>,
) -> Result<Arc<T>, String> {
    let mut slot = slot.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(data) = slot.as_ref() {
        return Ok(data.clone());
    }
    let started = Instant::now();
    let data = Arc::new(load()?);
    log::info!("thesaurus: {lang} data loaded in {} ms", started.elapsed().as_millis());
    *slot = Some(data.clone());
    Ok(data)
}

fn italian(dir: &Path) -> Result<Arc<Italian>, String> {
    cached(&ITALIAN, "it", || Italian::load(dir))
}

fn english(dir: &Path) -> Result<Arc<English>, String> {
    cached(&ENGLISH, "en", || English::load(dir))
}

/// Synonyms of `word` in `lang` ("it" or "en"), from the files in `dir`. `before` is the word that
/// precedes it in the text, used to tell "il calcio" from "io calcio";
/// `adapt` puts the synonyms in the word's form.
pub fn lookup_in(
    dir: &Path,
    word: &str,
    lang: &str,
    before: Option<&str>,
    adapt: bool,
) -> Result<Lookup, String> {
    // The files have composed accents; a text can have them apart.
    let word: String = word.trim().nfc().collect();
    let word = word.as_str();
    if !valid_query(word) {
        return Err("Invalid word".to_string());
    }
    // A preceding word only steers the order; anything odd is just dropped.
    let before = before
        .map(str::trim)
        .filter(|b| b.chars().count() <= 32 && b.chars().all(|c| c.is_alphabetic() || c == '\'' || c == '’'))
        .map(|before| normalize(&before.nfc().collect::<String>()));
    let mut entries = match lang {
        "it" => italian(dir)?.lookup(word, before.as_deref(), adapt),
        "en" => english(dir)?.lookup(word, before.as_deref(), adapt),
        _ => return Err("Unsupported language".to_string()),
    };
    entries.truncate(MAX_ENTRIES);
    for e in &mut entries {
        e.groups.truncate(MAX_GROUPS);
    }
    Ok(Lookup {
        lang: lang.to_string(),
        entries,
    })
}

#[cfg(test)]
pub(crate) fn test_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src-tauri/resources/thesaurus")
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn rejects_odd_input() {
        let dir = test_dir();
        for bad in [
            "",
            "   ",
            "a/b",
            "../it.syn",
            "word\u{0}",
            "uno due tre quattro cinque",
            "123",
            &"a".repeat(65),
        ] {
            assert!(
                lookup_in(&dir, bad, "it", None, true).is_err(),
                "{bad:?} should be rejected"
            );
        }
        assert_eq!(
            lookup_in(&dir, "casa", "fr", None, true).unwrap_err(),
            "Unsupported language"
        );
        assert!(lookup_in(&dir, "l'amico", "it", None, true).is_ok());
        assert!(lookup_in(&dir, "perché", "it", None, true).is_ok());
        let apart = lookup_in(&dir, "citta\u{300}", "it", None, true).unwrap();
        assert!(!apart.entries.is_empty());
    }

    #[test]
    fn ignores_an_odd_preceding_word() {
        let dir = test_dir();
        let a = lookup_in(&dir, "calcio", "it", Some("il<script>"), true).unwrap();
        assert!(!a.entries.is_empty());
    }

    /// cargo test --release -p lettera-thesaurus timings -- --ignored --nocapture
    #[test]
    #[ignore]
    fn timings() {
        let dir = test_dir();
        for lang in ["it", "en"] {
            let started = Instant::now();
            lookup_in(&dir, "casa", lang, None, true).unwrap();
            println!(
                "{lang}: first lookup, with loading: {} ms",
                started.elapsed().as_millis()
            );
        }
        let words = [
            "cantavamo",
            "bellissime",
            "case",
            "stanche",
            "dissero",
            "piano",
            "calcio",
            "tempo",
        ];
        let started = Instant::now();
        for _ in 0..100 {
            for w in words {
                lookup_in(&dir, w, "it", None, true).unwrap();
            }
        }
        println!("it: {} µs per lookup", started.elapsed().as_micros() / 800);
        let started = Instant::now();
        for _ in 0..100 {
            for w in ["went", "houses", "happier", "said", "running", "bank", "light", "fast"] {
                lookup_in(&dir, w, "en", None, true).unwrap();
            }
        }
        println!("en: {} µs per lookup", started.elapsed().as_micros() / 800);
    }

    /// Records real answers for the website's demo build (src/demo/seed/thesaurus.json, or
    /// thesaurus.en.json for the English demo; scripts/sito/thesaurus-prova.sh runs both):
    /// `DEMO_WORDS_FILE=<one word per line> DEMO_THESAURUS_OUT=<file.json>
    /// [DEMO_THESAURUS_LANG=en] cargo test -p lettera-thesaurus dump_for_demo -- --ignored`.
    #[test]
    #[ignore]
    fn dump_for_demo() {
        let words = std::fs::read_to_string(std::env::var("DEMO_WORDS_FILE").unwrap()).unwrap();
        let dir = test_dir();
        let lang = std::env::var("DEMO_THESAURUS_LANG").unwrap_or_else(|_| "it".into());
        let answers: std::collections::BTreeMap<&str, Lookup> = words
            .lines()
            .map(str::trim)
            .filter(|w| !w.is_empty())
            .filter_map(|w| lookup_in(&dir, w, &lang, None, true).ok().map(|l| (w, l)))
            .filter(|(_, l)| !l.entries.is_empty())
            .collect();
        std::fs::write(std::env::var("DEMO_THESAURUS_OUT").unwrap(), serde_json::to_string(&answers).unwrap()).unwrap();
    }

    #[test]
    fn parses_groups() {
        let g = parse_groups("a|di luogo;fig|ameno;pittoresco\tn||\t-||grazia");
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].pos, 'a');
        assert_eq!(g[0].labels, vec!["di luogo", "fig"]);
        assert_eq!(g[0].words, vec!["ameno", "pittoresco"]);
        assert_eq!(g[1].pos, '-');
    }
}
