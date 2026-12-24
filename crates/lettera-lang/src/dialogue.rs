//! The dialogue in a text, by the quotation marks and the dashes that each language uses for it, for the mode that
//! dims the narration (`DialogueFocus.ts`).
//!
//! Quotation marks:
//! - Italian: «…» (most publishers), “…”, "…"; ‘…’ for a quote inside dialogue;
//! - English: “…” with ‘…’ inside (US), the opposite in British usage;
//! - French: « … », with a no-break space inside;
//! - Spanish and Portuguese: «…» and “…” for quotations (dialogue itself uses dashes);
//! - German: „…“, »…« with the points inwards, ‚…‘ inside; Swiss German uses «…» like French.
//!
//! Dashes:
//! - Italian and Portuguese: `— Ciao — disse Marco. — Come stai?`, with what the narrator says between two dashes with
//!   spaces around (some editions use –, and who writes plain text a hyphen with spaces);
//! - Spanish: `—Hola —dijo Juan—. ¿Qué tal?`, where the dash is close to the words;
//! - French: « … » around the exchange and — at each change of speaker, often with nothing before the verb:
//!   `— Oui, répondit-elle.`

use std::ops::Range;

use lettera_doc::Node;
use lettera_model::js::is_space;

use crate::language::Language;
use crate::{block_text, Units};

fn verbs(language: Language) -> &'static [&'static str] {
    match language {
        Language::Italian => &[
            "disse", "rispose", "chiese", "replicò", "sussurrò", "mormorò", "sospirò", "aggiunse", "continuò",
            "osservò", "gridò", "domandò", "esclamò", "proseguì", "raccontò", "chiamò",
        ],
        Language::English => &[
            "said", "replied", "asked", "answered", "whispered", "murmured", "sighed", "muttered", "told", "added",
            "continued", "noted", "shouted", "cried", "called",
        ],
        Language::French => &[
            "dit", "répondit", "demanda", "ajouta", "murmura", "chuchota", "soupira", "cria", "reprit", "observa",
        ],
        Language::Spanish => &[
            "dijo", "respondió", "preguntó", "contestó", "añadió", "susurró", "murmuró", "suspiró", "gritó", "exclamó",
            "afirmó",
        ],
        Language::German => &[
            "sagte", "antwortete", "fragte", "erwiderte", "flüsterte", "murmelte", "hauchte", "rief", "fügte", "meinte",
        ],
        Language::Portuguese => &[
            "disse", "respondeu", "perguntou", "retrucou", "acrescentou", "sussurrou", "murmurou", "suspirou",
            "gritou", "exclamou",
        ],
    }
}

fn is_word(c: Option<&char>) -> bool {
    c.is_some_and(|c| c.is_alphanumeric())
}

fn space(c: Option<&char>) -> bool {
    c.is_some_and(|c| is_space(*c))
}

/// Where a verb of `list` that starts at `at` ends, if it is a whole word there.
fn verb_at(text: &[char], at: usize, mut list: impl Iterator<Item = &'static str>) -> Option<usize> {
    let is_here = |verb: &str| {
        let mut end = at;
        for expected in verb.chars() {
            if !text.get(end)?.to_lowercase().eq([expected]) {
                return None;
            }
            end += 1;
        }
        (!is_word(text.get(end))).then_some(end)
    };
    list.find_map(is_here)
}

/// The marks that close the quote opened at `i`, if one is opened there.
fn closers(text: &[char], i: usize, language: Option<Language>) -> Option<&'static [char]> {
    let german = language == Some(Language::German);
    let opens_a_word = text.get(i + 1).is_some_and(|c| !is_space(*c));
    match text[i] {
        '«' => Some(&['»']),
        '»' if german => Some(&['«']),
        '„' => Some(&['“', '”']),
        '‚' => Some(&['‘', '’']),
        '“' if opens_a_word => Some(&['”']),
        '‘' if opens_a_word && !german => Some(&['’']),
        '"' if opens_a_word => Some(&['"']),
        '\'' if opens_a_word && !(i > 0 && is_word(text.get(i - 1))) => Some(&['\'']),
        _ => None,
    }
}

/// Each quote goes with its own closing mark, in one pass, so that the “ that closes a German quote does not open an
/// English one.
fn quotes(text: &[char], language: Option<Language>, found: &mut Vec<Range<usize>>) {
    let mut i = 0;
    while i < text.len() {
        let Some(closers) = closers(text, i, language) else {
            i += 1;
            continue;
        };
        // ’ and ' are also the apostrophe (don’t, dov’è): then a letter follows.
        let is_apostrophe = |k: usize| matches!(text[k], '’' | '\'') && is_word(text.get(k + 1));
        match (i + 1..text.len()).find(|&k| closers.contains(&text[k]) && !is_apostrophe(k)) {
            Some(close) => {
                found.push(i..close + 1);
                i = close + 1;
            }
            // A straight quote alone is more probably an apostrophe, or a mistake.
            None if text[i] == '\'' => i += 1,
            // A speech that goes on in the next paragraph, where the mark is repeated, or one that is being written.
            None => {
                found.push(i..text.len());
                return;
            }
        }
    }
}

fn is_dash(c: char) -> bool {
    matches!(c, '—' | '–')
}

/// Is there a dash at `at`, or a hyphen with a space after it?
fn opens_a_turn(line: &[char], at: usize) -> bool {
    line.get(at).is_some_and(|&c| is_dash(c) || (c == '-' && space(line.get(at + 1))))
}

/// Where the first turn of a line starts: with the line, after a colon, or after a full stop if a capital letter
/// follows. Any other dash is an aside of the narration.
fn turn_start(line: &[char]) -> Option<usize> {
    let after_spaces = |from: usize| (from..line.len()).find(|&k| !is_space(line[k]));
    let first = after_spaces(0)?;
    if opens_a_turn(line, first) {
        return Some(first);
    }
    (first..line.len()).find_map(|i| {
        let after_stop = matches!(line[i], '.' | '!' | '?' | '…');
        if line[i] != ':' && !after_stop {
            return None;
        }
        let dash = after_spaces(i + 1).filter(|&dash| opens_a_turn(line, dash))?;
        let is_capital = |k: usize| line[k].is_uppercase() || "¿¡«“\"'‘„»".contains(line[k]);
        (!after_stop || (dash > i + 1 && after_spaces(dash + 1).is_some_and(is_capital))).then_some(dash)
    })
}

/// The turns of a line of the text.
fn turns(text: &[char], range: Range<usize>, found: &mut Vec<Range<usize>>) {
    let offset = range.start;
    let line = &text[range];
    let Some(start) = turn_start(line) else { return };
    let with_hyphens = line[start] == '-';
    let is_edge = |k: usize| {
        if with_hyphens {
            line[k] == '-' && is_space(line[k - 1]) && space(text.get(offset + k + 1))
        } else {
            is_dash(line[k])
        }
    };
    let mut speech = |from: usize, to: usize| {
        // `— Oui, répondit-elle.`: the speech ends with the comma before the verb. The verbs of every language, because
        // the one of the document follows the spell checker, which is easily left on another; they are not words that
        // turn up in a speech after a comma.
        let part = &line[..to];
        let is_attribution = |&comma: &usize| {
            let verb = || (comma + 1..to).find(|&k| !is_space(part[k])).filter(|&k| k > comma + 1);
            let all = || Language::ALL.into_iter().flat_map(|language| verbs(language).iter().copied());
            part[comma] == ',' && verb().is_some_and(|k| verb_at(part, k, all()).is_some())
        };
        let mut to = (from..to).find(is_attribution).map_or(to, |comma| comma + 1);
        while to > from && is_space(line[to - 1]) {
            to -= 1;
        }
        if to > from {
            found.push(offset + from..offset + to);
        }
    };

    let mut segment = Some(start);
    let mut k = start + 1;
    while k < line.len() {
        if is_edge(k) {
            match segment {
                // After a word without a space, the dash is of a speech that breaks off (`Ehm— no`).
                Some(from) if is_space(line[k - 1]) => {
                    speech(from, k);
                    segment = None;
                }
                Some(_) => {}
                // The aside ends: the speech goes on from the next word.
                None => {
                    let word = |&k: &usize| line[k].is_alphanumeric() || "¿¡«“\"'‘„»".contains(line[k]);
                    let Some(resume) = (k + 1..line.len()).find(word) else { return };
                    segment = Some(resume);
                    k = resume;
                    continue;
                }
            }
        }
        k += 1;
    }
    if let Some(from) = segment {
        speech(from, line.len());
    }
}

/// `Poi disse: Vieni subito.`: a speech with no marks, after a verb and a colon, up to the end of the line or to a dash.
fn after_verbs(text: &[char], language: Language, found: &mut Vec<Range<usize>>) {
    let after_spaces = |from: usize| (from..text.len()).find(|&k| !is_space(text[k]));
    let mut i = 0;
    while i < text.len() {
        let speech = Some(i)
            .filter(|&i| i == 0 || !is_word(text.get(i - 1)))
            .and_then(|i| verb_at(text, i, verbs(language).iter().copied()))
            .and_then(after_spaces)
            .filter(|&colon| text[colon] == ':')
            .and_then(|colon| after_spaces(colon + 1))
            .filter(|&from| text[from].is_alphanumeric());
        let Some(from) = speech else {
            i += 1;
            continue;
        };
        let line_end = (from..text.len()).find(|&k| text[k] == '\n').unwrap_or(text.len());
        let ends = |&k: &usize| {
            let before_a_dash = || {
                let dash = after_spaces(k + 1).filter(|&dash| dash > k + 1);
                dash.is_some_and(|dash| matches!(text[dash], '-' | '—' | '–') && space(text.get(dash + 1)))
            };
            matches!(text[k], '.' | '!' | '?' | '…') && (k + 1 == line_end || before_a_dash())
        };
        match (from + 1..line_end).find(ends) {
            Some(end) => {
                found.push(from..end + 1);
                i = end + 1;
            }
            // Nothing ends a speech from here to the end of the line.
            None => i = line_end,
        }
    }
}

/// The dialogue in the text of a paragraph, where each line break is a `\n`: ranges of UTF-16 units, in order and apart
/// from each other. Without a language, a speech with no marks is not found.
pub fn in_text(text: &str, language: Option<Language>) -> Vec<Range<usize>> {
    let text = Units::new(text);
    let mut found = Vec::new();
    quotes(&text.chars, language, &mut found);
    let mut offset = 0;
    for line in text.chars.split(|&c| c == '\n') {
        turns(&text.chars, offset..offset + line.len(), &mut found);
        offset += line.len() + 1;
    }
    if let Some(language) = language {
        after_verbs(&text.chars, language, &mut found);
    }

    found.sort_by_key(|range| (range.start, range.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(found.len());
    for range in found {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    merged.into_iter().map(|range| text.at(range.start)..text.at(range.end)).collect()
}

/// The dialogue of a block of text, as positions from the start of its content. Code has none.
pub fn in_block(block: &Node, language: Option<Language>) -> Vec<Range<usize>> {
    if block.def().code {
        return Vec::new();
    }
    in_text(&block_text(block), language)
}

/// The dialogue of a document, as positions.
pub fn in_document(doc: &Node, language: Option<Language>) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    doc.descendants(|node, pos| {
        if node.is_textblock() {
            found.extend(in_block(node, language).into_iter().map(|r| pos + 1 + r.start..pos + 1 + r.end));
        }
        !node.is_textblock()
    });
    found
}
