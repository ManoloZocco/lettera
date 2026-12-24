//! English: Open English WordNet senses (en.syn) and its exception lists of
//! irregular forms (en.morph).
//!
//! A word is brought to its lemma the way WordNet's own "morphy" does it:
//! irregular forms from the exception lists, then the regular endings,
//! keeping only the lemmas the thesaurus has a sense for. Synonyms are put
//! back in the word's form with the regular spelling rules, or with an
//! irregular form when the exception lists give exactly one.

use std::collections::HashMap;
use std::path::Path;

use super::table::Lines;
use super::{normalize, parse_groups, Entry, Form, Group, Item, RawGroup};

const DETERMINERS: &[&str] = &[
    "the", "a", "an", "this", "that", "these", "those", "my", "your", "his", "her", "its", "our", "their", "some",
    "any", "each", "every", "no", "many", "much", "few", "several",
];
const VERB_CUES: &[&str] = &[
    "to", "i", "you", "we", "they", "he", "she", "it", "will", "would", "can", "could", "shall", "should", "may",
    "might", "must", "not", "don't", "doesn't", "didn't", "won't", "do", "does", "did",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Inflection {
    Plural,
    Third,
    Past,
    Ing,
    Comparative,
    Superlative,
}

pub struct English {
    synonyms: Lines,
    /// Irregular form → its (lemma, pos).
    lemmas_of: HashMap<String, Vec<(String, char)>>,
    /// (lemma, pos) → its irregular forms.
    irregular: HashMap<(String, char), Vec<String>>,
}

impl English {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let (_, synonyms) = Lines::load(&dir.join("en.syn"), "syn", "en", 0)?;
        let (_, exceptions) = Lines::load(&dir.join("en.morph"), "morph", "en", 0)?;
        let mut lemmas_of: HashMap<String, Vec<(String, char)>> = HashMap::new();
        let mut irregular: HashMap<(String, char), Vec<String>> = HashMap::new();
        for i in 0..exceptions.len() {
            let mut f = exceptions.line(i).split('\t');
            let (Some(form), Some(lemma), Some(pos)) = (f.next(), f.next(), f.next().and_then(|p| p.chars().next()))
            else {
                return Err("en.morph: malformed line".to_string());
            };
            lemmas_of
                .entry(form.to_string())
                .or_default()
                .push((lemma.to_string(), pos));
            irregular
                .entry((lemma.to_string(), pos))
                .or_default()
                .push(form.to_string());
        }
        Ok(English {
            synonyms,
            lemmas_of,
            irregular,
        })
    }

    fn groups(&self, key: &str) -> Vec<RawGroup<'_>> {
        self.synonyms.get(key).map(parse_groups).unwrap_or_default()
    }

    pub fn lookup(&self, word: &str, before: Option<&str>, adapt: bool) -> Vec<Entry> {
        let word = normalize(word);
        let preferred: Option<&[char]> = before.and_then(|b| {
            if DETERMINERS.contains(&b) {
                Some(&['n', 'a'][..])
            } else if VERB_CUES.contains(&b) {
                Some(&['v'][..])
            } else {
                None
            }
        });

        let mut candidates = self.candidates(&word);
        candidates.sort_by_key(|c| {
            let fits = preferred.is_some_and(|p| c.readings.iter().any(|(pos, _)| p.contains(pos)));
            (!fits, !c.identity)
        });

        candidates
            .into_iter()
            .filter_map(|c| {
                let mut groups: Vec<Group> = self
                    .groups(&c.lemma)
                    .into_iter()
                    .filter_map(|g| self.group(&c, g, adapt))
                    .collect();
                if let Some(p) = preferred {
                    groups.sort_by_key(|g| !g.pos.chars().next().is_some_and(|x| p.contains(&x)));
                }
                (!groups.is_empty()).then_some(Entry { lemma: c.lemma, groups })
            })
            .collect()
    }

    fn candidates(&self, word: &str) -> Vec<Candidate> {
        let mut out: Vec<Candidate> = Vec::new();
        let mut add = |lemma: String, pos: char, inflection: Option<Inflection>| match out
            .iter_mut()
            .find(|c| c.lemma == lemma)
        {
            Some(c) => {
                if !c.readings.contains(&(pos, inflection)) {
                    c.readings.push((pos, inflection));
                }
            }
            None => out.push(Candidate {
                identity: inflection.is_none(),
                lemma,
                readings: vec![(pos, inflection)],
            }),
        };
        for pos in ['n', 'v', 'a', 'r'] {
            for (lemma, inflection) in self.bases(word, pos) {
                if self.groups(&lemma).iter().any(|g| g.pos == pos) {
                    add(lemma, pos, inflection);
                }
            }
        }
        // A phrase ("give up") is only ever looked up as it is.
        if out.is_empty() && self.synonyms.get(word).is_some() {
            out.push(Candidate {
                identity: true,
                lemma: word.to_string(),
                readings: Vec::new(),
            });
        }
        out
    }

    /// What `word` can be the inflection of, as a `pos`.
    fn bases(&self, word: &str, pos: char) -> Vec<(String, Option<Inflection>)> {
        let mut out = vec![(word.to_string(), None)];
        for (lemma, p) in self.lemmas_of.get(word).into_iter().flatten() {
            if *p == pos {
                let inflection = match pos {
                    'n' => Inflection::Plural,
                    'v' if word.ends_with("ing") => Inflection::Ing,
                    'v' => Inflection::Past,
                    _ if word.ends_with("st") => Inflection::Superlative,
                    _ => Inflection::Comparative,
                };
                out.push((lemma.clone(), Some(inflection)));
            }
        }
        let rules: &[(&str, &str, Inflection)] = match pos {
            'n' => &[
                ("s", "", Inflection::Plural),
                ("ses", "s", Inflection::Plural),
                ("xes", "x", Inflection::Plural),
                ("zes", "z", Inflection::Plural),
                ("ches", "ch", Inflection::Plural),
                ("shes", "sh", Inflection::Plural),
                ("men", "man", Inflection::Plural),
                ("ies", "y", Inflection::Plural),
            ],
            'v' => &[
                ("s", "", Inflection::Third),
                ("ies", "y", Inflection::Third),
                ("es", "e", Inflection::Third),
                ("es", "", Inflection::Third),
                ("ed", "e", Inflection::Past),
                ("ed", "", Inflection::Past),
                ("ied", "y", Inflection::Past),
                ("ing", "e", Inflection::Ing),
                ("ing", "", Inflection::Ing),
            ],
            'a' => &[
                ("er", "", Inflection::Comparative),
                ("est", "", Inflection::Superlative),
                ("er", "e", Inflection::Comparative),
                ("est", "e", Inflection::Superlative),
                ("ier", "y", Inflection::Comparative),
                ("iest", "y", Inflection::Superlative),
            ],
            _ => &[],
        };
        for (suffix, replacement, inflection) in rules {
            if let Some(stem) = word.strip_suffix(suffix).filter(|s| s.len() >= 2) {
                out.push((format!("{stem}{replacement}"), Some(*inflection)));
                // "running" → "runn" → "run", "bigger" → "big". By characters:
                // two equal bytes at the end can belong to one character ("俿").
                let mut last = stem.chars().rev();
                if let (true, Some(a), Some(b)) = (replacement.is_empty(), last.next(), last.next()) {
                    if a == b && stem.chars().count() >= 3 {
                        out.push((stem[..stem.len() - a.len_utf8()].to_string(), Some(*inflection)));
                    }
                }
            }
        }
        out
    }

    fn group(&self, c: &Candidate, g: RawGroup<'_>, adapt: bool) -> Option<Group> {
        let inflection = if c.identity {
            None
        } else {
            Some(c.readings.iter().find(|(pos, _)| *pos == g.pos)?.1?)
        };
        let mut seen = std::collections::HashSet::new();
        let items: Vec<Item> = g
            .words
            .iter()
            .filter_map(|&raw| {
                let (word, broader) = match raw.strip_prefix('^') {
                    Some(w) => (w, true),
                    None => (raw, false),
                };
                let (insert, form) = match inflection {
                    None => (word.to_string(), Form::Unchanged),
                    Some(_) if !adapt => (word.to_string(), Form::Base),
                    Some(i) => match self.inflect(word, g.pos, i) {
                        Some(s) if s == word => (s, Form::Unchanged),
                        Some(s) => (s, Form::Adapted),
                        None => (word.to_string(), Form::Base),
                    },
                };
                seen.insert(insert.clone()).then(|| Item {
                    word: word.to_string(),
                    insert,
                    form,
                    broader,
                    gender_differs: false,
                })
            })
            .collect();
        (!items.is_empty()).then(|| Group {
            pos: g.pos.to_string(),
            labels: g.labels.iter().map(|l| (*l).to_string()).collect(),
            items,
        })
    }

    fn inflect(&self, synonym: &str, pos: char, inflection: Inflection) -> Option<String> {
        let words: Vec<&str> = synonym.split(' ').collect();
        // Nouns inflect their last word ("black eyes"), verbs their first
        // ("gave up"); adjectives of several words take "more"/"most".
        let (index, word) = match pos {
            'n' => (words.len() - 1, *words.last()?),
            'v' => (0, words[0]),
            'a' if words.len() > 1 => {
                return match inflection {
                    Inflection::Comparative => Some(format!("more {synonym}")),
                    Inflection::Superlative => Some(format!("most {synonym}")),
                    _ => None,
                }
            }
            'a' => (0, words[0]),
            _ => return None,
        };
        let irregular: Vec<&str> = self
            .irregular
            .get(&(word.to_string(), pos))
            .map(|v| v.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let form = match (pos, inflection) {
            ('n', Inflection::Plural) => irregular.first().map(|s| (*s).to_string()).unwrap_or_else(|| plural(word)),
            ('v', Inflection::Third) => match word {
                "be" => "is".to_string(),
                "have" => "has".to_string(),
                _ => third_person(word),
            },
            ('v', Inflection::Ing) => irregular
                .iter()
                .find(|f| f.ends_with("ing"))
                .map(|s| (*s).to_string())
                .unwrap_or_else(|| ing(word)),
            ('v', Inflection::Past) => {
                // Past and participle are told apart only by irregular verbs:
                // with two forms ("went", "gone") the right one is unknown.
                let pasts: Vec<&&str> = irregular
                    .iter()
                    .filter(|f| !f.ends_with("ing") && !f.ends_with('s'))
                    .collect();
                match (word, pasts.len()) {
                    ("be", _) => return None,
                    (_, 0) => past(word),
                    (_, 1) => (*pasts[0]).to_string(),
                    _ => return None,
                }
            }
            ('a', Inflection::Comparative) => irregular
                .iter()
                .find(|f| f.ends_with("er"))
                .map(|s| (*s).to_string())
                .unwrap_or_else(|| compare(word, "er", "more")),
            ('a', Inflection::Superlative) => irregular
                .iter()
                .find(|f| f.ends_with("st"))
                .map(|s| (*s).to_string())
                .unwrap_or_else(|| compare(word, "est", "most")),
            _ => return None,
        };
        let mut out: Vec<String> = words.iter().map(|w| (*w).to_string()).collect();
        out[index] = form;
        Some(out.join(" "))
    }
}

struct Candidate {
    lemma: String,
    /// (pos, inflection) pairs; no inflection means the word is the lemma.
    readings: Vec<(char, Option<Inflection>)>,
    identity: bool,
}

fn is_vowel(c: u8) -> bool {
    matches!(c, b'a' | b'e' | b'i' | b'o' | b'u')
}

fn syllables(word: &str) -> usize {
    let b = word.as_bytes();
    let mut count = 0;
    let mut previous = false;
    for &c in b {
        let v = is_vowel(c) || c == b'y';
        if v && !previous {
            count += 1;
        }
        previous = v;
    }
    if count > 1 && word.ends_with('e') && !word.ends_with("le") {
        count -= 1;
    }
    count.max(1)
}

/// "stop" → "stopp…", "run" → "runn…": one syllable ending consonant,
/// vowel, consonant (but not w, x or y).
fn doubles(word: &str) -> bool {
    let b = word.as_bytes();
    let n = b.len();
    n >= 3
        && syllables(word) == 1
        && !is_vowel(b[n - 1])
        && !matches!(b[n - 1], b'w' | b'x' | b'y')
        && is_vowel(b[n - 2])
        && !is_vowel(b[n - 3])
}

fn ends_consonant_y(word: &str) -> bool {
    let b = word.as_bytes();
    b.len() >= 2 && b[b.len() - 1] == b'y' && !is_vowel(b[b.len() - 2])
}

fn plural(word: &str) -> String {
    if ["s", "x", "z", "ch", "sh"].iter().any(|s| word.ends_with(s)) {
        format!("{word}es")
    } else if ends_consonant_y(word) {
        format!("{}ies", &word[..word.len() - 1])
    } else {
        format!("{word}s")
    }
}

fn third_person(word: &str) -> String {
    match word {
        "do" | "go" => format!("{word}es"),
        _ => plural(word),
    }
}

fn past(word: &str) -> String {
    if word.ends_with('e') {
        format!("{word}d")
    } else if ends_consonant_y(word) {
        format!("{}ied", &word[..word.len() - 1])
    } else if doubles(word) {
        format!("{word}{}ed", &word[word.len() - 1..])
    } else {
        format!("{word}ed")
    }
}

fn ing(word: &str) -> String {
    if let Some(stem) = word.strip_suffix("ie") {
        format!("{stem}ying")
    } else if word.ends_with('e') && !["ee", "ye", "oe"].iter().any(|s| word.ends_with(s)) && word.len() > 2 {
        format!("{}ing", &word[..word.len() - 1])
    } else if doubles(word) {
        format!("{word}{}ing", &word[word.len() - 1..])
    } else {
        format!("{word}ing")
    }
}

/// "glad" → "gladder", "happy" → "happier", "cheerful" → "more cheerful".
fn compare(word: &str, suffix: &str, adverb: &str) -> String {
    let s = syllables(word);
    if s == 1 || (s == 2 && ends_consonant_y(word)) {
        if ends_consonant_y(word) {
            format!("{}i{suffix}", &word[..word.len() - 1])
        } else if word.ends_with('e') {
            format!("{word}{}", &suffix[1..])
        } else if doubles(word) {
            format!("{word}{}{suffix}", &word[word.len() - 1..])
        } else {
            format!("{word}{suffix}")
        }
    } else {
        format!("{adverb} {word}")
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::{lookup_in, test_dir};
    use super::*;

    fn lookup(word: &str) -> Vec<Entry> {
        lookup_in(&test_dir(), word, "en", None, true).unwrap().entries
    }

    fn item<'a>(entries: &'a [Entry], insert: &str) -> Option<&'a Item> {
        entries
            .iter()
            .flat_map(|e| &e.groups)
            .flat_map(|g| &g.items)
            .find(|i| i.insert == insert)
    }

    #[test]
    fn spelling_rules() {
        assert_eq!(plural("box"), "boxes");
        assert_eq!(plural("city"), "cities");
        assert_eq!(plural("day"), "days");
        assert_eq!(past("stop"), "stopped");
        assert_eq!(past("hope"), "hoped");
        assert_eq!(past("carry"), "carried");
        assert_eq!(past("rain"), "rained");
        assert_eq!(ing("run"), "running");
        assert_eq!(ing("make"), "making");
        assert_eq!(ing("lie"), "lying");
        assert_eq!(ing("see"), "seeing");
        assert_eq!(compare("glad", "er", "more"), "gladder");
        assert_eq!(compare("happy", "est", "most"), "happiest");
        assert_eq!(compare("cheerful", "er", "more"), "more cheerful");
        assert_eq!(compare("large", "er", "more"), "larger");
    }

    #[test]
    fn brings_inflected_forms_to_their_lemma() {
        assert!(lookup("went").iter().any(|e| e.lemma == "go"));
        assert!(lookup("mice").iter().any(|e| e.lemma == "mouse"));
        assert!(lookup("running").iter().any(|e| e.lemma == "run"));
        assert!(lookup("happier").iter().any(|e| e.lemma == "happy"));
        assert!(lookup("houses").iter().any(|e| e.lemma == "house"));
    }

    #[test]
    fn adapts_synonyms_to_the_form_of_the_word() {
        let e = lookup("said");
        assert!(item(&e, "stated").is_some_and(|i| i.form == Form::Adapted));
        assert!(item(&e, "told").is_some(), "an irregular verb with one past form");
        let e = lookup("happier");
        assert!(item(&e, "gladder").is_some() || item(&e, "more felicitous").is_some());
        let e = lookup("houses");
        assert!(
            item(&e, "dwellings").is_some_and(|i| i.broader),
            "a broader term, adapted"
        );
    }

    #[test]
    fn base_forms_need_no_adapting() {
        let e = lookup("happy");
        assert!(e[0]
            .groups
            .iter()
            .flat_map(|g| &g.items)
            .all(|i| i.form == Form::Unchanged));
    }

    #[test]
    fn context_orders_ambiguous_words() {
        let noun = lookup_in(&test_dir(), "run", "en", Some("the"), true).unwrap().entries;
        assert_eq!(noun[0].groups[0].pos, "n");
        let verb = lookup_in(&test_dir(), "run", "en", Some("to"), true).unwrap().entries;
        assert_eq!(verb[0].groups[0].pos, "v");
    }

    #[test]
    fn common_words_have_synonyms() {
        for w in [
            "big",
            "say",
            "beautiful",
            "fast",
            "cold",
            "light",
            "bank",
            "think",
            "small",
            "important",
        ] {
            assert!(!lookup(w).is_empty(), "no synonyms for {w}");
        }
        assert!(lookup("zzxqw").is_empty());
    }

    #[test]
    fn non_latin_words_do_not_break_the_rules() {
        // U+4FFF ends in two equal bytes (E4 BF BF): cutting a byte would split it.
        for w in ["俿s", "俿ed", "俿ing", "俿er", "俿est", "ççs", "naïve", "café"] {
            assert!(lookup_in(&test_dir(), w, "en", None, true).is_ok(), "{w}");
        }
        assert!(lookup_in(&test_dir(), "俿s", "it", None, true).is_ok());
    }
}
