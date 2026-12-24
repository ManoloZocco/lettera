//! From the cursor to the word to look up in the thesaurus, and from the chosen synonym back to the text
//! (`thesaurus.ts`).

use std::sync::OnceLock;

use lettera_doc::commands::Done;
use lettera_doc::{Editor, Recording, Selection, State};
use lettera_model::js::is_space;
use lettera_model::MarkType;
use regress::Regex;

use crate::language::Language;
use crate::Units;

const MAX_WORDS: usize = 4;
/// In UTF-16 units.
const MAX_LENGTH: usize = 64;

/// The text that a synonym would replace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub from: usize,
    pub to: usize,
    pub text: String,
    /// The word before it in the same block, which tells `il calcio` from `io calcio`.
    pub before: Option<String>,
}

/// The language to look words up in: the one of the document, or that of the interface (`it-IT`) if the spell checker is
/// off. Only Italian and English have a thesaurus.
pub fn language_for(document: Option<Language>, interface: &str) -> Option<Language> {
    let language = document.or_else(|| Language::from_code(interface));
    language.filter(|language| matches!(language, Language::Italian | Language::English))
}

struct Patterns {
    /// With its hyphens and apostrophes: `well-known`, `don’t`.
    word: Regex,
    /// A letter, or an accent of its own.
    letter: Regex,
    /// `l'`, `dell'`, `quest'`.
    elided: Regex,
    elided_before: Regex,
    word_before: Regex,
}

#[allow(clippy::unwrap_used)] // The patterns are constants that compile: the tests run them.
fn patterns() -> &'static Patterns {
    static PATTERNS: OnceLock<Patterns> = OnceLock::new();
    let compile = |pattern| Regex::with_flags(pattern, "u").unwrap();
    PATTERNS.get_or_init(|| Patterns {
        word: compile(r"[\p{L}\p{M}]+(?:[-'’][\p{L}\p{M}]+)*"),
        letter: compile(r"[\p{L}\p{M}]"),
        elided: compile(r"^\p{L}{1,6}['’]"),
        elided_before: compile(r"(?<!\p{L})\p{L}{1,6}['’]$"),
        word_before: compile(r"(?<![\p{L}\p{M}])([\p{L}\p{M}]+(?:['’][\p{L}\p{M}]+)*)\s+$"),
    })
}

/// The selected text, or the word with the cursor. Nothing if a thesaurus cannot have it: more than a few words, more than
/// one block, code.
pub fn target(state: &State, language: Option<Language>) -> Option<Target> {
    let (from, to) = state.selection().range(state.doc());
    let (start, end) = (state.doc().resolve(from).ok()?, state.doc().resolve(to).ok()?);
    let block = start.parent();
    let is_code = block.def().code || start.marks().iter().any(|mark| *mark.kind() == MarkType::Code);
    if !block.is_textblock() || is_code || !start.same_parent(&end) {
        return None;
    }

    let text = crate::block_text_with(block, "\u{fffc}");
    let units = Units::new(&text);
    let patterns = patterns();
    let (mut first, last) = if from == to {
        let cursor = units.byte(start.parent_offset());
        let word = patterns.word.find_iter(&text).find(|m| m.start() <= cursor && cursor <= m.end())?;
        (word.start(), word.end())
    } else {
        // The spaces and the signs at the two ends are not of the word.
        let selected = units.byte(start.parent_offset())..units.byte(end.parent_offset());
        let mut letters = patterns.letter.find_iter(&text[selected.clone()]);
        let one = letters.next()?;
        let last = letters.last().map_or(one.end(), |m| m.end());
        (selected.start + one.start(), selected.start + last)
    };
    // `l'amico`: the word is `amico`.
    if language == Some(Language::Italian) && !text[first..last].contains(' ') {
        if let Some(article) = patterns.elided.find(&text[first..last]).filter(|m| first + m.end() < last) {
            first += article.end();
        }
    }

    let word = &text[first..last];
    let words = word.split(is_space).filter(|part| !part.is_empty()).count();
    if !word.contains(char::is_alphabetic) || word.contains('\u{fffc}') || word.encode_utf16().count() > MAX_LENGTH || words > MAX_WORDS {
        return None;
    }
    let before = &text[..first];
    let previous = patterns.elided_before.find(before).map(|m| m.range());
    let previous = previous.or_else(|| patterns.word_before.find(before)?.group(1));
    let at = |byte: usize| from - start.parent_offset() + text[..byte].encode_utf16().count();
    Some(Target {
        from: at(first),
        to: at(last),
        text: word.to_owned(),
        before: previous.map(|range| before[range].to_owned()),
    })
}

/// Gives to a synonym the capitals of the word it replaces: `Bello` → `Carino`, `BELLO` → `CARINO`.
pub fn match_case(original: &str, synonym: &str) -> String {
    let is_upper = |c: &char| c.to_lowercase().next() != Some(*c);
    let mut letters = original.chars().filter(|c| c.is_alphabetic());
    let Some(first) = letters.next().filter(is_upper) else { return synonym.to_owned() };
    let mut rest = letters.peekable();
    let is_all_upper = rest.peek().is_some() && rest.all(|c| c.to_uppercase().eq([c]));
    let mut chars = synonym.chars();
    match chars.next() {
        _ if is_all_upper && first.to_uppercase().eq([first]) => synonym.to_uppercase(),
        Some(c) => c.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// Puts a synonym in place of the target, with its marks and the cursor after it. It is undone on its own. Answers no if
/// the text has changed meanwhile.
pub fn replace(editor: &mut Editor, target: &Target, synonym: &str, time: u64) -> Done {
    let doc = editor.state().doc();
    if target.to > doc.content().size() || doc.text_between(target.from, target.to, " ") != target.text {
        return Ok(false);
    }
    let mut change = editor.state().transaction();
    change.insert_text_at(synonym, target.from, target.to)?;
    change.set_selection(Selection::cursor(target.from + synonym.encode_utf16().count()))?;
    editor.close_group();
    editor.apply(&change, Recording::Normal, time)?;
    editor.close_group();
    Ok(true)
}
