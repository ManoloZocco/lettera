//! From Markdown to HTML, byte for byte like `marked` 17.0.6 with Lettera's extensions
//! (`marked.parse(md)` after the import of `src/lib/markdown.ts`), bugs included. It is the first
//! half of reading an `.md` file: what comes after the HTML (sanitizing, tabs, the document model)
//! is the job of the second half.
//!
//! It is the port of `marked` (<https://github.com/markedjs/marked>, MIT license: Copyright (c)
//! 2018+ MarkedJS, Copyright (c) 2011-2018 Christopher Jeffrey) with the same names and the same
//! structure, file by file:
//!
//! | here | in marked |
//! | --- | --- |
//! | `lexer` | `Lexer.ts` |
//! | `tokenizer` | `Tokenizer.ts` |
//! | `render` | `Parser.ts`, `Renderer.ts`, `TextRenderer.ts` |
//! | `extensions` | the extensions of `src/lib/markdown.ts` |
//! | `rules`, `rules_generated` | `rules.ts`, already expanded (`bun run marked:regole`) |
//! | `handwritten` | nothing: the few rules rewritten by hand for speed, with the test that they match `regress` |
//!
//! The depth limit is 100 levels (`lexer::MAX_DEPTH`): beyond it `Error::TooDeeplyNested` is
//! returned, where marked would overflow the JavaScript stack.
//!
//! Strings are UTF-16 (`js16`), because marked slices and measures by JavaScript units. The
//! regular expressions are ECMAScript, run by `regress` directly on the UTF-16 units.
//! The `pedantic` and `breaks` branches are not ported: the app uses the default options.

mod extensions;
mod handwritten;
mod js16;
mod lexer;
mod render;
mod rules;
// All of marked's rules, including the ones the port does not use (`pedantic`, `breaks`): the file
// is regenerated with `bun run marked:regole` and is not edited by hand.
#[allow(clippy::all, dead_code)]
mod rules_generated;
mod token;
mod tokenizer;

use std::fmt;

/// Why a Markdown text does not become HTML. Only `TooDeeplyNested` depends on the document: the
/// others are bugs of the port, or the errors that `marked` itself can throw.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    /// A rule does not compile (it must not happen: a test checks it).
    Rule { name: String, message: String },
    /// The text is nested beyond the limit (blockquotes, lists or emphasis inside one another):
    /// marked hits a stack error here, and Rust answers with an error instead of closing the app.
    TooDeeplyNested,
    /// `marked` throws "Infinite loop on byte N": no tokenizer consumes the text.
    InfiniteLoop(u16),
    /// `marked` throws `Token with "…" type was not found`.
    UnknownToken(&'static str),
    /// A condition that in the TypeScript code would throw a `TypeError`.
    Internal(&'static str),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Rule { name, message } => {
                write!(f, "the rule \"{name}\" does not compile: {message}")
            }
            Error::TooDeeplyNested => f.write_str("the text is nested too deeply"),
            Error::InfiniteLoop(b) => write!(f, "Infinite loop on byte: {b}"),
            Error::UnknownToken(t) => write!(f, "Token with \"{t}\" type was not found."),
            Error::Internal(m) => write!(f, "internal error: {m}"),
        }
    }
}

impl std::error::Error for Error {}

/// The HTML that `marked.parse(md, { async: false })` gives with Lettera's extensions.
///
/// **The HTML is not sanitized**: it must not be used as is where untrusted content can do harm.
///
/// As in `markdownToHtml`, the footnote index starts from 1 at every call. The lone surrogates
/// that marked can produce by cutting an emoji become U+FFFD (`toWellFormed`).
///
/// This is not yet the HTML that enters the editor: `markdownToHtml` then carries the `<!-- img:… -->`
/// comments back into the image attributes, and sanitizes **afterwards** (sanitization removes the
/// comments).
///
/// A text nested close to the limit uses about 0.4 MB of stack in release and 4 MB in debug: more
/// than the 2 MB of a Rust thread, if compiled in debug.
pub fn to_unsanitized_html(md: &str) -> Result<String, Error> {
    let r = rules::rules()?;
    let source = js16::u(md);
    let mut lexer = lexer::Lexer::new(r);
    let tokens = lexer.lex(&source)?;
    let mut parser = render::Parser::new(&lexer.lists, r);
    let mut out = js16::U::new();
    parser.parse(&tokens, &mut out)?;
    Ok(js16::to_string(&out))
}
