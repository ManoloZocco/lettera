//! The language a document is written in, for the spell checker (`language-detect.ts`).
//!
//! Different from the app on purpose: `whatlang` in place of `franc-min`. The app takes the best of its six
//! languages whatever the text is, so Dutch reads as German and Romanian as Italian; here a text in any other
//! language gives nothing, and the spell checker stays as it is. On texts of 100 characters made of Tatoeba
//! sentences, 1000 for each language, `whatlang` is right as often as franc, or more, in five of the six languages
//! (Spanish 95.6% against 94.7%, Portuguese 99.1% against 94.8%) and a tenth of a point behind in English.

use lettera_model::js::is_space;
use lettera_model::{schema, Node, NodeType};

/// A shorter text says too little.
const MIN_TEXT_LENGTH: usize = 100;
/// How much of the start of a text is read, in UTF-16 code units like every length here.
const SAMPLE_LENGTH: usize = 600;
/// How long a language picked by hand is left alone: 30 minutes.
const MANUAL_OVERRIDE_MS: i64 = 30 * 60 * 1000;

/// A language that the spell checker has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Language {
    Italian,
    English,
    French,
    Spanish,
    German,
    Portuguese,
}

impl Language {
    /// The code in the settings (`spellcheckLanguage`).
    pub fn code(self) -> &'static str {
        match self {
            Language::Italian => "it",
            Language::English => "en",
            Language::French => "fr",
            Language::Spanish => "es",
            Language::German => "de",
            Language::Portuguese => "pt",
        }
    }

    pub const ALL: [Language; 6] = [
        Language::Italian,
        Language::English,
        Language::French,
        Language::Spanish,
        Language::German,
        Language::Portuguese,
    ];

    /// The language with this code: `it`, or `it-IT`. The spell checker turned off (`disabled`) is none.
    pub fn from_code(code: &str) -> Option<Language> {
        let base = code.split(['-', '_']).next()?.to_lowercase();
        Self::ALL.into_iter().find(|language| language.code() == base)
    }
}

/// The language of `text`, or `None` if it is too short or in none of the six.
pub fn detect(text: &str) -> Option<Language> {
    let text = text.trim_matches(is_space);
    let (mut length, mut end) = (0, text.len());
    for (at, c) in text.char_indices() {
        length += c.len_utf16();
        if length > SAMPLE_LENGTH {
            end = at;
            break;
        }
    }
    if length < MIN_TEXT_LENGTH {
        return None;
    }
    match whatlang::detect_lang(&text[..end])? {
        whatlang::Lang::Ita => Some(Language::Italian),
        whatlang::Lang::Eng => Some(Language::English),
        whatlang::Lang::Fra => Some(Language::French),
        whatlang::Lang::Spa => Some(Language::Spanish),
        whatlang::Lang::Deu => Some(Language::German),
        whatlang::Lang::Por => Some(Language::Portuguese),
        _ => None,
    }
}

/// The start of a document, enough for [`detect`] without going through a long one at every check: the text in its
/// first 2400 positions, with an empty line between blocks.
pub fn document_sample(doc: &Node) -> String {
    let mut sample = Sample { text: String::new(), left: SAMPLE_LENGTH * 4, first: true };
    sample.children(doc);
    sample.text
}

/// Whether a language picked by hand at `picked_ms` still holds at `now_ms`: detection leaves it alone.
pub fn manual_override_active(picked_ms: Option<i64>, now_ms: i64) -> bool {
    picked_ms.is_some_and(|at| now_ms < at.saturating_add(MANUAL_OVERRIDE_MS))
}

/// The walk of `textBetween`. `left` is how many positions remain: one for each code unit, one for a leaf, and one on
/// either side of any other node.
struct Sample {
    text: String,
    left: usize,
    first: bool,
}

impl Sample {
    fn children(&mut self, parent: &Node) {
        for node in &parent.content {
            if self.left == 0 {
                return;
            }
            if node.kind == NodeType::Text {
                self.push(node.text.as_deref().unwrap_or_default());
                continue;
            }
            let def = schema().node(&node.kind);
            if def.is_some_and(|def| !def.inline && def.inline_content) && !std::mem::take(&mut self.first) {
                self.text.push_str("\n\n");
            }
            self.left -= 1;
            if !def.is_some_and(|def| def.content.is_empty()) {
                self.children(node);
                self.left = self.left.saturating_sub(1);
            }
        }
    }

    fn push(&mut self, text: &str) {
        for c in text.chars() {
            if c.len_utf16() > self.left {
                self.left = 0;
                return;
            }
            self.left -= c.len_utf16();
            self.text.push(c);
        }
    }
}
