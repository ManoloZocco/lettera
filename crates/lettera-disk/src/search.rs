//! Finding a text in all the documents of a folder, on all the cores.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use grep_matcher::Matcher;
use grep_regex::{RegexMatcher, RegexMatcherBuilder};
use grep_searcher::{BinaryDetection, Searcher, SearcherBuilder, Sink, SinkMatch};
use ignore::{WalkBuilder, WalkState};

/// How to look.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Options {
    pub case_sensitive: bool,
    /// Not inside a longer word.
    pub whole_word: bool,
    /// The text is a regular expression.
    pub regex: bool,
}

/// A place where the text is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: String,
    /// The line in the file, from 1.
    pub line: u64,
    /// The text of the line around what was found, with an ellipsis where it is cut.
    pub before: String,
    pub found: String,
    pub after: String,
}

/// How much was found.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Totals {
    pub hits: u64,
    pub files: u64,
}

/// How many hits come together.
const BATCH: usize = 32;
/// How many characters of the line are given on each side.
const AROUND: usize = 20;

fn matcher(query: &str, options: Options) -> Result<RegexMatcher, String> {
    let pattern = if options.regex { query.to_owned() } else { escaped(query) };
    // Not a plain `\b`: a text that starts with a sign would want a letter before it.
    let pattern = if options.whole_word { format!(r"\b{{start-half}}(?:{pattern})\b{{end-half}}") } else { pattern };
    RegexMatcherBuilder::new()
        .case_insensitive(!options.case_sensitive)
        .build(&pattern)
        .map_err(|e| format!("Invalid regex: {e}"))
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if r".+*?()|[]{}^$\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// Looks for a text in the files of a folder that are `wanted`, and gives what it finds a few hits at a time,
/// from many threads and in no order, but those of a file one after the other. It ends early once `stop` is true.
pub fn search(
    root: &Path,
    query: &str,
    options: Options,
    wanted: impl Fn(&Path) -> bool + Sync,
    stop: &AtomicBool,
    found: impl Fn(Vec<Hit>) + Sync,
) -> Result<Totals, String> {
    if query.is_empty() {
        return Ok(Totals::default());
    }
    let matcher = matcher(query, options)?;
    let (hits, files) = (AtomicU64::new(0), AtomicU64::new(0));
    let walker = WalkBuilder::new(root)
        .standard_filters(true)
        .follow_links(false)
        .hidden(false)
        // The vault's own folder (src/lib/vault-sync.ts): version history and parked copies are .md files, but
        // not documents.
        .filter_entry(|entry| entry.file_name() != ".lettera")
        .build_parallel();
    walker.run(|| {
        let mut searcher =
            SearcherBuilder::new().binary_detection(BinaryDetection::quit(b'\x00')).line_number(true).build();
        let (matcher, wanted, found, hits, files) = (&matcher, &wanted, &found, &hits, &files);
        Box::new(move |entry| {
            if stop.load(Ordering::Relaxed) {
                return WalkState::Quit;
            }
            let Ok(entry) = entry else { return WalkState::Continue };
            // The entry's own type, not its target's: a link to a file is not followed, as it may lead out of the
            // folder. The walker already knows it, so this costs no stat either.
            if !entry.file_type().is_some_and(|kind| kind.is_file()) || !wanted(entry.path()) {
                return WalkState::Continue;
            }
            let path = entry.path().to_string_lossy().into_owned();
            let mut lines = Lines { matcher, path, batch: Vec::new(), count: 0, found, stop };
            // A file that cannot be read has nothing to give.
            let _ = searcher.search_path(matcher, entry.path(), &mut lines);
            if lines.count > 0 {
                hits.fetch_add(lines.count, Ordering::Relaxed);
                files.fetch_add(1, Ordering::Relaxed);
            }
            if !lines.batch.is_empty() {
                found(lines.batch);
            }
            WalkState::Continue
        })
    });
    Ok(Totals { hits: hits.into_inner(), files: files.into_inner() })
}

/// The lines of a file that have the text.
struct Lines<'a, F> {
    matcher: &'a RegexMatcher,
    path: String,
    batch: Vec<Hit>,
    count: u64,
    found: &'a F,
    stop: &'a AtomicBool,
}

impl<F: Fn(Vec<Hit>)> Sink for Lines<'_, F> {
    type Error = std::io::Error;

    fn matched(&mut self, _: &Searcher, line: &SinkMatch<'_>) -> Result<bool, std::io::Error> {
        let number = line.line_number().unwrap_or(0);
        let Ok(text) = std::str::from_utf8(line.bytes()) else { return Ok(true) };
        let text = text.trim_end_matches(['\n', '\r']);
        let mut at = 0;
        // On the whole line each time: what comes before a place says if a word starts there.
        while let Ok(Some(one)) = self.matcher.find_at(text.as_bytes(), at) {
            if one.is_empty() {
                let next = text[one.end()..].chars().next();
                let Some(next) = next else { break };
                at = one.end() + next.len_utf8();
                continue;
            }
            at = one.end();
            let (before, after) = (&text[..one.start()], &text[one.end()..]);
            let from = before.char_indices().rev().nth(AROUND - 1).map_or(0, |(ix, _)| ix);
            let to = after.char_indices().nth(AROUND).map_or(after.len(), |(ix, _)| ix);
            self.batch.push(Hit {
                path: self.path.clone(),
                line: number,
                before: format!("{}{}", if from > 0 { "…" } else { "" }, &before[from..]),
                found: text[one.start()..one.end()].to_owned(),
                after: format!("{}{}", &after[..to], if to < after.len() { "…" } else { "" }),
            });
            self.count += 1;
            if self.batch.len() >= BATCH {
                (self.found)(std::mem::take(&mut self.batch));
            }
        }
        Ok(!self.stop.load(Ordering::Relaxed))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn hits(text: &str, query: &str, options: Options) -> Vec<Hit> {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("a.md"), text).unwrap();
        let all = Mutex::new(Vec::new());
        let totals = search(folder.path(), query, options, |_| true, &AtomicBool::new(false), |hits| {
            all.lock().unwrap().extend(hits);
        });
        let all = all.into_inner().unwrap();
        assert_eq!(totals.unwrap().hits, all.len() as u64);
        all
    }

    fn found(text: &str, query: &str, options: Options) -> Vec<String> {
        hits(text, query, options).into_iter().map(|hit| hit.found).collect()
    }

    #[test]
    fn a_hit_has_the_text_around_it() {
        let hit = &hits("prima\nperché però è così che la città è più bella di là, dice lui\n", "BELLA", Options::default())[0];
        assert_eq!((hit.line, hit.found.as_str()), (2, "bella"));
        assert_eq!((hit.before.as_str(), hit.after.as_str()), ("… che la città è più ", " di là, dice lui"));
    }

    #[test]
    fn a_whole_word_ends_on_both_sides() {
        let whole = Options { whole_word: true, ..Options::default() };
        assert_eq!(found("perché perch", "perch", whole).len(), 1);
        assert_eq!(found("casa casale case casetta", "casa|case", Options { regex: true, ..whole }), ["casa", "case"]);
        assert_eq!(found("dice «ciao» a tutti", "«ciao»", whole), ["«ciao»"]);
    }

    #[test]
    fn the_start_of_a_line_is_only_one() {
        let regex = Options { regex: true, ..Options::default() };
        assert_eq!(found("aaa\naba\n", "^a", regex).len(), 2);
        assert_eq!(found("però\n", "x*", regex).len(), 0);
        assert_eq!(found("a.b axb", "a.b", Options::default()), ["a.b"]);
    }

    #[test]
    fn an_expression_that_is_not_finished_is_an_error() {
        let regex = Options { regex: true, ..Options::default() };
        let stop = AtomicBool::new(false);
        assert!(search(Path::new("."), "(", regex, |_| true, &stop, |_| {}).is_err());
    }
}
