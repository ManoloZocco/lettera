//! Lettera's marked extensions (`src/lib/markdown.ts`, the `marked.use({ extensions })` block):
//! callouts, formulas, highlight, superscript and subscript, footnotes, variables, columns.
//!
//! `marked.use` adds them with `unshift` in the order they are written: **the first one tried is
//! the last one registered**. So the lexer tries, at block level, `layoutColumn`, `layoutRow`,
//! `footnoteDef`, `mathBlock`, `callout`, and inline `variable`, `footnoteRef`, `subscript`,
//! `superscript`, `highlight`, `mathInline`. The `start` functions (where an extension might
//! begin, so that the paragraph does not eat it) are instead queued in registration order.

use super::js16::{self as js, U};
use super::lexer::{Lexer, Lookaheads, R};
use super::rules::Re;
use super::token::Tok;

/// The minimum over the `start` functions of the block extensions, on `src`: the text minus its
/// first character, which begins at `offset`. `startInParagraph(src, mark)` only searches up to the
/// first blank line: here the positions are compared.
pub(super) fn block_extension_start(
    src: &[u16],
    offset: usize,
    lookaheads: &mut Lookaheads,
) -> Option<usize> {
    // callout: `src.match(/^> \[!/)?.index`; mathBlock: `src.match(/^\$\$/)?.index`
    if js::starts_with(src, "> [!") || js::starts_with(src, "$$") {
        return Some(0);
    }
    // footnoteDef: `startInParagraph(src, /\[\^[\w-]+\]:/)`
    let footnote = lookaheads
        .footnote
        .at_or_after(offset, || super::handwritten::footnote_start(src));
    // layoutRow and layoutColumn: `startInParagraph(src, /:::/)`
    let columns = lookaheads
        .columns
        .at_or_after(offset, || js::index_of(src, ":::"));
    let first = footnote.min(columns);
    let end = lookaheads
        .empty_line
        .at_or_after(offset, || super::handwritten::empty_line(src));
    (first < end).then(|| first - offset)
}

/// From `src`, which begins with an opening, up to the `:::` that closes it: the raw text and the
/// content. `None` if it is not closed.
fn columns_body(src: &[u16]) -> Option<(U, U)> {
    let mut depth = 0i32;
    let mut lines = Vec::new();
    for line in src.split(|&c| c == 0x0a) {
        lines.push(line);
        let line = js::trim(line);
        if js::starts_with(line, "::: layout-row") || js::starts_with(line, "::: layout-column") {
            depth += 1;
        } else if js::equals(line, ":::") {
            depth -= 1;
            if depth == 0 {
                let raw = js::join(lines.iter().copied());
                let content = js::join(lines[1..lines.len() - 1].iter().copied());
                return Some((raw, content));
            }
        }
    }
    None
}

/// An extension that begins with `opening` and of which only the first group of the rule is needed.
fn with_one_group(
    src: &[u16],
    opening: &str,
    rule: &Re,
    tok: impl FnOnce(U, U) -> Tok,
) -> Option<Tok> {
    if !js::starts_with(src, opening) {
        return None;
    }
    let m = rule.search(src)?;
    Some(tok(m.whole().to_vec(), m.group_or_empty(1).to_vec()))
}

impl Lexer<'_> {
    /// `this.options.extensions.block`, in the order they are tried.
    pub fn block_extensions(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if let Some(t) = self.layout(src)? {
            return Ok(Some(t));
        }
        if let Some(t) = self.footnote_def(src)? {
            return Ok(Some(t));
        }
        if let Some(t) = self.math_block(src) {
            return Ok(Some(t));
        }
        self.callout(src)
    }

    /// `this.options.extensions.inline`, in the order they are tried.
    pub fn inline_extensions(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        let found = with_one_group(src, "{{", &r.ext_variable, |raw, key| Tok::Variable {
            raw,
            key,
        })
        .or_else(|| {
            with_one_group(src, "[^", &r.ext_footnote_ref, |raw, label| {
                Tok::FootnoteRef { raw, label }
            })
        })
        .or_else(|| {
            with_one_group(src, "~", &r.ext_subscript, |raw, text| Tok::Subscript {
                raw,
                text,
            })
        })
        .or_else(|| {
            with_one_group(src, "^", &r.ext_superscript, |raw, text| Tok::Superscript {
                raw,
                text,
            })
        });
        if found.is_some() {
            return Ok(found);
        }
        if let Some(t) = self.highlight(src)? {
            return Ok(Some(t));
        }
        Ok(with_one_group(src, "$", &r.ext_math_inline, |raw, text| {
            Tok::MathInline { raw, text }
        }))
    }

    /// `layoutColumn` and `layoutRow`: read the same way, with two openings that exclude each other.
    fn layout(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !js::starts_with(src, ":::") {
            return Ok(None);
        }
        let column = self.r.ext_layout_column_open.search(src);
        if column.is_none() && !self.r.ext_layout_row_open.test(src) {
            return Ok(None);
        }
        let Some((raw, content)) = columns_body(src) else {
            return Ok(None);
        };
        let mut tokens = Vec::new();
        self.block_tokens(&content, &mut tokens, false)?;
        Ok(Some(match column {
            Some(m) => Tok::LayoutColumn {
                raw,
                width: m.group_or_empty(1).to_vec(),
                tokens,
            },
            None => Tok::LayoutRow { raw, tokens },
        }))
    }

    fn footnote_def(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !js::starts_with(src, "[^") {
            return Ok(None);
        }
        let r = self.r;
        let Some(m) = r.ext_footnote_def.search(src) else {
            return Ok(None);
        };
        // Continuation lines are joined: `.replace(/\n\s*/g, " ").trim()`.
        let joined = r
            .ext_footnote_newline
            .replace_all(m.group_or_empty(2), |_, f| f.push(0x20));
        let text = js::trim(&joined);
        let mut tokens = Vec::new();
        self.inline_tokens(text, &mut tokens)?;
        Ok(Some(Tok::FootnoteDef {
            raw: m.whole().to_vec(),
            label: m.group_or_empty(1).to_vec(),
            tokens,
        }))
    }

    fn math_block(&self, src: &[u16]) -> Option<Tok> {
        if !js::starts_with(src, "$$") {
            return None;
        }
        let m = self.r.ext_math_block.search(src)?;
        Some(Tok::MathBlock {
            raw: m.whole().to_vec(),
            text: js::trim(m.group_or_empty(1)).to_vec(),
        })
    }

    fn callout(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !js::starts_with(src, "> [!") {
            return Ok(None);
        }
        let r = self.r;
        let Some(m) = r.ext_callout.search(src) else {
            return Ok(None);
        };
        let title = m.group(2).map(js::trim);
        let raw_body = r.ext_callout_quote.remove_all(m.group_or_empty(3));
        let body = js::trim(&raw_body);
        // The title is a bold paragraph of its own, as GitHub and Obsidian show it.
        let content: U = match title {
            Some(t) if !t.is_empty() => {
                [js::u("**"), t.to_vec(), js::u("**\n\n"), body.to_vec()].concat()
            }
            _ => body.to_vec(),
        };
        let mut tokens = Vec::new();
        self.block_tokens(&content, &mut tokens, false)?;
        Ok(Some(Tok::Callout {
            raw: m.whole().to_vec(),
            kind: js::to_lowercase(m.group_or_empty(1)),
            tokens,
        }))
    }

    fn highlight(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !js::starts_with(src, "==") {
            return Ok(None);
        }
        let Some(m) = self.r.ext_highlight.search(src) else {
            return Ok(None);
        };
        let mut tokens = Vec::new();
        self.inline_tokens(m.group_or_empty(1), &mut tokens)?;
        Ok(Some(Tok::Highlight {
            raw: m.whole().to_vec(),
            tokens,
        }))
    }
}
