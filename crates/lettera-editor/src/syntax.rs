//! The colours of the code.
//!
//! The grammars are those of Sublime Text, collected by `bat`: Typst, which makes the PDF of the
//! app, brings the same ones. What a grammar says of a word, a long list of scopes, becomes one of
//! a few kinds.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::files;
use syntect::parsing::syntax_definition::SyntaxDefinition;

use syntect::parsing::{
    ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet, SyntaxSetBuilder,
};

/// A line longer than this is not a text that someone reads, and it would take too long.
const LONGEST_LINE: usize = 2000;
/// A block of code in a document is coloured whole each time that it changes.
const LARGEST_BLOCK: usize = 20_000;

/// The kind of a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    /// A word of the language.
    Keyword,
    /// A text, or one of its characters.
    String,
    /// A number, or a constant of the language.
    Number,
    /// A type, or something that the language already has.
    Builtin,
    /// The name of a function.
    Function,
    /// A name.
    Variable,
    /// What is about the code: annotations, tags, headings.
    Meta,
    /// A comment.
    Comment,
}

/// The kinds of the words of a text, by their bytes, in order.
pub(crate) type Tokens = Rc<[(Range<usize>, Token)]>;

static GRAMMARS: OnceLock<[SyntaxSet; 2]> = OnceLock::new();

/// The only one that is missing among the others, that are written for a library in C.
fn powershell() -> SyntaxSet {
    let mut set = SyntaxSetBuilder::new();
    let text = include_str!("powershell.sublime-syntax");
    if let Ok(grammar) = SyntaxDefinition::load_from_str(text, false, None) {
        set.add(grammar);
    }
    set.build()
}

/// Gets the grammars ready: it takes a while, and it is done only once.
pub(crate) fn load() {
    GRAMMARS.get_or_init(|| [two_face::syntax::extra_no_newlines(), powershell()]);
}

pub(crate) fn is_ready() -> bool {
    GRAMMARS.get().is_some()
}

/// The grammar of a language, by its name, the one of `highlight.js`, or the end of its files.
fn grammar(language: &str) -> Option<(&'static SyntaxSet, &'static SyntaxReference)> {
    let grammars = GRAMMARS.get()?;
    let language = language.to_ascii_lowercase();
    let name = match language.as_str() {
        "" | "plaintext" | "plain" | "text" | "txt" => return None,
        "javascript" | "mjs" | "cjs" => "js",
        "typescript" => "ts",
        // The other grammar does not know the tags.
        "jsx" => "tsx",
        "python" => "py",
        "rust" => "rs",
        "shell" | "bash" | "zsh" | "console" => "sh",
        "c++" => "cpp",
        "csharp" | "c#" => "cs",
        "jsonc" | "json5" => "json",
        "markdown" => "md",
        "powershell" => "ps1",
        "kotlin" => "kt",
        "ruby" => "rb",
        "golang" => "go",
        "xhtml" => "html",
        "less" => "css",
        name => name,
    };
    let found = |set: &'static SyntaxSet| Some((set, set.find_syntax_by_token(name)?));
    grammars.iter().find_map(found)
}

/// What each kind of scope is. The first that is the start of a scope decides.
fn kinds() -> &'static [(Scope, Option<Token>)] {
    static KINDS: OnceLock<Vec<(Scope, Option<Token>)>> = OnceLock::new();
    const NAMES: [(&str, Option<Token>); 35] = [
        ("comment", Some(Token::Comment)),
        ("string", Some(Token::String)),
        ("constant.character", Some(Token::String)),
        ("constant.other.color", Some(Token::Number)),
        ("constant.numeric", Some(Token::Number)),
        ("constant.language", Some(Token::Number)),
        ("keyword.other.unit", Some(Token::Number)),
        ("keyword.operator.word", Some(Token::Keyword)),
        ("keyword.operator.logical.python", Some(Token::Keyword)),
        ("keyword.operator", None),
        ("punctuation.section", None),
        ("punctuation.separator", None),
        ("keyword", Some(Token::Keyword)),
        ("storage", Some(Token::Keyword)),
        ("support.type.property-name", Some(Token::Variable)),
        ("support.type.object.console", Some(Token::Variable)),
        ("support.type.object.dom", Some(Token::Variable)),
        ("support.function", Some(Token::Function)),
        ("entity.name.function", Some(Token::Function)),
        ("variable.function", Some(Token::Function)),
        ("support.type", Some(Token::Builtin)),
        ("support.class", Some(Token::Builtin)),
        ("entity.name.type", Some(Token::Builtin)),
        ("entity.name.class", Some(Token::Builtin)),
        ("entity.name.struct", Some(Token::Builtin)),
        ("entity.name.enum", Some(Token::Builtin)),
        ("entity.name.namespace", Some(Token::Builtin)),
        ("entity.name.tag", Some(Token::Meta)),
        ("entity.name.section", Some(Token::Meta)),
        ("entity.other.attribute-name", Some(Token::String)),
        ("variable", Some(Token::Variable)),
        ("markup.heading", Some(Token::Meta)),
        ("markup.raw", Some(Token::String)),
        ("markup.underline.link", Some(Token::Function)),
        ("meta.annotation", Some(Token::Meta)),
    ];
    KINDS.get_or_init(|| {
        let scope = |(name, kind)| Some((Scope::new(name).ok()?, kind));
        NAMES.into_iter().filter_map(scope).collect()
    })
}

/// What a scope is, if it says anything.
fn known(scope: &Scope) -> Option<Option<Token>> {
    let mut kinds = kinds().iter();
    Some(kinds.find(|(known, _)| known.is_prefix_of(*scope))?.1)
}

/// What is the most inside says it best; what is around counts if that says nothing.
fn kind(scopes: &ScopeStack) -> Option<Token> {
    scopes.scopes.iter().rev().find_map(known)?
}

fn is_variable(scope: &Scope) -> bool {
    static VARIABLE: OnceLock<Option<Scope>> = OnceLock::new();
    let variable = VARIABLE.get_or_init(|| Scope::new("variable.other").ok());
    variable.is_some_and(|variable| variable.is_prefix_of(*scope))
}

/// If there is a `$` or a `@` at the start of a name, or before it.
fn is_marked(line: &str, name: &Range<usize>) -> bool {
    let before = line[..name.start].trim_end_matches('{');
    let marks = ['$', '@'];
    before.ends_with(marks) || line[name.clone()].starts_with(marks)
}

/// Where a grammar is between a line and the next.
#[derive(Debug, Clone)]
pub(crate) struct State {
    grammars: &'static SyntaxSet,
    parse: ParseState,
    scopes: ScopeStack,
    /// It is a file, and not a piece of code in a document.
    is_file: bool,
}

impl PartialEq for State {
    fn eq(&self, other: &Self) -> bool {
        self.parse == other.parse && self.scopes == other.scopes
    }
}

impl State {
    /// At the start of a text; None if the language is not known.
    pub fn new(language: &str) -> Option<Self> {
        let (grammars, grammar) = grammar(language)?;
        Some(State {
            grammars,
            parse: ParseState::new(grammar),
            scopes: ScopeStack::new(),
            is_file: false,
        })
    }

    /// At the start of a file.
    pub fn of_file(language: &str) -> Option<Self> {
        let state = Self::new(language)?;
        Some(State {
            is_file: true,
            ..state
        })
    }

    /// The colours of the next line.
    pub fn line(&mut self, line: &str) -> Tokens {
        let mut tokens: Vec<(Range<usize>, Token)> = Vec::new();
        if line.len() > LONGEST_LINE {
            return Rc::new([]);
        }
        let changes = self
            .parse
            .parse_line(line, self.grammars)
            .unwrap_or_default();
        let is_file = self.is_file;
        let mut start = 0;
        let mut add = |to: usize, scopes: &ScopeStack| {
            let bytes = start..to;
            start = to;
            if bytes.is_empty() {
                return;
            }
            if is_file {
                tokens.extend(files::colors(&scopes.scopes, line, bytes, known));
                return;
            }
            let Some(kind) = kind(scopes) else {
                return;
            };
            // A name is of the text around it, unless a sign says that it is a variable.
            let is_name = scopes.scopes.last().is_some_and(is_variable);
            if is_name && !is_marked(line, &bytes) {
                return;
            }
            match tokens.last_mut() {
                Some((last, same)) if *same == kind && last.end == bytes.start => {
                    last.end = bytes.end;
                }
                _ => tokens.push((bytes, kind)),
            }
        };
        for (to, change) in &changes {
            add(*to, &self.scopes);
            // A grammar that takes away what is not there: the colours go on as they can.
            self.scopes.apply(change).ok();
        }
        add(line.len(), &self.scopes);
        tokens.into()
    }
}

/// A line of a block that was coloured, and where the grammar was at its end.
struct Line {
    text: String,
    tokens: Tokens,
    end: Rc<State>,
}

thread_local! {
    /// The last blocks: who writes in one changes a line at a time.
    static BLOCKS: RefCell<VecDeque<(String, Vec<Line>)>> = const { RefCell::new(VecDeque::new()) };
}

/// The colours of a whole text.
pub(crate) fn block(language: &str, text: &str) -> Tokens {
    let Some(start) = State::new(language).filter(|_| text.len() <= LARGEST_BLOCK) else {
        return Rc::new([]);
    };
    BLOCKS.with_borrow_mut(|blocks| {
        let new: Vec<&str> = text.split('\n').collect();
        let above = |old: &[Line]| {
            let lines = old.iter().zip(&new);
            lines.take_while(|(old, new)| old.text == **new).count()
        };
        let known = blocks.iter().enumerate();
        let known = known.filter(|(_, (known, _))| known == language);
        let known = known.map(|(ix, (_, old))| (above(old), ix)).max();
        let old = known.filter(|(above, _)| *above > 0 || new.len() == 1);
        let mut old = old
            .and_then(|(_, ix)| blocks.remove(ix))
            .unwrap_or_default()
            .1;
        let above = above(&old);
        let mut below = old.split_off(above);
        let mut lines = old;
        while lines.len() < new.len() {
            // The same lines, after one that ends in the same way, have the same colours.
            let left = new.len() - lines.len();
            if let Some(from) = below.len().checked_sub(left)
                && from > 0
                && lines
                    .last()
                    .is_some_and(|line| line.end == below[from - 1].end)
                && below[from..]
                    .iter()
                    .zip(&new[lines.len()..])
                    .all(|(old, new)| old.text == *new)
            {
                lines.extend(below.drain(from..));
                break;
            }
            let mut state = lines
                .last()
                .map_or_else(|| start.clone(), |line| (*line.end).clone());
            let text = new[lines.len()];
            lines.push(Line {
                text: text.to_owned(),
                tokens: state.line(text),
                end: Rc::new(state),
            });
        }
        let mut tokens = Vec::new();
        let mut at = 0;
        for line in &lines {
            let moved =
                |(bytes, kind): &(Range<usize>, Token)| (bytes.start + at..bytes.end + at, *kind);
            tokens.extend(line.tokens.iter().map(moved));
            at += line.text.len() + 1;
        }
        blocks.push_front((language.to_owned(), lines));
        blocks.truncate(8);
        tokens.into()
    })
}

/// Which lines of a plain text have their colours. It goes on from the first that changed, until it
/// finds a line that ends as it did before: from there on nothing changed.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub language: String,
    /// The lines before this one are done.
    pub done: usize,
    /// These were done, before something above them changed.
    pub kept: Range<usize>,
}

impl Progress {
    /// Some lines, `old`, are now those up to `new_end`.
    pub fn changed(&mut self, old: Range<usize>, new_end: usize) {
        let moved = |line: usize| line - old.end + new_end;
        if self.done >= old.end {
            self.kept = new_end..moved(self.done);
        } else if self.kept.start >= old.end {
            self.kept = moved(self.kept.start)..moved(self.kept.end);
        } else {
            self.kept = 0..0;
        }
        self.done = self.done.min(old.start);
    }

    /// The next line is done. `same` is if it ends as it did before.
    pub fn step(&mut self, same: bool) {
        self.done += 1;
        if same && self.kept.contains(&(self.done - 1)) {
            self.done = self.kept.end;
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn kinds_of(language: &str, text: &str) -> Vec<(String, Token)> {
        load();
        let tokens = block(language, text);
        let word = |(bytes, kind): &(Range<usize>, Token)| (text[bytes.clone()].to_owned(), *kind);
        tokens.iter().map(word).collect()
    }

    #[test]
    fn the_words_of_a_language_have_their_kind() {
        let has = |language: &str, text: &str, word: &str, kind: Token| {
            let kinds = kinds_of(language, text);
            assert!(
                kinds.contains(&(word.to_owned(), kind)),
                "{language}: {word} {kinds:?}"
            );
        };
        has("javascript", "const x = 1;", "const", Token::Keyword);
        has("javascript", "const x = 1;", "1", Token::Number);
        has("ts", "let a: string = 'è';", "'è'", Token::String);
        has("tsx", "return <b>x</b>", "return", Token::Keyword);
        has("python", "def f(): pass", "def", Token::Keyword);
        has("py", "def f(): pass", "f", Token::Function);
        has("rust", "fn main() {} // è", "// è", Token::Comment);
        has("cpp", "int a = 2;", "int", Token::Keyword);
        has("json", "{\"a\": true}", "true", Token::Number);
        has("bash", "echo $a ${b}", "a", Token::Variable);
        assert_eq!(kinds_of("js", "a = b"), []);
        has("html", "<p class=\"a\">", "p", Token::Meta);
        has("css", "p { color: red }", "color", Token::Variable);
        has("yaml", "a: \"b\"", "\"b\"", Token::String);
        has("sql", "SELECT 1", "SELECT", Token::Keyword);
        has("java", "return null;", "return", Token::Keyword);
        has("go", "func f() {}", "func", Token::Keyword);
        has("bash", "echo \"ciao\"", "\"ciao\"", Token::String);
        has("toml", "a = 1", "1", Token::Number);
        has("ini", "; nota", "; nota", Token::Comment);
        has("powershell", "# nota", "# nota", Token::Comment);
        has("ps1", "if ($a) { Get-Item }", "Get-Item", Token::Function);
        has("ps1", "if ($a) { Get-Item }", "if", Token::Keyword);
        has("ps1", "\"è $a\"", "$a", Token::Variable);
        has("markdown", "# Titolo", "# Titolo", Token::Meta);
        has("xml", "<!-- a -->", "<!-- a -->", Token::Comment);
        assert_eq!(kinds_of("plaintext", "const x = 1;"), []);
        assert_eq!(kinds_of("boh", "const x = 1;"), []);
    }

    /// The names that the app shows for the files that it knows.
    #[test]
    fn the_names_of_the_languages_are_known() {
        load();
        let names = "JavaScript TypeScript JSX TSX Python Rust cpp JSON HTML CSS XML YAML SQL Java Go \
                     Shell TOML INI PowerShell Markdown";
        for name in names.split_whitespace() {
            assert!(State::new(name).is_some(), "{name}");
        }
    }

    #[test]
    fn a_comment_goes_on_in_the_next_lines() {
        let text = "/* uno\ndue */ let";
        let kinds = kinds_of("rust", text);
        assert_eq!(kinds[0], ("/* uno".to_owned(), Token::Comment));
        assert_eq!(kinds[1], ("due */".to_owned(), Token::Comment));
        assert_eq!(kinds[2], ("let".to_owned(), Token::Keyword));
    }

    #[test]
    fn a_block_that_changes_has_the_colors_of_a_new_one() {
        load();
        let alone = |text: &str| {
            BLOCKS.take();
            block("rust", text)
        };
        let texts = [
            "let a = 1;\nlet b = 2;\nlet c = 3;",
            "let a = 1;\n/* let b = 2;\nlet c = 3;",
            "let a = 1;\n/* let b = 2; */\nlet c = 3;",
            "let a = 1;\n\nlet b = 2;\nlet c = 3;",
            "let c = 3;",
            "/*",
            "",
            "x\nlet a = 1;\n\nlet b = 2;\nlet c = 3;",
        ];
        for before in texts {
            for after in texts {
                let wanted = alone(after);
                alone(before);
                assert_eq!(block("rust", after), wanted, "{before:?} {after:?}");
            }
        }
    }

    #[test]
    fn only_what_changed_is_read_again() {
        let mut progress = Progress {
            done: 100,
            ..Progress::default()
        };
        // Line 10 becomes three lines.
        progress.changed(10..11, 13);
        assert_eq!((progress.done, progress.kept.clone()), (10, 13..102));
        for _ in 10..13 {
            progress.step(true);
        }
        assert_eq!(progress.done, 13, "these lines are new");
        progress.step(false);
        progress.step(true);
        assert_eq!(progress.done, 102);
        // One change after the other, the second one above.
        progress.changed(50..51, 51);
        progress.changed(20..22, 21);
        assert_eq!((progress.done, progress.kept.clone()), (20, 21..49));
        // Among those that were kept: it is not known any more how they ended.
        progress.changed(60..61, 61);
        assert_eq!((progress.done, progress.kept.clone()), (20, 0..0));
    }

    /// Writes the kinds of a file as `bun run oracolo:codice` does for those of the app before this one.
    fn letters(language: &str, text: &str) -> String {
        let mut state = State::of_file(language).unwrap();
        let line = |line: &str| {
            let tokens = state.line(line);
            let kind = |(at, _): (usize, char)| {
                let token = tokens.iter().find(|(bytes, _)| bytes.contains(&at));
                match token.map(|token| token.1) {
                    None => '.',
                    Some(Token::Keyword) => 'k',
                    Some(Token::String) => 's',
                    Some(Token::Number) => 'n',
                    Some(Token::Builtin) => 'b',
                    Some(Token::Function) => 'f',
                    Some(Token::Variable) => 'v',
                    Some(Token::Meta) => 'm',
                    Some(Token::Comment) => 'c',
                }
            };
            line.char_indices().map(kind).collect::<String>()
        };
        text.split('\n').map(line).collect::<Vec<_>>().join("\n")
    }

    /// The files have nearly the same colours that they had: the grammars are others.
    #[test]
    fn a_file_has_the_colors_that_it_had() {
        load();
        let folder = std::env::var("LETTERA_CODE")
            .unwrap_or_else(|_| concat!(env!("CARGO_MANIFEST_DIR"), "/src/code").to_owned());
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .unwrap()
            .map(|file| file.unwrap().path())
            .filter(|path| path.extension().is_some_and(|end| end != "kinds"))
            .collect();
        files.sort();
        let mut poor = Vec::new();
        for path in files {
            let text = std::fs::read_to_string(&path).unwrap();
            let wanted = std::fs::read_to_string(format!("{}.kinds", path.display())).unwrap();
            let found = letters(path.extension().unwrap().to_str().unwrap(), &text);
            let (mut same, mut all) = (0, 0);
            let mut wrong = std::collections::BTreeMap::<String, usize>::new();
            let lines = text
                .split('\n')
                .zip(wanted.split('\n'))
                .zip(found.split('\n'));
            for ((text, wanted), found) in lines {
                let mut word: Option<(String, char, char)> = None;
                for ((c, wanted), found) in text.chars().zip(wanted.chars()).zip(found.chars()) {
                    if c.is_whitespace() {
                        continue;
                    }
                    all += 1;
                    same += usize::from(wanted == found);
                    let is_same = word
                        .as_ref()
                        .is_some_and(|word| (word.1, word.2) == (wanted, found));
                    if !is_same && let Some((text, wanted, found)) = word.take() {
                        *wrong.entry(format!("{wanted}{found} {text}")).or_default() += text.len();
                    }
                    if wanted != found {
                        word.get_or_insert((String::new(), wanted, found)).0.push(c);
                    }
                }
            }
            let share = same as f64 / f64::from(all);
            let mut wrong: Vec<_> = wrong.into_iter().collect();
            wrong.sort_by_key(|(_, size)| std::cmp::Reverse(*size));
            println!(
                "{:?} {:.1}% {:?}",
                path.file_name().unwrap(),
                share * 100.,
                &wrong[..wrong.len().min(25)]
            );
            if share < 0.9 {
                poor.push((path, share));
            }
        }
        assert!(poor.is_empty(), "{poor:?}");
    }
}
