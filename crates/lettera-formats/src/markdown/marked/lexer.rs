//! marked's lexer (`src/Lexer.ts`), with the same order in which the tokenizers are tried and the
//! same oddities: the extensions before everything else and in the order in which `marked.use`
//! puts them (the last registered first), the tokens that merge with the previous one, the queue
//! of inline texts that is filled at the end.

use std::collections::HashMap;

use super::extensions::block_extension_start;
use super::js16::{self as js, U};
use super::rules::Rules;
use super::token::{Id, Tok};
use super::Error;

pub(super) type R<T> = Result<T, Error>;

/// How deeply the text (blockquotes, lists, emphasis) can be nested before giving up. marked runs
/// out of JavaScript stack at a depth that depends on the engine; Rust must return an error, not
/// close the app, and at 100 levels no real document gets there. Each level costs about 4 KB of
/// stack in release and 40 KB in debug: at 100 that is 0.4 and 4 MB (at 200 it was 8 MB in debug,
/// more than any ordinary thread has).
pub(super) const MAX_DEPTH: usize = 100;

/// A link definition: `[label]: address "title"`.
pub(super) struct Definition {
    pub href: U,
    pub title: U,
}

/// Where the next thing searched for begins in the text being read, counting from the start.
/// Reading only moves forward: a new search happens only after passing it, otherwise every block
/// would read again everything that is left.
#[derive(Default)]
pub(super) struct Lookahead(Option<usize>);

impl Lookahead {
    /// The position, from `min` onwards; `usize::MAX` if there are no more. `search` works on the
    /// text that begins at `min`.
    pub fn at_or_after(&mut self, min: usize, search: impl FnOnce() -> Option<usize>) -> usize {
        match self.0 {
            Some(p) if p >= min => p,
            _ => *self.0.insert(search().map_or(usize::MAX, |i| min + i)),
        }
    }
}

/// What paragraphs look for ahead of them.
#[derive(Default)]
pub(super) struct Lookaheads {
    pub empty_line: Lookahead,
    pub footnote: Lookahead,
    pub columns: Lookahead,
    pub setext_underline: Lookahead,
    pub blank_line: Lookahead,
}

pub(super) struct Lexer<'r> {
    pub r: &'r Rules,
    /// The inline token lists filled at the end of reading (`inlineQueue`) and those of the tokens
    /// that hold them by index.
    pub lists: Vec<Vec<Tok>>,
    /// `inlineQueue`: the text to read as inline and the list to put the tokens in.
    pub queue: Vec<(U, Id)>,
    /// `tokens.links`.
    pub links: HashMap<U, Definition>,
    pub in_link: bool,
    pub in_raw_block: bool,
    pub top: bool,
    depth: usize,
}

impl<'r> Lexer<'r> {
    pub fn new(r: &'r Rules) -> Self {
        Lexer {
            r,
            lists: Vec::new(),
            queue: Vec::new(),
            links: HashMap::new(),
            in_link: false,
            in_raw_block: false,
            top: true,
            depth: 0,
        }
    }

    /// A new, empty inline token list.
    pub fn new_list(&mut self, v: Vec<Tok>) -> Id {
        self.lists.push(v);
        self.lists.len() - 1
    }

    /// `this.lexer.inline(src)`: the list is filled at the end of reading.
    pub fn inline(&mut self, src: &[u16]) -> Id {
        let id = self.new_list(Vec::new());
        self.queue.push((src.to_vec(), id));
        id
    }

    pub fn enter(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::TooDeeplyNested);
        }
        Ok(())
    }

    pub fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    /// `Lexer.lex(src)`.
    pub fn lex(&mut self, src: &[u16]) -> R<Vec<Tok>> {
        let src = normalize_newlines(src);
        let mut tokens = Vec::new();
        self.block_tokens(&src, &mut tokens, false)?;
        let mut i = 0;
        while i < self.queue.len() {
            let (text, id) = self.queue[i].clone();
            let mut list = std::mem::take(&mut self.lists[id]);
            self.inline_tokens(&text, &mut list)?;
            self.lists[id] = list;
            i += 1;
        }
        self.queue.clear();
        Ok(tokens)
    }

    /// `lastToken.raw += ...; lastToken.text += ...; this.inlineQueue.at(-1).src = lastToken.text`.
    /// The queue already has the text of the previous token: the addition goes there too, without
    /// copying it again.
    fn merge_into_previous(&mut self, tokens: &mut [Tok], raw: &[u16], appended: &[u16]) -> R<()> {
        let Some(last) = tokens.last_mut() else {
            return Err(Error::Internal("missing previous token"));
        };
        let r = last.raw_mut();
        if !r.ends_with(&[0x0a]) {
            r.push(0x0a);
        }
        r.extend_from_slice(raw);
        let (Tok::Paragraph { text, .. } | Tok::Text { text, .. }) = last else {
            return Err(Error::Internal("the previous token has no text"));
        };
        let Some((queued, _)) = self.queue.last_mut() else {
            return Err(Error::Internal("the inline queue is empty"));
        };
        for t in [&mut *text, &mut *queued] {
            t.push(0x0a);
            t.extend_from_slice(appended);
        }
        debug_assert!(text == queued, "the queue holds the text of another token");
        Ok(())
    }

    /// `blockTokens(src, tokens, lastParagraphClipped)`.
    pub fn block_tokens(
        &mut self,
        src: &[u16],
        tokens: &mut Vec<Tok>,
        mut last_clipped: bool,
    ) -> R<()> {
        self.enter()?;
        let total = src.len();
        let mut lookaheads = Lookaheads::default();
        let mut src = src;
        while !src.is_empty() {
            // extensions (the last registered first)
            if let Some(tok) = self.block_extensions(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // newline
            if let Some(tok) = self.space(src)? {
                src = consume(src, &tok)?;
                match tokens.last_mut() {
                    Some(last) if tok.raw().len() == 1 => last.raw_mut().push(0x0a),
                    _ => tokens.push(tok),
                }
                continue;
            }

            // code
            if let Some(tok) = self.code(src)? {
                src = consume(src, &tok)?;
                // An indented block does not interrupt a paragraph.
                let (raw, text) = match &tok {
                    Tok::Code { raw, text, .. } => (raw.clone(), text.clone()),
                    _ => return Err(Error::Internal("code")),
                };
                if matches!(
                    tokens.last(),
                    Some(Tok::Paragraph { .. } | Tok::Text { .. })
                ) {
                    self.merge_into_previous(tokens, &raw, &text)?;
                } else {
                    tokens.push(tok);
                }
                continue;
            }

            // fences
            if let Some(tok) = self.fences(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // heading
            if let Some(tok) = self.heading(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // hr
            if let Some(tok) = self.hr(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // blockquote
            if let Some(tok) = self.blockquote(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // list
            if let Some(tok) = self.list(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // html
            if let Some(tok) = self.html(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // def
            if let Some(def) = self.def(src)? {
                let raw_len = def.raw.len();
                if matches!(
                    tokens.last(),
                    Some(Tok::Paragraph { .. } | Tok::Text { .. })
                ) {
                    // `lastToken.text += '\n' + token.raw`
                    self.merge_into_previous(tokens, &def.raw, &def.raw)?;
                } else if !self.links.contains_key(&def.tag) {
                    self.links.insert(
                        def.tag.clone(),
                        Definition {
                            href: def.href.clone(),
                            title: def.title.clone(),
                        },
                    );
                    tokens.push(Tok::Def { raw: def.raw });
                }
                src = js::tail(src, raw_len);
                continue;
            }

            // table (gfm)
            if let Some(tok) = self.table(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // lheading
            if let Some(tok) = self.lheading(src, total - src.len(), &mut lookaheads)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            if self.top {
                // The top-level paragraph must not eat the extensions: `src` is cut where one
                // begins.
                let start =
                    block_extension_start(js::tail(src, 1), total - src.len() + 1, &mut lookaheads);
                let cut = start.map_or(src, |start| js::head(src, start + 1));
                if let Some(tok) = self.paragraph(cut)? {
                    let (raw, text) = match &tok {
                        Tok::Paragraph { raw, text, .. } => (raw.clone(), text.clone()),
                        _ => return Err(Error::Internal("paragraph")),
                    };
                    if last_clipped && matches!(tokens.last(), Some(Tok::Paragraph { .. })) {
                        self.queue.pop();
                        self.merge_into_previous(tokens, &raw, &text)?;
                    } else {
                        tokens.push(tok);
                    }
                    last_clipped = cut.len() != src.len();
                    src = js::tail(src, raw.len());
                    continue;
                }
            }

            // text
            if let Some(tok) = self.text(src)? {
                let (raw, text) = match &tok {
                    Tok::Text { raw, text, .. } => (raw.clone(), text.clone()),
                    _ => return Err(Error::Internal("text")),
                };
                src = js::tail(src, raw.len());
                if matches!(tokens.last(), Some(Tok::Text { .. })) {
                    self.queue.pop();
                    self.merge_into_previous(tokens, &raw, &text)?;
                } else {
                    tokens.push(tok);
                }
                continue;
            }

            if let Some(&c) = src.first() {
                return Err(Error::InfiniteLoop(c));
            }
        }
        self.top = true;
        self.leave();
        Ok(())
    }

    /// `inlineTokens(src, tokens)`.
    pub fn inline_tokens(&mut self, src: &[u16], tokens: &mut Vec<Tok>) -> R<()> {
        self.enter()?;
        let r = self.r;
        let mut masked: U = src.to_vec();

        // Masks the reference links.
        if !self.links.is_empty() {
            let mut last = 0;
            while let Some(m) = r.i_reflink_search.exec(&masked, last) {
                let whole = m.whole();
                let name = {
                    let open = whole.iter().rposition(|&c| c == 0x5b).map_or(0, |p| p + 1);
                    js::slice(whole, open as isize, -1)
                };
                let included = self.links.contains_key(name);
                let (start, end) = (m.start(), m.end());
                if included {
                    mask(&mut masked, start, end);
                }
                last = end;
            }
        }

        // Masks the escaped characters.
        {
            let mut last = 0;
            // Without a backslash ahead there is nothing to look for.
            while masked.get(last..).is_some_and(|t| t.contains(&0x5c)) {
                let Some(m) = r.i_any_punctuation.exec(&masked, last) else {
                    break;
                };
                let (start, end) = (m.start(), m.end());
                // A sign outside the basic plane takes three units and becomes two: as in marked.
                masked.splice(start..end, [0x2b, 0x2b]);
                last = end;
            }
        }

        // Masks the rest (links, code, HTML), not to be confused with emphasis and strong.
        {
            let mut last = 0;
            // `blockSkip` only starts at `[`, `` ` `` or `<`: the rest is skipped without `regress`.
            while let Some(from) = super::handwritten::block_candidate(&masked, last) {
                let Some(m) = r.i_block_skip.exec(&masked, from) else {
                    break;
                };
                let offset = m.group(2).map_or(0, <[u16]>::len);
                let (start, end) = (m.start(), m.end());
                mask(&mut masked, start + offset, end);
                last = end;
            }
        }

        let total = src.len();
        let mut next_extension = Lookahead::default();
        let mut src = src;
        let mut keep_prev = false;
        let mut prev: U = Vec::new();
        while !src.is_empty() {
            if !keep_prev {
                prev.clear();
            }
            keep_prev = false;

            // extensions
            if let Some(tok) = self.inline_extensions(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // escape
            if let Some(tok) = self.escape(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // tag
            if let Some(tok) = self.tag(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // link
            if let Some(tok) = self.link(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // reflink, nolink
            if let Some(tok) = self.reflink(src)? {
                src = consume(src, &tok)?;
                match (&tok, tokens.last_mut()) {
                    (
                        Tok::Text { raw, text, .. },
                        Some(Tok::Text {
                            raw: r0, text: t0, ..
                        }),
                    ) => {
                        r0.extend_from_slice(raw);
                        t0.extend_from_slice(text);
                    }
                    _ => tokens.push(tok),
                }
                continue;
            }

            // em & strong
            if let Some(tok) = self.em_strong(src, &masked, &prev)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // code
            if let Some(tok) = self.codespan(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // br
            if let Some(tok) = self.br(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // del (gfm)
            if let Some(tok) = self.del(src, &masked, &prev)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // autolink
            if let Some(tok) = self.autolink(src)? {
                src = consume(src, &tok)?;
                tokens.push(tok);
                continue;
            }

            // url (gfm)
            if !self.in_link {
                if let Some(tok) = self.url(src)? {
                    src = consume(src, &tok)?;
                    tokens.push(tok);
                    continue;
                }
            }

            // text: `src` is cut where an inline extension begins
            let here = total - src.len();
            let extension = next_extension.at_or_after(here + 1, || {
                super::handwritten::inline_extension_start(js::tail(src, 1))
            });
            let cut = js::head(src, extension - here);
            if let Some(tok) = self.inline_text(cut)? {
                let (raw, text) = match &tok {
                    Tok::Text { raw, text, .. } => (raw.clone(), text.clone()),
                    _ => return Err(Error::Internal("inline text")),
                };
                src = js::tail(src, raw.len());
                if raw.last() != Some(&0x5f) {
                    // Keeps `prevChar` before a run of `_`.
                    prev = raw.last().map(|&c| vec![c]).unwrap_or_default();
                }
                keep_prev = true;
                match tokens.last_mut() {
                    Some(Tok::Text {
                        raw: r0, text: t0, ..
                    }) => {
                        r0.extend_from_slice(&raw);
                        t0.extend_from_slice(&text);
                    }
                    _ => tokens.push(tok),
                }
                continue;
            }

            if let Some(&c) = src.first() {
                return Err(Error::InfiniteLoop(c));
            }
        }
        self.leave();
        Ok(())
    }
}

/// `'[' + 'a'.repeat(n - 2) + ']'` in place of `start..end`.
fn mask(text: &mut U, start: usize, end: usize) {
    let inner = std::iter::repeat(u16::from(b'a')).take((end - start).saturating_sub(2));
    text.splice(
        start..end,
        std::iter::once(0x5b)
            .chain(inner)
            .chain(std::iter::once(0x5d)),
    );
}

/// `src = src.substring(token.raw.length)`: if the token consumes nothing, JavaScript would loop
/// forever.
fn consume<'a>(src: &'a [u16], tok: &Tok) -> R<&'a [u16]> {
    let n = tok.raw().len();
    if n == 0 {
        return Err(Error::InfiniteLoop(src.first().copied().unwrap_or(0)));
    }
    Ok(js::tail(src, n))
}

/// `src.replace(/\r\n|\r/g, '\n')`.
fn normalize_newlines(src: &[u16]) -> U {
    let mut out = U::with_capacity(src.len());
    let mut i = 0;
    while i < src.len() {
        if src[i] == 0x0d {
            out.push(0x0a);
            if src.get(i + 1) == Some(&0x0a) {
                i += 1;
            }
        } else {
            out.push(src[i]);
        }
        i += 1;
    }
    out
}
