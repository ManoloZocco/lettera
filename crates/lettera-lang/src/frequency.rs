//! The most used words of a text (`word-frequency.ts`). The stop words of Italian and English are filtered
//! together, whatever the language of the text.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use lettera_model::{schema, Node, NodeType};
use serde::Serialize;

use crate::count::is_leaf;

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

/// The text of the document. Blocks and line breaks are apart: the last word of a paragraph is not one with
/// the first of the next.
pub fn plain_text(doc: &Node) -> String {
    fn gather(node: &Node, out: &mut String) {
        if node.kind == NodeType::Text {
            return out.push_str(node.text.as_deref().unwrap_or_default());
        }
        // What is in a formula goes on with the text around it.
        let goes_on = !is_leaf(node) && schema().node(&node.kind).is_some_and(|def| def.inline);
        if !goes_on && !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
        for child in &node.content {
            gather(child, out);
        }
    }
    let mut out = String::new();
    gather(doc, &mut out);
    out
}

/// What is taken away from the text, what is another word, and the words. The patterns are those of
/// `word-frequency.ts`.
struct Patterns {
    unseen: regress::Regex,
    negative: regress::Regex,
    word: regress::Regex,
}

#[allow(clippy::unwrap_used)] // The patterns are constants that compile: the tests run them.
fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        let regex = |pattern| regress::Regex::with_flags(pattern, "u").unwrap();
        Patterns {
            // Soft hyphens and the like are inside a word, and are not seen.
            unseen: regex(r"\p{Cf}"),
            // «don't» is one word, and says «not».
            negative: regex(r"\p{L}+n['\u2019]t(?!\p{L})"),
            word: regex(r"\p{N}+(?:[.,]\p{N}+)+|[\p{L}\p{M}\p{N}]+"),
        }
    })
}

/// Returns the frequency of the words of `text` that have at least `min_length` UTF-16 code units (the app
/// uses 2). Words of one code unit are never counted.
pub fn analyze(text: &str, min_length: usize) -> Frequency {
    static STOP: OnceLock<HashSet<&str>> = OnceLock::new();
    let stop = STOP.get_or_init(|| STOP_WORDS_IT.iter().chain(STOP_WORDS_EN).copied().collect());

    // Punctuation separates the words, apostrophes included, except inside a number.
    let Patterns { unseen, negative, word } = patterns();
    let lower = unseen.replace_all(&text.to_lowercase(), "");
    let lower = negative.replace_all(&lower, "not");

    let mut result = Frequency::default();
    let mut positions: HashMap<&str, usize> = HashMap::new();
    for found in word.find_iter(&lower) {
        let word = &lower[found.range()];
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
    "sulla", "sui", "sugli", "sulle", "all", "dell", "dall", "nell", "sull", "quell", "quest", "anch", "com", "po", "e", "o", "ma", "però", "anche", "né", "che", "se", "come", "quando", "perché",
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
