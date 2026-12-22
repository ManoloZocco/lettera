//! The most used words of a text (`word-frequency.ts`). The stop words of Italian and English are filtered
//! together, whatever the language of the text.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use lettera_model::{Node, NodeType};
use serde::Serialize;

/// One word and how often it appears.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub word: String,
    pub count: usize,
    /// Percentage of the analyzed words.
    pub percent: f64,
}

/// The result of [`analyze`].
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Frequency {
    /// By count, the highest first; equal counts in order of first appearance.
    pub entries: Vec<Entry>,
    /// Words counted, after the stop words and the minimum length.
    pub total_analyzed: usize,
    /// Words longer than one UTF-16 code unit, stop words included.
    pub total_words: usize,
    pub unique_words: usize,
}

/// The text of the document as `textContent` gives it: the text nodes one after the other, with nothing
/// between blocks.
pub fn plain_text(doc: &Node) -> String {
    fn gather(node: &Node, out: &mut String) {
        if node.kind == NodeType::Text {
            out.push_str(node.text.as_deref().unwrap_or_default());
        }
        for child in &node.content {
            gather(child, out);
        }
    }
    let mut out = String::new();
    gather(doc, &mut out);
    out
}

/// The characters that stay after `replace(/[^\p{L}\p{N}\s]/gu, "")`, in runs.
#[allow(clippy::unwrap_used)] // The pattern is a constant that compiles: the tests run it.
fn kept() -> &'static regress::Regex {
    static KEPT: OnceLock<regress::Regex> = OnceLock::new();
    KEPT.get_or_init(|| regress::Regex::with_flags(r"[\p{L}\p{N}\s]+", "u").unwrap())
}

/// Returns the frequency of the words of `text` that have at least `min_length` UTF-16 code units (the app
/// uses 2). Words of one code unit are never counted.
pub fn analyze(text: &str, min_length: usize) -> Frequency {
    static STOP: OnceLock<HashSet<&str>> = OnceLock::new();
    let stop = STOP.get_or_init(|| STOP_WORDS_IT.iter().chain(STOP_WORDS_EN).copied().collect());

    // Typographic quotes and dashes separate words; everything else that is not a letter, a digit or white
    // space disappears, and its neighbours join.
    let lower = text.to_lowercase().replace(
        ['\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{ab}', '\u{bb}', '\u{2013}', '\u{2014}'],
        " ",
    );
    let clean: String = kept().find_iter(&lower).map(|found| &lower[found.range()]).collect();

    let mut result = Frequency::default();
    let mut positions: HashMap<&str, usize> = HashMap::new();
    // What is left is only letters, digits and the white space of `\s`: of the characters that Rust calls white
    // space and JavaScript does not (U+0085), none gets here.
    for word in clean.split(|c: char| c.is_whitespace() || c == '\u{feff}') {
        let length = word.encode_utf16().count();
        if length <= 1 {
            continue;
        }
        result.total_words += 1;
        if length < min_length || stop.contains(word) {
            continue;
        }
        result.total_analyzed += 1;
        let at = *positions.entry(word).or_insert_with(|| {
            result.entries.push(Entry { word: word.to_owned(), count: 0, percent: 0.0 });
            result.entries.len() - 1
        });
        result.entries[at].count += 1;
    }
    result.unique_words = result.entries.len();
    for entry in &mut result.entries {
        entry.percent = entry.count as f64 / result.total_analyzed as f64 * 100.0;
    }
    // Stable, like `Array.prototype.sort`.
    result.entries.sort_by_key(|entry| std::cmp::Reverse(entry.count));
    result
}

// The two lists of `word-frequency.ts`, as they are (repetitions included).
#[rustfmt::skip]
const STOP_WORDS_IT: &[&str] = &[
    "il", "lo", "la", "i", "gli", "le", "l", "un", "uno", "una", "di", "a", "da", "in", "con", "su", "per", "tra",
    "fra", "al", "allo", "alla", "ai", "agli", "alle", "del", "dello", "della", "dei", "degli", "delle", "dal",
    "dallo", "dalla", "dai", "dagli", "dalle", "nel", "nello", "nella", "nei", "negli", "nelle", "sul", "sullo",
    "sulla", "sui", "sugli", "sulle", "e", "o", "ma", "però", "anche", "né", "che", "se", "come", "quando", "perché",
    "poiché", "mentre", "quindi", "dunque", "oppure", "io", "tu", "lui", "lei", "noi", "voi", "loro", "esso", "essa",
    "mi", "ti", "ci", "vi", "si", "me", "te", "ce", "ve", "se", "questo", "questa", "questi", "queste", "quello",
    "quella", "quelli", "quelle", "chi", "cui", "quale", "quali", "è", "sono", "era", "erano", "sei", "siamo",
    "siete", "stato", "stata", "ha", "ho", "hai", "hanno", "abbiamo", "avete", "aveva", "avevano", "essere", "avere",
    "fare", "dire", "andare", "stare", "fatto", "detto", "andato", "stata", "stati", "state", "non", "più", "molto",
    "poco", "già", "ancora", "sempre", "mai", "solo", "così", "dove", "qui", "là", "ora", "poi", "dopo", "prima",
    "tutto", "tutti", "tutta", "tutte", "ogni", "altro", "altra", "altri", "altre", "proprio", "stesso", "stessa",
    "c", "d", "s", "n",
];

#[rustfmt::skip]
const STOP_WORDS_EN: &[&str] = &[
    "a", "an", "the", "at", "by", "for", "from", "in", "into", "of", "on", "to", "with", "and", "but", "or", "nor",
    "so", "yet", "both", "either", "neither", "if", "when", "while", "because", "since", "although", "though", "i",
    "me", "my", "mine", "myself", "you", "your", "yours", "yourself", "he", "him", "his", "himself", "she", "her",
    "hers", "herself", "it", "its", "itself", "we", "us", "our", "ours", "ourselves", "they", "them", "their",
    "theirs", "themselves", "this", "that", "these", "those", "who", "whom", "whose", "which", "what", "is", "am",
    "are", "was", "were", "be", "been", "being", "has", "have", "had", "having", "do", "does", "did", "doing", "done",
    "will", "would", "shall", "should", "may", "might", "can", "could", "must", "need", "not", "no", "very", "just",
    "also", "still", "even", "only", "here", "there", "now", "then", "where", "how", "why", "all", "each", "every",
    "any", "some", "few", "many", "much", "more", "most", "other", "another", "such", "than", "too", "as", "about",
    "up", "out", "down", "s", "t", "re", "ve", "ll", "d", "m",
];
