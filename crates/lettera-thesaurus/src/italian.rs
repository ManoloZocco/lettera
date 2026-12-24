//! Italian: synonyms from the Wiktionary (it.syn) and from LibreOffice's MyThes
//! thesaurus (it-mythes.syn, a separate file for its GPL licence), forms from
//! Morph-it! and the Wiktionary's inflected-form pages (it.morph).
//!
//! Morph-it! tags read "VER:ind+impf+1+p" (verb, indicative imperfect, first
//! plural), "NOUN-F:p" (feminine noun, plural), "ADJ:sup+f+p" (superlative
//! adjective, feminine plural); a verb tag may end with an attached pronoun
//! ("VER:inf+pres+lo" is "dirlo"). Generating a synonym in the word's form is
//! asking for the synonym's form with the same tag.

use std::collections::HashSet;
use std::path::Path;

use super::table::Lines;
use super::{normalize, parse_groups, Entry, Form, Group, Item, RawGroup};

/// Words before a noun or an adjective, not before a verb.
const DETERMINERS: &[&str] = &[
    "il", "lo", "la", "i", "gli", "le", "l'", "un", "uno", "una", "un'", "del", "dello", "della", "dei", "degli",
    "delle", "dell'", "al", "allo", "alla", "ai", "agli", "alle", "all'", "dal", "dallo", "dalla", "dai", "dagli",
    "dalle", "dall'", "nel", "nello", "nella", "nei", "negli", "nelle", "nell'", "sul", "sullo", "sulla", "sui",
    "sugli", "sulle", "sull'", "col", "coi", "questo", "questa", "questi", "queste", "quel", "quello", "quella",
    "quei", "quegli", "quelle", "mio", "mia", "miei", "mie", "tuo", "tua", "tuoi", "tue", "suo", "sua", "suoi", "sue",
    "nostro", "nostra", "nostri", "nostre", "vostro", "vostra", "vostri", "vostre", "ogni", "qualche", "molto",
    "molta", "molti", "molte", "poco", "poca", "pochi", "poche", "tanto", "tanta", "tanti", "tante",
];
/// Words before a verb.
const VERB_CUES: &[&str] = &[
    "io", "tu", "lui", "lei", "noi", "voi", "essi", "esse", "egli", "ella", "mi", "ti", "si", "ci", "vi", "ne", "non",
    "che", "chi",
];
/// A phrase starting with one of these ("a pezzi", "fuori moda") does not
/// agree with anything, so it fits whatever form the word had.
const INVARIANT_HEADS: &[&str] = &[
    "a", "ad", "in", "di", "da", "con", "per", "su", "senza", "fuori", "sotto", "sopra", "alla", "al", "all'", "d'",
    "come",
];
/// "ben fatto", "molto bello": the adverb stays, the adjective agrees.
const ADVERB_HEADS: &[&str] = &[
    "ben", "bene", "mal", "male", "molto", "poco", "più", "meno", "assai", "troppo",
];

pub struct Italian {
    synonyms: Lines,
    /// The MyThes thesaurus; absent only from a resources folder built
    /// without it (as before 0.2.66).
    mythes: Option<Lines>,
    morph: Morphology,
}

impl Italian {
    pub fn load(dir: &Path) -> Result<Self, String> {
        let (_, synonyms) = Lines::load(&dir.join("it.syn"), "syn", "it", 0)?;
        let mythes_path = dir.join("it-mythes.syn");
        let mythes = if mythes_path.is_file() {
            Some(Lines::load(&mythes_path, "syn", "it", 0)?.1)
        } else {
            None
        };
        let morph = Morphology::load(&dir.join("it.morph"))?;
        Ok(Italian {
            synonyms,
            mythes,
            morph,
        })
    }

    fn has_entry(&self, key: &str) -> bool {
        self.synonyms.get(key).is_some() || self.mythes.as_ref().is_some_and(|m| m.get(key).is_some())
    }

    /// The groups of `key`: the Wiktionary's, then MyThes' with the words the
    /// Wiktionary already gave left out.
    fn groups(&self, key: &str) -> Vec<RawGroup<'_>> {
        let mut groups = self.synonyms.get(key).map(parse_groups).unwrap_or_default();
        if let Some(extra) = self.mythes.as_ref().and_then(|m| m.get(key)) {
            let seen: HashSet<&str> = groups.iter().flat_map(|g| g.words.iter().copied()).collect();
            for mut g in parse_groups(extra) {
                g.words.retain(|w| !seen.contains(w));
                if !g.words.is_empty() {
                    groups.push(g);
                }
            }
        }
        groups
    }

    pub fn lookup(&self, word: &str, before: Option<&str>, adapt: bool) -> Vec<Entry> {
        let word = strip_elision(&normalize(word));
        let preferred = before.and_then(|b| {
            if DETERMINERS.contains(&b) {
                Some(['n', 'a'])
            } else if VERB_CUES.contains(&b) {
                Some(['v', 'v'])
            } else {
                None
            }
        });

        let mut candidates = self.candidates(&word);
        candidates.sort_by_key(|c| {
            let fits = preferred.is_some_and(|p| self.candidate_pos(c).iter().any(|x| p.contains(x)));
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

    /// The lemmas `word` can be, each with the tags that lead to it.
    fn candidates(&self, word: &str) -> Vec<Candidate> {
        let mut by_lemma: Vec<(String, Vec<String>)> = Vec::new();
        for (lemma, tag) in self.morph.analyze(word) {
            if pos_of(tag).is_none() {
                continue;
            }
            match by_lemma.iter_mut().find(|(l, _)| l == lemma) {
                Some((_, tags)) => tags.push(tag.to_string()),
                None => by_lemma.push((lemma.to_string(), vec![tag.to_string()])),
            }
        }
        if by_lemma.is_empty() {
            if let Some(c) = self.superlative(word) {
                by_lemma.push(c);
            }
        }
        // The word itself, when it has an entry: a lemma, a phrase, or an
        // inflected form the Wiktionary lists synonyms for (already inflected).
        if !by_lemma.iter().any(|(l, _)| l == word) && self.has_entry(word) {
            by_lemma.insert(0, (word.to_string(), Vec::new()));
        }
        by_lemma
            .into_iter()
            .filter(|(lemma, _)| self.has_entry(lemma))
            .map(|(lemma, tags)| Candidate {
                identity: lemma == word,
                lemma,
                tags,
            })
            .collect()
    }

    /// "felicissime" when Morph-it! lacks it: felice, feminine plural superlative.
    fn superlative(&self, word: &str) -> Option<(String, Vec<String>)> {
        let ending = word
            .strip_suffix("issimo")
            .map(|s| (s, "m+s"))
            .or_else(|| word.strip_suffix("issima").map(|s| (s, "f+s")))
            .or_else(|| word.strip_suffix("issimi").map(|s| (s, "m+p")))
            .or_else(|| word.strip_suffix("issime").map(|s| (s, "f+p")))?;
        let (stem, gn) = ending;
        let plain = stem.strip_suffix('h').unwrap_or(stem); // bianchissimo → bianco
        [format!("{stem}o"), format!("{stem}e"), format!("{plain}o")]
            .into_iter()
            .find(|l| self.morph.forms_of(l).any(|(_, t)| t.starts_with("ADJ:")))
            .map(|l| (l, vec![format!("ADJ:sup+{gn}")]))
    }

    fn candidate_pos(&self, c: &Candidate) -> Vec<char> {
        if c.tags.is_empty() {
            self.groups(&c.lemma).iter().map(|g| g.pos).collect()
        } else {
            c.tags.iter().filter_map(|t| pos_of(t)).collect()
        }
    }

    fn group(&self, c: &Candidate, g: RawGroup<'_>, adapt: bool) -> Option<Group> {
        // The tag the synonyms must take; None when the word is in its base
        // form already (it is its own lemma) and they can go in as they are.
        let tag: Option<&str> = if c.identity || c.tags.is_empty() {
            None
        } else {
            let matching = c.tags.iter().find(|t| pos_of(t) == Some(g.pos));
            match (matching, g.pos) {
                (Some(t), _) => Some(t.as_str()),
                (None, '-' | 'o') => c.tags.first().map(String::as_str),
                // "parlavano" is a verb: the senses of the noun "parlare"
                // ("parlata", "lingua") do not apply.
                (None, _) => return None,
            }
        };
        let gender = if g.pos == 'n' {
            tag.or_else(|| c.tags.iter().find(|t| t.starts_with("NOUN")).map(String::as_str))
                .and_then(noun_gender)
                .or_else(|| c.identity.then(|| self.morph.noun_gender(&c.lemma)).flatten())
        } else {
            None
        };

        let mut seen = HashSet::new();
        let items: Vec<Item> = g
            .words
            .iter()
            .filter_map(|&word| {
                let (insert, form) = match tag {
                    None => (word.to_string(), Form::Unchanged),
                    Some(_) if !adapt => (word.to_string(), Form::Base),
                    Some(t) => self.inflect(word, t).unwrap_or_else(|| (word.to_string(), Form::Base)),
                };
                let gender_differs = gender.is_some_and(|q| {
                    self.morph
                        .noun_gender(word.split(' ').next().unwrap_or(word))
                        .is_some_and(|s| s != q)
                });
                seen.insert(insert.clone()).then(|| Item {
                    word: word.to_string(),
                    insert,
                    form,
                    broader: false,
                    gender_differs,
                })
            })
            .collect();
        (!items.is_empty()).then(|| Group {
            pos: g.pos.to_string(),
            labels: g.labels.iter().map(|l| (*l).to_string()).collect(),
            items,
        })
    }

    /// `synonym` with the tag `tag`, if the data has that form.
    fn inflect(&self, synonym: &str, tag: &str) -> Option<(String, Form)> {
        let words: Vec<&str> = synonym.split(' ').collect();
        let feats = features(tag);
        let adapted = |s: String| {
            let form = if s == synonym { Form::Unchanged } else { Form::Adapted };
            Some((s, form))
        };
        match pos_of(tag)? {
            'v' => {
                // "fare la spia" → "facevamo la spia": the verb leads the phrase.
                let (verb, reflexive) = self.verb_lemma(words[0])?;
                let head = if reflexive {
                    // "occuparsi" → "ci occupavamo"; the other moods would
                    // need the pronoun attached and agreeing, which the data
                    // does not say how to do.
                    let parts: Vec<&str> = feats.split('+').collect();
                    if parts.len() != 4 || !matches!(parts[0], "ind" | "sub" | "cond") {
                        return None;
                    }
                    let pronoun = reflexive_pronoun(parts[2], parts[3])?;
                    format!(
                        "{pronoun} {}",
                        self.morph.generate(&verb, |t| is_verb(t) && features(t) == feats)?
                    )
                } else {
                    self.morph
                        .generate(&verb, |t| is_verb(t) && features(t) == feats)?
                        .to_string()
                };
                adapted(
                    std::iter::once(head.as_str())
                        .chain(words[1..].iter().copied())
                        .collect::<Vec<_>>()
                        .join(" "),
                )
            }
            'n' => {
                if words.len() > 1 {
                    return None;
                }
                let number = feats;
                adapted(
                    self.morph
                        .generate(synonym, |t| t.starts_with("NOUN") && features(t) == number)?
                        .to_string(),
                )
            }
            'a' => {
                if words.len() > 1 {
                    if INVARIANT_HEADS.contains(&words[0]) {
                        return Some((synonym.to_string(), Form::Unchanged));
                    }
                    if words.len() == 2 && ADVERB_HEADS.contains(&words[0]) {
                        // "ben fatte" for "bellissime": the adverb takes the
                        // place of the superlative, the adjective agrees.
                        let gn = feats.split_once('+').map(|(_, gn)| gn)?;
                        let (agreed, _) = self.inflect(words[1], &format!("ADJ:pos+{gn}"))?;
                        return adapted(format!("{} {agreed}", words[0]));
                    }
                    return None;
                }
                if let Some(form) = self.morph.generate(synonym, |t| t == tag) {
                    return adapted(form.to_string());
                }
                // "sfinito" is a participle in Morph-it!: "sfinite" is its
                // feminine plural. Superlatives have no such fallback.
                let gn: Vec<&str> = feats.strip_prefix("pos+")?.split('+').collect();
                let (gender, number) = (*gn.first()?, *gn.get(1)?);
                let verb = self
                    .morph
                    .analyze(synonym)
                    .find(|(_, t)| *t == "VER:part+past+s+m")
                    .map(|(l, _)| l.to_string())?;
                let want = format!("VER:part+past+{number}+{gender}");
                adapted(self.morph.generate(&verb, |t| t == want)?.to_string())
            }
            _ => Some((synonym.to_string(), Form::Unchanged)),
        }
    }

    /// The verb `head` conjugates, and whether it is reflexive ("occuparsi").
    fn verb_lemma(&self, head: &str) -> Option<(String, bool)> {
        if self.morph.forms_of(head).any(|(_, t)| is_verb(t)) {
            return Some((head.to_string(), false));
        }
        self.morph
            .analyze(head)
            .find(|(_, t)| is_verb(t) && features(t) == "inf+pres+si")
            .map(|(l, _)| (l.to_string(), true))
    }
}

struct Candidate {
    lemma: String,
    tags: Vec<String>,
    /// The word is this lemma itself: its synonyms need no adapting.
    identity: bool,
}

/// "l'amico" → "amico", "dell'anno" → "anno"; "po'" stays as it is.
fn strip_elision(word: &str) -> String {
    match word.rsplit_once('\'') {
        Some((prefix, rest)) if !rest.is_empty() && prefix.chars().count() <= 6 && !prefix.contains(' ') => {
            rest.to_string()
        }
        _ => word.to_string(),
    }
}

fn category(tag: &str) -> &str {
    tag.split([':', '-']).next().unwrap_or("")
}

fn is_verb(tag: &str) -> bool {
    matches!(category(tag), "VER" | "AUX" | "MOD" | "CAU" | "ASP")
}

fn pos_of(tag: &str) -> Option<char> {
    match category(tag) {
        "VER" | "AUX" | "MOD" | "CAU" | "ASP" => Some('v'),
        "NOUN" => Some('n'),
        "ADJ" => Some('a'),
        "ADV" => Some('r'),
        _ => None,
    }
}

/// "ind+impf+1+p" for "VER:ind+impf+1+p", "p" for "NOUN-F:p".
fn features(tag: &str) -> &str {
    tag.split_once(':').map(|(_, f)| f).unwrap_or("")
}

fn noun_gender(tag: &str) -> Option<char> {
    tag.strip_prefix("NOUN-")?
        .chars()
        .next()
        .filter(|g| matches!(g, 'M' | 'F'))
}

fn reflexive_pronoun(person: &str, number: &str) -> Option<&'static str> {
    Some(match (person, number) {
        ("1", "s") => "mi",
        ("2", "s") => "ti",
        ("1", "p") => "ci",
        ("2", "p") => "vi",
        ("3", _) => "si",
        _ => return None,
    })
}

// ── Morphology ────────────────────────────────────────────────────────────

/// The decoded forms take about 8 MB; a file that decodes to far more than
/// that (each form can repeat its lemma) is not the shipped one.
const MAX_FORM_TEXT: usize = 128 * 1024 * 1024;

struct LemmaRef {
    start: u32,
    len: u32,
    first: u32,
    count: u32,
}

struct FormRef {
    start: u32,
    len: u16,
    tag: u16,
    lemma: u32,
}

/// Every form of every lemma, decoded once from it.morph: by lemma (in the
/// file's order, the preferred form of each tag first) and by form.
pub(crate) struct Morphology {
    tags: Vec<String>,
    lemma_text: String,
    lemmas: Vec<LemmaRef>,
    form_text: String,
    forms: Vec<FormRef>,
    by_form: Vec<u32>,
}

impl Morphology {
    fn load(path: &Path) -> Result<Self, String> {
        let (preamble, lines) = Lines::load(path, "morph", "it", 1)?;
        let bad = |what: &str| format!("it.morph: {what}");
        let tags: Vec<String> = preamble[0]
            .strip_prefix("T\t")
            .ok_or_else(|| bad("no tag table"))?
            .split('\t')
            .map(String::from)
            .collect();
        if tags.len() > u16::MAX as usize {
            return Err(bad("too many tags"));
        }

        let mut lemma_text = String::new();
        let mut form_text = String::new();
        let mut lemmas = Vec::with_capacity(lines.len());
        let mut forms = Vec::new();
        for i in 0..lines.len() {
            let (lemma, encoded) = lines.line(i).split_once('\t').ok_or_else(|| bad("malformed line"))?;
            let lemma_chars: Vec<usize> = lemma.char_indices().map(|(i, _)| i).collect();
            let first = forms.len() as u32;
            for token in encoded.split(' ') {
                let mut p = token.splitn(3, '.');
                let tag = p.next().and_then(|t| u16::from_str_radix(t, 36).ok());
                let cut = p.next().and_then(|c| usize::from_str_radix(c, 36).ok());
                let (Some(tag), Some(cut), Some(suffix)) = (tag, cut, p.next()) else {
                    return Err(bad("malformed form"));
                };
                if tag as usize >= tags.len() || cut > lemma_chars.len() {
                    return Err(bad("form out of range"));
                }
                let keep = lemma_chars.get(lemma_chars.len() - cut).copied().unwrap_or(lemma.len());
                let start = form_text.len();
                form_text.push_str(&lemma[..keep]);
                form_text.push_str(suffix);
                if form_text.len() > MAX_FORM_TEXT {
                    return Err(bad("too large"));
                }
                let len = u16::try_from(form_text.len() - start).map_err(|_| bad("form too long"))?;
                forms.push(FormRef {
                    start: start as u32,
                    len,
                    tag,
                    lemma: lemmas.len() as u32,
                });
            }
            lemmas.push(LemmaRef {
                start: lemma_text.len() as u32,
                len: lemma.len() as u32,
                first,
                count: forms.len() as u32 - first,
            });
            lemma_text.push_str(lemma);
        }
        if form_text.len() > u32::MAX as usize || forms.len() > u32::MAX as usize {
            return Err(bad("too large"));
        }
        drop(lines);
        lemma_text.shrink_to_fit();
        form_text.shrink_to_fit();
        forms.shrink_to_fit();
        let mut by_form: Vec<u32> = (0..forms.len() as u32).collect();
        let text_of = |f: &FormRef| &form_text[f.start as usize..f.start as usize + f.len as usize];
        by_form.sort_unstable_by(|&a, &b| text_of(&forms[a as usize]).cmp(text_of(&forms[b as usize])));
        Ok(Morphology {
            tags,
            lemma_text,
            lemmas,
            form_text,
            forms,
            by_form,
        })
    }

    fn form(&self, i: usize) -> &str {
        let f = &self.forms[i];
        &self.form_text[f.start as usize..f.start as usize + f.len as usize]
    }

    fn lemma(&self, i: usize) -> &str {
        let l = &self.lemmas[i];
        &self.lemma_text[l.start as usize..(l.start + l.len) as usize]
    }

    /// The (lemma, tag) readings of `form`.
    fn analyze<'a>(&'a self, form: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        let start = self.by_form.partition_point(|&i| self.form(i as usize) < form);
        self.by_form[start..]
            .iter()
            .take_while(move |&&i| self.form(i as usize) == form)
            .map(move |&i| {
                let f = &self.forms[i as usize];
                (self.lemma(f.lemma as usize), self.tags[f.tag as usize].as_str())
            })
    }

    /// The (form, tag) pairs of `lemma`, the preferred form of each tag first.
    fn forms_of<'a>(&'a self, lemma: &str) -> impl Iterator<Item = (&'a str, &'a str)> + 'a {
        let i = self
            .lemmas
            .partition_point(|l| &self.lemma_text[l.start as usize..(l.start + l.len) as usize] < lemma);
        let range = match self.lemmas.get(i) {
            Some(l) if self.lemma(i) == lemma => l.first as usize..(l.first + l.count) as usize,
            _ => 0..0,
        };
        range.map(move |j| (self.form(j), self.tags[self.forms[j].tag as usize].as_str()))
    }

    fn generate<'a>(&'a self, lemma: &str, wanted: impl Fn(&str) -> bool) -> Option<&'a str> {
        self.forms_of(lemma).find(|(_, t)| wanted(t)).map(|(f, _)| f)
    }

    fn noun_gender(&self, lemma: &str) -> Option<char> {
        self.forms_of(lemma)
            .find(|(_, t)| t.starts_with("NOUN"))
            .and_then(|(_, t)| noun_gender(t))
    }

    #[cfg(test)]
    fn tag_count(&self) -> usize {
        self.tags.len()
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::{lookup_in, test_dir};
    use super::*;

    fn lookup(word: &str) -> Vec<Entry> {
        lookup_in(&test_dir(), word, "it", None, true).unwrap().entries
    }

    fn lookup_after(before: &str, word: &str) -> Vec<Entry> {
        lookup_in(&test_dir(), word, "it", Some(before), true).unwrap().entries
    }

    /// Every (insert, form) of the first entry.
    fn inserts(entries: &[Entry]) -> Vec<(String, Form)> {
        entries[0]
            .groups
            .iter()
            .flat_map(|g| g.items.iter().map(|i| (i.insert.clone(), i.form)))
            .collect()
    }

    fn has(entries: &[Entry], insert: &str) -> bool {
        entries
            .iter()
            .flat_map(|e| &e.groups)
            .flat_map(|g| &g.items)
            .any(|i| i.insert == insert)
    }

    #[test]
    fn morphology_reads_forms_both_ways() {
        let m = Morphology::load(&test_dir().join("it.morph")).unwrap();
        assert!(m.tag_count() > 600);
        assert!(m
            .analyze("cantavamo")
            .any(|(l, t)| l == "cantare" && t == "VER:ind+impf+1+p"));
        assert_eq!(m.generate("cantare", |t| t == "VER:ind+impf+1+p"), Some("cantavamo"));
        // The frequent variant comes first.
        assert_eq!(
            m.generate("affermare", |t| t == "VER:ind+past+3+p"),
            Some("affermarono")
        );
        assert_eq!(m.noun_gender("casa"), Some('F'));
        assert_eq!(m.analyze("xyzzy").count(), 0);
    }

    #[test]
    fn thirty_common_words_have_synonyms() {
        let words = [
            "cantavamo",
            "bellissime",
            "case",
            "stanche",
            "lavorando",
            "dissero",
            "andrò",
            "migliori",
            "uomini",
            "città",
            "grande",
            "felici",
            "triste",
            "parlavano",
            "veloce",
            "difficile",
            "importanti",
            "cercavo",
            "pensiamo",
            "amica",
            "paura",
            "gioia",
            "vecchie",
            "nuovo",
            "piano",
            "calcio",
            "pesca",
            "riso",
            "campagna",
            "tempo",
        ];
        let missing: Vec<&str> = words.iter().copied().filter(|w| lookup(w).is_empty()).collect();
        assert!(missing.is_empty(), "no synonyms for {missing:?}");
    }

    #[test]
    fn brings_inflected_forms_to_their_lemma() {
        assert_eq!(lookup("cantavamo")[0].lemma, "cantare");
        assert_eq!(lookup("bellissime")[0].lemma, "bello");
        assert_eq!(lookup("case")[0].lemma, "casa");
        assert_eq!(lookup("L’amico")[0].lemma, "amico");
    }

    #[test]
    fn adapts_synonyms_to_the_form_of_the_word() {
        let e = lookup("cantavamo");
        assert!(has(&e, "canticchiavamo"));
        assert!(has(&e, "facevamo la spia"), "the verb of a phrase is conjugated");
        assert!(has(&lookup("case"), "abitazioni"));
        assert!(has(&lookup("stanche"), "esauste"));
        assert!(has(&lookup("stanche"), "sfinite"), "participles agree as adjectives");
        assert!(has(&lookup("dissero"), "affermarono"));
        assert!(has(&lookup("cercavo"), "frugavo"));
        assert!(has(&lookup("bellissime"), "attraentissime"));
        assert!(
            has(&lookup("bellissime"), "ben fatte"),
            "the adjective after an adverb agrees"
        );
        assert!(!has(&lookup("bellissime"), "ben fatto"));
    }

    #[test]
    fn reflexive_synonyms_take_their_pronoun() {
        let e = lookup("lavoravamo");
        assert!(has(&e, "ci occupavamo"), "{:?}", inserts(&e));
    }

    #[test]
    fn says_when_a_synonym_keeps_its_base_form() {
        // "a pezzi" agrees with nothing; a multi-word noun cannot be adapted.
        let e = lookup("stanche");
        let all = inserts(&e);
        assert!(all.contains(&("a pezzi".to_string(), Form::Unchanged)));
        assert!(all.iter().any(|(_, f)| *f == Form::Adapted));
        // Whatever cannot be adapted keeps the synonym exactly as listed.
        let items: Vec<&Item> = e.iter().flat_map(|e| &e.groups).flat_map(|g| &g.items).collect();
        assert!(items
            .iter()
            .filter(|i| i.form == Form::Base)
            .all(|i| i.insert == i.word));
        let plain = lookup_in(&test_dir(), "cantavamo", "it", None, false).unwrap().entries;
        assert!(
            inserts(&plain).iter().all(|(_, f)| *f == Form::Base),
            "nothing adapted when asked not to"
        );
    }

    #[test]
    fn base_forms_need_no_adapting() {
        let e = lookup("felice");
        assert!(inserts(&e).iter().all(|(_, f)| *f == Form::Unchanged));
        assert!(has(&e, "contento"));
    }

    #[test]
    fn keeps_the_part_of_speech_of_the_word() {
        // "parlavano" is a verb: the noun senses ("parlata") do not apply.
        let e = lookup("parlavano");
        assert!(!has(&e, "parlata"));
        assert!(has(&e, "chiacchieravano"));
    }

    #[test]
    fn flags_nouns_of_the_other_gender() {
        let e = lookup("case");
        let edifici = e
            .iter()
            .flat_map(|e| &e.groups)
            .flat_map(|g| &g.items)
            .find(|i| i.insert == "edifici");
        assert!(edifici.is_some_and(|i| i.gender_differs));
        let abitazioni = e
            .iter()
            .flat_map(|e| &e.groups)
            .flat_map(|g| &g.items)
            .find(|i| i.insert == "abitazioni");
        assert!(abitazioni.is_some_and(|i| !i.gender_differs));
    }

    #[test]
    fn context_orders_ambiguous_words() {
        assert_eq!(lookup_after("il", "calcio")[0].lemma, "calcio");
        assert_eq!(lookup_after("io", "calcio")[0].lemma, "calciare");
        assert_eq!(lookup("riso")[0].lemma, "riso", "the word itself first without context");
    }

    #[test]
    fn a_noun_does_not_get_the_synonyms_of_a_verb_form() {
        // The «suono» page lists, without the usual markup, the synonyms of
        // "(io) suono": they belong to suonare, not to the noun.
        let e = lookup("suoni");
        assert!(has(&e, "squilli"));
        for verb in ["batto", "strimpello", "percuoto"] {
            assert!(!e.iter().flat_map(|e| &e.groups).flat_map(|g| &g.items).any(|i| i.word == verb), "{verb}");
        }
        assert!(e[0].groups.iter().all(|g| !g.labels.iter().any(|l| l == "sostantivo")));
    }

    #[test]
    fn unknown_words_have_no_entries() {
        assert!(lookup("zzxqw").is_empty());
    }
}
