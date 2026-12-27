//! The colours of a file of code. They are not those of a piece of code in a document: there only a
//! few words have a colour, here all the names do.

use std::ops::Range;
use std::sync::OnceLock;

use syntect::parsing::Scope;

use crate::syntax::Token;

/// What a rule says of a piece of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Is(Token),
    /// It has the colour of the text.
    Plain,
    /// Its words are names, and the rest is plain.
    Names,
}

/// The rules: the languages, separated by a space (none for all of them); how the scope starts; how
/// one of those around it starts; and its look. The languages are those at the end of the scopes.
/// The scopes are read from the innermost, and for each one the first rule decides.
const RULES: &[(&str, &str, &str, Look)] = {
    use Look::{Is, Names, Plain};
    use Token::{Builtin, Comment, Function, Keyword, Meta, Number, String, Variable};
    const SCRIPT: &str = "js ts tsx";
    &[
        ("regexp", "", "", Is(String)),
        ("", "punctuation.separator.decimal", "", Is(Number)),
        ("", "punctuation.accessor", "", Plain),
        ("", "comment.block.documentation.python", "", Is(String)),
        ("", "comment", "", Is(Comment)),
        // Python.
        ("python", "storage.type.string", "", Is(String)),
        (
            "python",
            "support.type.exception",
            "variable.function",
            Is(Function),
        ),
        ("python", "support.type", "", Is(Variable)),
        ("python", "constant.other.format-spec", "", Is(Keyword)),
        ("python", "keyword.operator.unpacking", "", Is(Keyword)),
        // JavaScript and TypeScript.
        (SCRIPT, "constant.character.escape", "", Plain),
        (SCRIPT, "storage.type.function.arrow", "", Plain),
        (SCRIPT, "constant.language.undefined", "", Is(Variable)),
        (SCRIPT, "support.class.component", "", Is(Meta)),
        (SCRIPT, "support.class", "", Is(Variable)),
        (SCRIPT, "support.type.object", "", Is(Variable)),
        (SCRIPT, "variable.language.super", "", Is(Number)),
        (SCRIPT, "variable.language", "", Is(Keyword)),
        (SCRIPT, "punctuation.definition.variable", "", Is(Variable)),
        (SCRIPT, "punctuation.definition.tag", "", Is(Meta)),
        (SCRIPT, "punctuation.decorator", "", Is(Meta)),
        (SCRIPT, "entity.other.attribute-name", "", Is(Variable)),
        (SCRIPT, "entity.other.inherited-class", "", Is(Builtin)),
        ("js", "entity.name.function", "meta.class", Is(Variable)),
        ("js", "entity.name.function", "meta.mapping", Is(Variable)),
        (
            SCRIPT,
            "entity.name.function",
            "meta.definition.method",
            Is(Variable),
        ),
        (
            SCRIPT,
            "entity.name.function",
            "meta.definition.variable",
            Is(Variable),
        ),
        (
            SCRIPT,
            "entity.name.function",
            "meta.definition.property",
            Is(Variable),
        ),
        (SCRIPT, "meta.embedded.expression", "", Names),
        (SCRIPT, "meta.jsx.children", "", Plain),
        // C and C++.
        ("c c++ rust", "constant.character.escape", "", Plain),
        ("c", "storage.type", "", Is(Builtin)),
        ("c++ c", "keyword.control.import", "", Is(Meta)),
        ("c++ c", "constant.numeric", "meta.preprocessor", Is(Meta)),
        ("c++", "entity.name.namespace", "", Is(Variable)),
        ("c++", "entity.name.function", "meta.class", Is(Variable)),
        ("c++", "entity.other.inherited-class", "", Is(Builtin)),
        // Rust.
        ("rust", "storage.modifier.lifetime", "", Is(Variable)),
        ("rust", "entity.name.impl", "", Is(Builtin)),
        ("rust", "support.macro", "", Plain),
        ("rust", "support.function", "", Is(Function)),
        ("rust", "support.type", "", Names),
        ("rust", "variable.language", "", Is(Keyword)),
        (
            "rust",
            "punctuation.section.group",
            "meta.annotation",
            Is(Meta),
        ),
        ("rust", "punctuation.separator", "meta.annotation", Is(Meta)),
        ("rust", "meta.annotation", "", Names),
        // Java.
        ("java", "storage.type.primitive", "", Is(Builtin)),
        ("java", "entity.name.namespace", "", Is(Variable)),
        ("java", "entity.name.class", "", Is(Variable)),
        ("java", "entity.name.function", "", Is(Variable)),
        ("java", "entity.other.inherited-class", "", Is(Builtin)),
        ("java", "support.type.package", "", Is(Variable)),
        ("java", "support.class", "", Is(Variable)),
        ("java", "variable.language", "", Is(Keyword)),
        ("java", "punctuation.definition.annotation", "", Plain),
        // Go.
        ("go", "entity.name.function", "meta.type", Is(Variable)),
        // The styles.
        (
            "css",
            "punctuation.definition.entity",
            "entity.other.attribute-name.class",
            Plain,
        ),
        ("css", "entity.other.attribute-name.class", "", Is(Builtin)),
        ("css", "punctuation.definition.pseudo-class", "", Plain),
        ("css", "punctuation.definition.pseudo-element", "", Plain),
        ("css", "entity.other.pseudo-class", "", Is(Builtin)),
        ("css", "entity.other.pseudo-element", "", Is(Builtin)),
        ("css", "entity.other.attribute-name", "", Is(Variable)),
        ("css", "constant.other.color", "", Plain),
        ("css", "support.constant", "", Is(Number)),
        ("css", "support.function.url", "", Is(Number)),
        ("css", "support.function", "", Is(Keyword)),
        ("css", "keyword.other.unit", "", Is(Keyword)),
        ("css", "support.type.custom-property", "", Is(Variable)),
        // The pages.
        ("html", "keyword.declaration.doctype", "", Is(Meta)),
        ("html", "constant.language.doctype", "", Is(Meta)),
        ("xml", "", "meta.tag.preprocessor", Is(Meta)),
        ("xml", "", "meta.tag.sgml.cdata", Is(String)),
        ("html xml", "punctuation.definition.tag", "", Is(Meta)),
        ("html xml", "entity.other.attribute-name", "", Is(Variable)),
        (
            "xml",
            "punctuation.separator.namespace",
            "entity.name.tag",
            Is(Meta),
        ),
        ("xml", "punctuation.separator.namespace", "", Is(Variable)),
        // The data.
        ("json", "", "meta.mapping.key", Is(Variable)),
        ("yaml", "entity.name", "", Is(Variable)),
        ("yaml", "punctuation.definition.alias", "", Is(Variable)),
        ("yaml", "punctuation.definition.anchor", "", Is(Variable)),
        ("yaml", "keyword.control.flow.block-scalar", "", Is(String)),
        ("yaml", "constant", "", Plain),
        ("yaml", "string.unquoted", "", Plain),
        ("toml", "entity.name.tag", "", Is(Variable)),
        ("toml", "entity.name.table", "", Is(Number)),
        ("toml", "punctuation.definition.table", "", Is(Number)),
        ("toml", "constant.other.datetime", "", Is(Number)),
        ("toml", "punctuation.separator.key", "", Is(Variable)),
        ("ini", "keyword.name", "", Is(Variable)),
        ("ini", "string", "", Plain),
        ("ini", "entity.section", "", Is(Meta)),
        ("ini", "punctuation.definition.section", "", Is(Meta)),
        ("sql", "storage.type", "", Is(Builtin)),
        ("sql", "support.function", "", Is(Keyword)),
        ("sql", "entity.name.function", "", Plain),
        ("sql", "constant.boolean", "", Is(Number)),
        ("sql", "variable.language.star", "", Plain),
        // The shells.
        ("shell", "string.unquoted", "", Plain),
        ("shell", "storage.modifier", "", Names),
        ("shell", "entity.name.function", "", Plain),
        ("shell", "support.function", "", Names),
        ("shell", "variable.function", "", Names),
        (
            "shell",
            "punctuation.definition.variable",
            "meta.group.expansion.command",
            Plain,
        ),
        ("shell", "punctuation.definition.variable", "", Is(Variable)),
        (
            "shell",
            "punctuation.section.expansion.parameter",
            "",
            Is(Variable),
        ),
        ("powershell", "support.function", "", Is(Builtin)),
        ("powershell", "support.type", "", Names),
        ("powershell", "constant.language", "", Is(Builtin)),
        ("powershell", "keyword.operator.word", "", Plain),
        ("powershell", "variable.parameter", "", Names),
        // Markdown. The code in it has no colours.
        ("markdown", "punctuation.definition", "", Is(Meta)),
        ("markdown", "markup.list.numbered.bullet", "", Is(Meta)),
        ("markdown", "constant.other.language-name", "", Is(Variable)),
        ("markdown", "markup.underline.link", "", Plain),
        ("markdown", "markup.raw", "", Plain),
    ]
};

/// The programs that the shell shows as its own.
const PROGRAMS: &str = "ab awk bash beep cat cc cd chown chmod chroot clear cp curl cut diff echo find \
    gawk gcc get git grep hg kill killall ln ls make mkdir openssl mv nc nl node npm ping ps restart rm \
    rmdir sed service sh shopt shred source sort sleep ssh start stop su sudo svn tee telnet test touch \
    vi vim wall wc wget who write yes zsh";

/// The types of Rust that its grammar puts among the words of the language.
const PRIMITIVES: &str =
    "Self bool char str u8 u16 u32 u64 u128 usize i8 i16 i32 i64 i128 isize f32 f64";

struct Rule {
    languages: Vec<&'static str>,
    scope: Option<Scope>,
    around: Option<Scope>,
    look: Look,
}

fn rules() -> &'static [Rule] {
    static ALL: OnceLock<Vec<Rule>> = OnceLock::new();
    ALL.get_or_init(|| {
        let scope = |name: &str| Scope::new(name).ok().filter(|_| !name.is_empty());
        let rule = |&(languages, name, around, look): &(&'static str, &str, &str, Look)| Rule {
            languages: languages.split_whitespace().collect(),
            scope: scope(name),
            around: scope(around),
            look,
        };
        RULES.iter().map(rule).collect()
    })
}

/// The colours of a piece of a line, and where they are in it. `common` is what the scope is in a
/// document, if it is anything.
pub(crate) fn colors(
    scopes: &[Scope],
    line: &str,
    bytes: Range<usize>,
    common: impl Fn(&Scope) -> Option<Option<Token>>,
) -> Vec<(Range<usize>, Token)> {
    static FENCE: OnceLock<Option<Scope>> = OnceLock::new();
    let fence = FENCE.get_or_init(|| Scope::new("markup.raw.code-fence").ok());
    if scopes
        .iter()
        .any(|scope| fence.is_some_and(|fence| fence.is_prefix_of(*scope)))
    {
        return Vec::new();
    }
    let root = scopes
        .first()
        .map(|scope| scope.build_string())
        .unwrap_or_default();
    let mut look = None;
    let mut language = String::new();
    for (ix, scope) in scopes.iter().enumerate().rev() {
        let name = scope.build_string();
        let end = name.rsplit('.').next().unwrap_or_default();
        if language.is_empty() {
            language = end.to_owned();
        }
        let is_start = |start: &Option<Scope>, scope: &Scope| {
            start.is_none_or(|start| start.is_prefix_of(*scope))
        };
        let decides = |rule: &&Rule| {
            (rule.languages.is_empty() || rule.languages.contains(&end))
                && is_start(&rule.scope, scope)
                && (rule.around.is_none()
                    || scopes[..=ix]
                        .iter()
                        .any(|scope| is_start(&rule.around, scope)))
        };
        let found = rules().iter().find(decides).map(|rule| rule.look);
        let common = || common(scope).map(|kind| kind.map_or(Look::Plain, Look::Is));
        look = found.or_else(common);
        if look.is_some() {
            break;
        }
    }
    let text = &line[bytes.clone()];
    // In these every word that is nothing else is a name.
    let all = [
        "python",
        "js",
        "ts",
        "tsx",
        "rust",
        "c++",
        "java",
        "go",
        "powershell",
    ];
    let is_operator = || {
        scopes
            .last()
            .is_some_and(|scope| scope.build_string().starts_with("keyword.operator"))
    };
    let look = match look {
        // An operator that is a word.
        Some(Look::Plain)
            if language != "powershell"
                && is_operator()
                && text.starts_with(char::is_alphabetic) =>
        {
            Look::Is(Token::Keyword)
        }
        Some(look) => look,
        None if all.iter().any(|name| root.ends_with(&format!(".{name}"))) => Look::Names,
        None => Look::Plain,
    };
    match look {
        Look::Plain => Vec::new(),
        Look::Is(kind) => {
            let kind = by_place(&language, line, bytes.clone(), kind);
            kind.map(|kind| (bytes, kind)).into_iter().collect()
        }
        Look::Names => {
            let word = |word: Range<usize>| {
                let bytes = bytes.start + word.start..bytes.start + word.end;
                Some((bytes.clone(), name(&language, line, bytes)?))
            };
            words(text).filter_map(word).collect()
        }
    }
}

/// What the grammar does not see, and what is around it does.
fn by_place(language: &str, line: &str, bytes: Range<usize>, kind: Token) -> Option<Token> {
    let (before, text, after) = (
        &line[..bytes.start],
        &line[bytes.clone()],
        &line[bytes.end..],
    );
    let is_key = || {
        after.trim_start_matches(['"', '\'']).starts_with(':')
            || (text == "\"" && after.contains("\":"))
    };
    Some(match (language, kind) {
        ("shell", Token::Comment) if line.starts_with("#!") => Token::Meta,
        ("yaml", Token::String) if is_key() => Token::Variable,
        ("toml", Token::Variable) if before.contains('{') => return None,
        ("go", Token::Function) if before.ends_with('.') || before.trim_end().ends_with(')') => {
            Token::Variable
        }
        ("go", Token::Keyword) if text.starts_with(char::is_uppercase) => Token::Builtin,
        ("c", Token::Builtin) if text == "auto" => Token::Keyword,
        ("rust", Token::Keyword) if PRIMITIVES.split_whitespace().any(|name| name == text) => {
            Token::Builtin
        }
        ("rust", Token::Function)
            if before.trim_end().ends_with("let") || before.ends_with("::") =>
        {
            Token::Variable
        }
        ("rust", Token::Variable) if text == "self" => Token::Keyword,
        ("java", Token::Variable) if text.starts_with(char::is_uppercase) => {
            let is_new = ["class", "interface", "enum"]
                .iter()
                .any(|word| before.trim_end().ends_with(word));
            let is_type = !is_new && !after.starts_with(['.', '(']);
            if is_type {
                Token::Builtin
            } else {
                Token::Variable
            }
        }
        ("powershell", Token::Builtin) if before.trim_end().ends_with("function") => {
            Token::Variable
        }
        ("ts" | "tsx", _) => match text {
            "constructor" => Token::Variable,
            "satisfies" | "export" | "void" => Token::Keyword,
            "null" => Token::Number,
            _ => kind,
        },
        _ => kind,
    })
}

/// What a name is.
fn name(language: &str, line: &str, bytes: Range<usize>) -> Option<Token> {
    let (before, text, after) = (
        &line[..bytes.start],
        &line[bytes.clone()],
        &line[bytes.end..],
    );
    let is_large = text.starts_with(char::is_uppercase);
    let is_constant = text.len() > 1 && !text.contains(char::is_lowercase);
    Some(match language {
        "rust" => match text {
            "dyn" => Token::Keyword,
            "self" => Token::Keyword,
            "None" => Token::Variable,
            _ if line.trim_start().starts_with("#[") => Token::Variable,
            // The parts of a value that is taken apart are types; the calls are not.
            "Ok" | "Err" | "Some" if before.trim_end().ends_with("let") || after.contains("=>") => {
                Token::Builtin
            }
            "true" | "false" => Token::Number,
            _ if after.starts_with('(') && before.ends_with("::") && !is_large => Token::Variable,
            _ if after.starts_with('(') => Token::Function,
            _ if is_constant => Token::Variable,
            _ if line.trim_start().starts_with("use ") => Token::Builtin,
            _ if let Some(next) = after.strip_prefix("::") => {
                match next.starts_with(char::is_lowercase) {
                    true => Token::Variable,
                    false => Token::Builtin,
                }
            }
            _ if is_large => Token::Builtin,
            _ => Token::Variable,
        },
        "java" if is_large && !is_constant && !after.starts_with('.') => Token::Builtin,
        "c++" if is_large && !is_constant => Token::Builtin,
        "c++" if after.starts_with("::") || (before.ends_with("::") && !after.starts_with('(')) => {
            Token::Builtin
        }
        "shell" => match text {
            "exit" | "set" | "unset" | "export" => Token::Keyword,
            "true" | "false" => Token::Number,
            _ if PROGRAMS.split_whitespace().any(|name| name == text) => Token::Builtin,
            _ => return None,
        },
        _ => Token::Variable,
    })
}

/// The words of a piece of code that can be names.
fn words(text: &str) -> impl Iterator<Item = Range<usize>> {
    let is_inside = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let mut at = 0;
    text.split_inclusive(move |c| !is_inside(c))
        .filter_map(move |piece| {
            let start = at;
            at += piece.len();
            let word = piece.trim_end_matches(|c| !is_inside(c));
            let is_name = !word.starts_with(char::is_numeric)
                && word.contains(|c: char| c.is_alphabetic() || c == '_');
            is_name.then(|| start..start + word.len())
        })
}
