//! marked's tokenizers (`src/Tokenizer.ts`), one per method, with the same names. The `pedantic`
//! and `breaks` branches are not here (the app uses the default options: GFM on, `breaks` off,
//! `pedantic` off). Where `marked` measures or slices a string it does so by UTF-16 code units,
//! as here.

use super::js16::{self as js, U};
use super::lexer::{Lexer, Lookaheads, R};
use super::rules::{Captures, INDENT_VARIANTS};
use super::token::{Alignment, Cell, ListItem, Tok};
use super::Error;

/// The result of `def`: it is not a real token, the lexer records it in `links`.
pub(super) struct Def {
    pub raw: U,
    pub tag: U,
    pub href: U,
    pub title: U,
}

/// The `\\(punct)` pattern of `anyPunctuation`, applied as `.replace(anyPunctuation, '$1')`.
fn unescape_punctuation(l: &Lexer<'_>, s: &[u16]) -> U {
    l.r.i_any_punctuation
        .replace_all(s, |c, out| out.extend_from_slice(c.group_or_empty(1)))
}

/// `indentCodeCompensation(raw, text, rules)`.
fn indent_code_compensation(l: &Lexer<'_>, raw: &[u16], text: &[u16]) -> U {
    let Some(m) = l.r.o_indent_code_compensation.search(raw) else {
        return text.to_vec();
    };
    let indent = m.group_or_empty(1).len();
    let mut out = U::with_capacity(text.len());
    for (i, line) in text.split(|&c| c == 0x0a).enumerate() {
        if i > 0 {
            out.push(0x0a);
        }
        match l.r.o_beginning_space.search(line) {
            None => out.extend_from_slice(line),
            Some(b) => {
                if b.whole().len() >= indent {
                    out.extend_from_slice(js::tail(line, indent));
                } else {
                    out.extend_from_slice(line);
                }
            }
        }
    }
    out
}

/// `splitCells(tableRow, count)` from `helpers.ts`.
fn split_cells(l: &Lexer<'_>, line: &[u16], count: Option<usize>) -> Vec<U> {
    // Every `|` that separates cells gets a space before it, to tell it apart from an escaped one.
    let mut spaced = U::with_capacity(line.len() + 8);
    for (i, &c) in line.iter().enumerate() {
        if c == 0x7c {
            let mut escaped = false;
            let mut k = i;
            while k > 0 && line[k - 1] == 0x5c {
                escaped = !escaped;
                k -= 1;
            }
            if !escaped {
                spaced.push(0x20);
            }
        }
        spaced.push(c);
    }
    let mut cells: Vec<U> = Vec::new();
    {
        let mut start = 0;
        while let Some(p) = js::index_of_from(&spaced, &[0x20, 0x7c], start) {
            cells.push(spaced[start..p].to_vec());
            start = p + 2;
        }
        cells.push(spaced[start..].to_vec());
    }
    if js::trim(&cells[0]).is_empty() {
        cells.remove(0);
    }
    if cells.last().is_some_and(|c| js::trim(c).is_empty()) {
        cells.pop();
    }
    if let Some(n) = count.filter(|&n| n > 0) {
        if cells.len() > n {
            cells.truncate(n);
        } else {
            while cells.len() < n {
                cells.push(U::new());
            }
        }
    }
    cells
        .iter()
        .map(|c| {
            l.r.o_slash_pipe
                .replace_all(js::trim(c), |_, f| f.push(0x7c))
        })
        .collect()
}

/// `findClosingBracket(str, '()')`: -1 means nothing to do, -2 more open than closed.
fn find_closing_bracket(s: &[u16]) -> isize {
    if !s.contains(&0x29) {
        return -1;
    }
    let mut level = 0isize;
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            0x5c => i += 1,
            0x28 => level += 1,
            0x29 => {
                level -= 1;
                if level < 0 {
                    return i as isize;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if level > 0 {
        -2
    } else {
        -1
    }
}

/// `expandTabs(line, indent)`: tabs become spaces up to the next column that is a multiple of 4;
/// the column counts code points.
fn expand_tabs(line: &[u16], indent: usize) -> U {
    let mut col = indent;
    let mut out = U::with_capacity(line.len());
    for c in char::decode_utf16(line.iter().copied()) {
        match c {
            Ok('\t') => {
                let added = 4 - (col % 4);
                out.extend(std::iter::repeat_n(0x20, added));
                col += added;
            }
            Ok(c) => {
                let mut b = [0u16; 2];
                out.extend_from_slice(c.encode_utf16(&mut b));
                col += 1;
            }
            Err(e) => {
                out.push(e.unpaired_surrogate());
                col += 1;
            }
        }
    }
    out
}

/// `line.search(/[^ ]/)`.
fn first_non_space(line: &[u16]) -> Option<usize> {
    line.iter().position(|&c| c != 0x20)
}

/// `str.replace(/\t/g, '    ')`.
fn tabs_to_spaces(s: &[u16]) -> U {
    let mut out = U::with_capacity(s.len());
    for &c in s {
        if c == 0x09 {
            out.extend([0x20; 4]);
        } else {
            out.push(c);
        }
    }
    out
}

/// Whether the first code unit is one of `set`: discards, without calling `regress`, the rules
/// that cannot start there (each set is a necessary condition, read from the rule's source).
fn starts_with_any(s: &[u16], set: &[u8]) -> bool {
    s.first()
        .is_some_and(|&c| c < 0x80 && set.contains(&(c as u8)))
}

fn starts_with_digit(s: &[u16]) -> bool {
    s.first().is_some_and(|c| (0x30..=0x39).contains(c))
}

fn is_blank(s: &[u16]) -> bool {
    js::trim(s).is_empty()
}

/// The first newline in `s` followed by a line that satisfies `predicate`.
fn newline_before(s: &[u16], predicate: impl Fn(&[u16]) -> bool) -> Option<usize> {
    let mut from = 0;
    while let Some(p) = js::index_of_from(s, &[0x0a], from) {
        if predicate(js::first_line(js::tail(s, p + 1))) {
            return Some(p);
        }
        from = p + 1;
    }
    None
}

/// The part of `maskedSrc` aligned with `src`, after `l_len` characters of the opening delimiter.
fn align_masked<'t>(masked: &'t [u16], src: &[u16], l_len: i64) -> &'t [u16] {
    js::tail(
        masked,
        (masked.len() as i64 + l_len - src.len() as i64).max(0) as usize,
    )
}

/// `match[1] || match[2] || … || match[6]`: the closing delimiter that was found.
fn closing_delimiter<'t>(m: &Captures<'t>) -> Option<&'t [u16]> {
    (1..=6).filter_map(|i| m.group(i)).find(|s| !s.is_empty())
}

/// An address written out in full: the link's text is the address as it is.
fn plain_link(raw: U, href: U, text: U) -> Tok {
    Tok::Link {
        raw,
        href,
        title: U::new(),
        text: text.clone(),
        tokens: vec![Tok::Text {
            raw: text.clone(),
            text,
            tokens: None,
            escaped: false,
        }],
    }
}

impl Lexer<'_> {
    pub fn space(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b" \t\n") {
            return Ok(None);
        }
        Ok(self.r.b_newline.search(src).and_then(|c| {
            (!c.whole().is_empty()).then(|| Tok::Space {
                raw: c.whole().to_vec(),
            })
        }))
    }

    pub fn code(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b" \t") {
            return Ok(None);
        }
        let Some(c) = self.r.b_code.search(src) else {
            return Ok(None);
        };
        let text = self.r.o_code_remove_indent.remove_all(c.whole());
        Ok(Some(Tok::Code {
            raw: c.whole().to_vec(),
            text: js::rtrim(&text, 0x0a).to_vec(),
            lang: None,
        }))
    }

    pub fn fences(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b" `~") {
            return Ok(None);
        }
        let Some(c) = self.r.b_fences.search(src) else {
            return Ok(None);
        };
        let raw = c.whole();
        let text = indent_code_compensation(self, raw, c.group(3).unwrap_or(&[]));
        let lang = c.group(2).map(|l| {
            if l.is_empty() {
                U::new()
            } else {
                unescape_punctuation(self, js::trim(l))
            }
        });
        Ok(Some(Tok::Code {
            raw: raw.to_vec(),
            text,
            lang,
        }))
    }

    pub fn heading(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b" #") {
            return Ok(None);
        }
        let Some(c) = self.r.b_heading.search(src) else {
            return Ok(None);
        };
        let mut text = js::trim(c.group_or_empty(2));
        if self.r.o_ending_hash.test(text) {
            let trimmed = js::rtrim(text, 0x23);
            // CommonMark requires a space before the trailing `#`s.
            if trimmed.is_empty() || self.r.o_ending_space_char.test(trimmed) {
                text = js::trim(trimmed);
            }
        }
        let tokens = self.inline(text);
        Ok(Some(Tok::Heading {
            raw: c.whole().to_vec(),
            depth: c.group_or_empty(1).len(),
            tokens,
        }))
    }

    pub fn hr(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b" -_*") {
            return Ok(None);
        }
        Ok(self.r.b_hr.search(src).map(|c| Tok::Hr {
            raw: js::rtrim(c.whole(), 0x0a).to_vec(),
        }))
    }

    pub fn blockquote(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b" >") {
            return Ok(None);
        }
        let Some(c) = self.r.b_blockquote.search(src) else {
            return Ok(None);
        };
        self.enter()?;
        let result = self.blockquote_from(js::rtrim(c.whole(), 0x0a));
        self.leave();
        result.map(Some)
    }

    fn blockquote_from(&mut self, quote: &[u16]) -> R<Tok> {
        let r = self.r;
        let mut lines: Vec<U> = js::lines(quote).into_iter().map(<[u16]>::to_vec).collect();
        let mut raw = U::new();
        let mut text = U::new();
        let mut tokens: Vec<Tok> = Vec::new();

        while !lines.is_empty() {
            let mut in_blockquote = false;
            let mut current: Vec<&U> = Vec::new();
            let mut i = 0;
            while i < lines.len() {
                // the lines up to a continuation
                if r.o_blockquote_start.test(&lines[i]) {
                    current.push(&lines[i]);
                    in_blockquote = true;
                } else if !in_blockquote {
                    current.push(&lines[i]);
                } else {
                    break;
                }
                i += 1;
            }
            let current_raw = js::join(current.iter().map(|r| r.as_slice()));
            drop(current);
            lines.drain(..i);

            // A setext continuation starts with four spaces, so that it is not a setext.
            let setext_indented =
                r.o_blockquote_setext_replace
                    .replace_all(&current_raw, |m, f| {
                        f.extend([0x0a, 0x20, 0x20, 0x20, 0x20]);
                        f.extend_from_slice(m.group_or_empty(1));
                    });
            let current_text = r.o_blockquote_setext_replace2.remove_all(&setext_indented);
            raw = if raw.is_empty() {
                current_raw
            } else {
                [raw, vec![0x0a], current_raw].concat()
            };
            text = if text.is_empty() {
                current_text.clone()
            } else {
                [text, vec![0x0a], current_text.clone()].concat()
            };

            // The text of the blockquote is read as top-level tokens; if it is a
            // continuation, the paragraphs are merged.
            let top = self.top;
            self.top = true;
            self.block_tokens(&current_text, &mut tokens, true)?;
            self.top = top;

            if lines.is_empty() {
                break;
            }

            match tokens.last() {
                Some(Tok::Code { .. }) => break, // there is no continuation after a code block
                Some(Tok::Blockquote {
                    raw: old_raw,
                    text: old_text,
                    ..
                }) => {
                    // the continuation goes into the nested blockquote
                    let (old_raw, old_text) = (old_raw.clone(), old_text.clone());
                    let new_src = [
                        old_raw.clone(),
                        vec![0x0a],
                        js::join(lines.iter().map(Vec::as_slice)),
                    ]
                    .concat();
                    let new_token = self
                        .blockquote(&new_src)?
                        .ok_or(Error::Internal("nested blockquote"))?;
                    let (new_raw, new_text) = match &new_token {
                        Tok::Blockquote { raw, text, .. } => (raw.clone(), text.clone()),
                        _ => return Err(Error::Internal("blockquote")),
                    };
                    let last_index = tokens.len() - 1;
                    tokens[last_index] = new_token;
                    raw = [
                        js::head(&raw, raw.len().saturating_sub(old_raw.len())),
                        &new_raw[..],
                    ]
                    .concat();
                    text = [
                        js::head(&text, text.len().saturating_sub(old_text.len())),
                        &new_text[..],
                    ]
                    .concat();
                    break;
                }
                Some(Tok::List { raw: old_raw, .. }) => {
                    // the continuation goes into the nested list
                    let old_raw = old_raw.clone();
                    let new_src = [
                        old_raw.clone(),
                        vec![0x0a],
                        js::join(lines.iter().map(Vec::as_slice)),
                    ]
                    .concat();
                    let new_token = self.list(&new_src)?.ok_or(Error::Internal("nested list"))?;
                    let new_raw = new_token.raw().clone();
                    let last_index = tokens.len() - 1;
                    tokens[last_index] = new_token;
                    raw = [
                        js::head(&raw, raw.len().saturating_sub(old_raw.len())),
                        &new_raw[..],
                    ]
                    .concat();
                    text = [
                        js::head(&text, text.len().saturating_sub(old_raw.len())),
                        &new_raw[..],
                    ]
                    .concat();
                    lines = js::lines(js::tail(&new_src, new_raw.len()))
                        .into_iter()
                        .map(<[u16]>::to_vec)
                        .collect();
                }
                _ => {}
            }
        }

        Ok(Tok::Blockquote { raw, text, tokens })
    }

    pub fn list(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !(starts_with_any(src, b" *+-") || starts_with_digit(src)) {
            return Ok(None);
        }
        let Some(cap) = r.b_list.search(src) else {
            return Ok(None);
        };
        let bull = js::trim(cap.group_or_empty(1));
        let ordered = bull.len() > 1;
        let start = if ordered {
            js::parse_number(js::slice(bull, 0, -1))
        } else {
            0
        };
        // index of the bullet among `\*`, `\+`, `\-`, `\d{1,9}\.`, `\d{1,9}\)`
        let bull_index = if ordered {
            if bull.last() == Some(&0x2e) {
                3
            } else {
                4
            }
        } else {
            match bull[0] {
                0x2a => 0,
                0x2b => 1,
                _ => 2,
            }
        };
        let item_rule = &r.list_item[bull_index];

        let mut list_raw = U::new();
        let mut items: Vec<ListItem> = Vec::new();
        let mut loose = false;
        let mut ends_with_blank_line = false;
        let mut src = src;

        while !src.is_empty() {
            let mut ended_early = false;
            let Some(cap) = item_rule.search(src) else {
                break;
            };

            if r.b_hr.test(src) {
                // the list ends if the bullet was a thematic break
                break;
            }

            let mut raw = cap.whole().to_vec();
            src = js::tail(src, raw.len());

            let mut line = expand_tabs(
                js::first_line(cap.group_or_empty(2)),
                cap.group_or_empty(1).len(),
            );
            let mut next_line = js::first_line(src);
            let mut line_is_blank = is_blank(&line);

            let indent;
            let mut content: U;
            if line_is_blank {
                indent = cap.group_or_empty(1).len() + 1;
                content = U::new();
            } else {
                let r0 = first_non_space(&line).map_or(-1isize, |p| p as isize);
                // an indented code block (more than 4 spaces) counts as an indent of one
                let r1 = if r0 > 4 { 1 } else { r0 };
                content = js::tail(&line, r1.max(0) as usize).to_vec();
                indent = (r1 + cap.group_or_empty(1).len() as isize).max(0) as usize;
            }

            if line_is_blank && r.o_blank_line.test(next_line) {
                // items begin with at most one blank line
                raw.extend_from_slice(next_line);
                raw.push(0x0a);
                src = js::tail(src, next_line.len() + 1);
                ended_early = true;
            }

            if !ended_early {
                let n = indent.saturating_sub(1).min(INDENT_VARIANTS - 1);
                let next_bullet = &r.next_bullet[n];
                let indented_hr = &r.indented_hr[n];
                let fences_start = &r.fences_start[n];
                let heading_start = &r.heading_start[n];
                let html_start = &r.html_start[n];
                let blockquote_start = &r.blockquote_start[n];

                // the following lines that belong to the item
                while !src.is_empty() {
                    let raw_line = js::first_line(src);
                    next_line = raw_line;
                    let untabbed = tabs_to_spaces(next_line);

                    if fences_start.test(next_line)
                        || heading_start.test(next_line)
                        || html_start.test(next_line)
                        || blockquote_start.test(next_line)
                        || next_bullet.test(next_line)
                        || indented_hr.test(next_line)
                    {
                        break;
                    }

                    let enough = first_non_space(&untabbed).is_some_and(|p| p >= indent);
                    if enough || is_blank(next_line) {
                        // remove the indent, if possible
                        content.push(0x0a);
                        content.extend_from_slice(js::tail(&untabbed, indent));
                    } else {
                        // not enough indent
                        if line_is_blank {
                            break;
                        }
                        // paragraph continuation, unless the previous line was another block
                        if first_non_space(&line).is_some_and(|p| p >= 4) {
                            break;
                        }
                        if fences_start.test(&line)
                            || heading_start.test(&line)
                            || indented_hr.test(&line)
                        {
                            break;
                        }
                        content.push(0x0a);
                        content.extend_from_slice(next_line);
                    }

                    line_is_blank = is_blank(next_line);
                    raw.extend_from_slice(raw_line);
                    raw.push(0x0a);
                    src = js::tail(src, raw_line.len() + 1);
                    line = js::tail(&untabbed, indent).to_vec();
                }
            }

            if !loose {
                // If the previous item ended with a blank line, the list is loose.
                if ends_with_blank_line {
                    loose = true;
                } else if r.o_double_blank_line.test(&raw) {
                    ends_with_blank_line = true;
                }
            }

            let task = r.o_list_is_task.test(&content);
            list_raw.extend_from_slice(&raw);
            items.push(ListItem {
                raw,
                task,
                checked: None,
                text: content,
                tokens: Vec::new(),
            });
        }

        // The newlines at the end of the last item are not consumed.
        let Some(last_item) = items.last_mut() else {
            return Ok(None);
        };
        last_item.raw = js::trim_end(&last_item.raw).to_vec();
        last_item.text = js::trim_end(&last_item.text).to_vec();
        let list_raw = js::trim_end(&list_raw).to_vec();

        // Child tokens are read at the end, because the trimmed last item was needed first.
        for item in &mut items {
            self.top = false;
            let mut children = Vec::new();
            let source = item.text.clone();
            self.block_tokens(&source, &mut children, false)?;
            item.tokens = children;
            if item.task {
                // Remove the checkbox from the text.
                item.text = r.o_list_replace_task.remove_all(&item.text);
                if let Some(Tok::Text { raw, text, .. } | Tok::Paragraph { raw, text, .. }) =
                    item.tokens.first_mut()
                {
                    *raw = r.o_list_replace_task.remove_all(raw);
                    *text = r.o_list_replace_task.remove_all(text);
                }
                if matches!(
                    item.tokens.first(),
                    Some(Tok::Text { .. } | Tok::Paragraph { .. })
                ) {
                    for i in (0..self.queue.len()).rev() {
                        if r.o_list_is_task.test(&self.queue[i].0) {
                            self.queue[i].0 = r.o_list_replace_task.remove_all(&self.queue[i].0);
                            break;
                        }
                    }
                }

                if let Some(checkbox) = r.o_list_task_checkbox.search(&item.raw) {
                    let is_checked = checkbox.whole() != js::u("[ ]").as_slice();
                    let raw_checkbox: U = [checkbox.whole(), &[0x20][..]].concat();
                    item.checked = Some(is_checked);
                    let checkbox_tok = Tok::Checkbox {
                        raw: raw_checkbox.clone(),
                        checked: is_checked,
                    };
                    if loose {
                        let first_token = match item.tokens.first_mut() {
                            Some(Tok::Paragraph {
                                raw, text, tokens, ..
                            }) => Some((raw, text, *tokens)),
                            Some(Tok::Text {
                                raw,
                                text,
                                tokens: Some(t),
                                ..
                            }) => Some((raw, text, *t)),
                            _ => None,
                        };
                        if let Some((raw, text, id)) = first_token {
                            *raw = [&raw_checkbox[..], &raw[..]].concat();
                            *text = [&raw_checkbox[..], &text[..]].concat();
                            self.lists[id].insert(0, checkbox_tok);
                        } else {
                            let id = self.new_list(vec![checkbox_tok]);
                            item.tokens.insert(
                                0,
                                Tok::Paragraph {
                                    raw: raw_checkbox.clone(),
                                    text: raw_checkbox,
                                    tokens: id,
                                },
                            );
                        }
                    } else {
                        item.tokens.insert(0, checkbox_tok);
                    }
                }
            }

            if !loose {
                // The list is loose if a space has more than one newline.
                let has_multiple_line_breaks = item
                    .tokens
                    .iter()
                    .filter(|t| matches!(t, Tok::Space { .. }))
                    .any(|t| r.o_any_line.test(t.raw()));
                loose = has_multiple_line_breaks;
            }
        }

        // If the list is loose, all its items are.
        if loose {
            for item in &mut items {
                for t in &mut item.tokens {
                    if let Tok::Text {
                        raw,
                        text,
                        tokens: Some(id),
                        ..
                    } = t
                    {
                        *t = Tok::Paragraph {
                            raw: std::mem::take(raw),
                            text: std::mem::take(text),
                            tokens: *id,
                        };
                    }
                }
            }
        }

        Ok(Some(Tok::List {
            raw: list_raw,
            ordered,
            start,
            items,
        }))
    }

    pub fn html(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b" <") {
            return Ok(None);
        }
        Ok(self.r.b_html.search(src).map(|c| Tok::Html {
            raw: c.whole().to_vec(),
            text: c.whole().to_vec(),
        }))
    }

    pub fn def(&mut self, src: &[u16]) -> R<Option<Def>> {
        if !starts_with_any(src, b" [") {
            return Ok(None);
        }
        let Some(c) = self.r.b_def.search(src) else {
            return Ok(None);
        };
        let tag = {
            let lowercased = js::to_lowercase(c.group_or_empty(1));
            self.r
                .o_multiple_space_global
                .replace_all(&lowercased, |_, f| f.push(0x20))
        };
        let href = match c.group(2).filter(|h| !h.is_empty()) {
            Some(h) => {
                let without_brackets = match self.r.o_href_brackets.search(h) {
                    Some(m) => m.group_or_empty(1).to_vec(),
                    None => h.to_vec(),
                };
                unescape_punctuation(self, &without_brackets)
            }
            None => U::new(),
        };
        let title = match c.group(3).filter(|t| !t.is_empty()) {
            Some(t) => unescape_punctuation(self, js::slice(t, 1, t.len() as isize - 1)),
            None => U::new(),
        };
        Ok(Some(Def {
            raw: c.whole().to_vec(),
            tag,
            href,
            title,
        }))
    }

    pub fn table(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        // The second line must be the delimiter row: after at most three spaces, `|`, `:` or `-`.
        match js::position(src, 0x0a) {
            None => return Ok(None),
            Some(p) => {
                let second = js::tail(src, p + 1);
                let spaces = second.iter().take(3).take_while(|&&c| c == 0x20).count();
                if !starts_with_any(js::tail(second, spaces), b"|:-") {
                    return Ok(None);
                }
            }
        }
        let Some(c) = r.b_table.search(src) else {
            return Ok(None);
        };
        if !r.o_table_delimiter.test(c.group_or_empty(2)) {
            // the delimiter row must have a `|` or a `:`, otherwise it is a setext
            return Ok(None);
        }

        let headers = split_cells(self, c.group_or_empty(1), None);
        let align_row = r.o_table_align_chars.remove_all(c.group_or_empty(2));
        let alignments: Vec<&[u16]> = align_row.split(|&x| x == 0x7c).collect();
        let lines: Vec<U> = match c.group(3) {
            Some(g) if !js::trim(g).is_empty() => {
                // `replace(tableRowBlankLine, '')`, without `g`: only the first match
                let cleaned = match r.o_table_row_blank_line.search(g) {
                    Some(m) => [&g[..m.start()], &g[m.end()..]].concat(),
                    None => g.to_vec(),
                };
                cleaned.split(|&x| x == 0x0a).map(<[u16]>::to_vec).collect()
            }
            _ => Vec::new(),
        };
        self.table_from(c.whole(), headers, &alignments, lines)
    }

    fn table_from(
        &mut self,
        raw: &[u16],
        headers: Vec<U>,
        alignments: &[&[u16]],
        lines: Vec<U>,
    ) -> R<Option<Tok>> {
        let r = self.r;
        if headers.len() != alignments.len() {
            // header and alignment must have the same number of columns
            return Ok(None);
        }
        let mut align: Vec<Option<Alignment>> = Vec::new();
        for a in alignments {
            align.push(if r.o_table_align_right.test(a) {
                Some(Alignment::Right)
            } else if r.o_table_align_center.test(a) {
                Some(Alignment::Center)
            } else if r.o_table_align_left.test(a) {
                Some(Alignment::Left)
            } else {
                None
            });
        }

        let mut header = Vec::new();
        for (i, h) in headers.iter().enumerate() {
            header.push(Cell {
                tokens: self.inline(h),
                header: true,
                align: align[i],
            });
        }
        let mut rows = Vec::new();
        for line in &lines {
            let cells = split_cells(self, line, Some(header.len()));
            let mut v = Vec::new();
            for (i, cell) in cells.iter().enumerate() {
                v.push(Cell {
                    tokens: self.inline(cell),
                    header: false,
                    align: align.get(i).copied().flatten(),
                });
            }
            rows.push(v);
        }
        Ok(Some(Tok::Table {
            raw: raw.to_vec(),
            header,
            rows,
        }))
    }

    pub fn lheading(
        &mut self,
        src: &[u16],
        offset: usize,
        lookaheads: &mut Lookaheads,
    ) -> R<Option<Tok>> {
        // A line with `=` or `-` after at most three spaces is needed, before the first blank line.
        let setext_underline = lookaheads.setext_underline.at_or_after(offset, || {
            newline_before(src, |line| {
                let spaces = line.iter().take(3).take_while(|&&c| c == 0x20).count();
                starts_with_any(js::tail(line, spaces), b"=-")
            })
        });
        if setext_underline == usize::MAX
            || lookaheads.blank_line.at_or_after(offset, || {
                newline_before(src, |line| line.iter().all(|&c| c == 0x20 || c == 0x09))
            }) < setext_underline
        {
            return Ok(None);
        }
        let Some(c) = self.r.b_lheading.search(src) else {
            return Ok(None);
        };
        let text = js::trim(c.group_or_empty(1));
        let tokens = self.inline(text);
        Ok(Some(Tok::Heading {
            raw: c.whole().to_vec(),
            depth: if c.group_or_empty(2).first() == Some(&0x3d) {
                1
            } else {
                2
            },
            tokens,
        }))
    }

    pub fn paragraph(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let Some(c) = self.r.b_paragraph.search(src) else {
            return Ok(None);
        };
        let g1 = c.group_or_empty(1);
        let text = if g1.last() == Some(&0x0a) {
            js::slice(g1, 0, -1)
        } else {
            g1
        };
        let tokens = self.inline(text);
        Ok(Some(Tok::Paragraph {
            raw: c.whole().to_vec(),
            text: text.to_vec(),
            tokens,
        }))
    }

    pub fn text(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let Some(c) = self.r.b_text.search(src) else {
            return Ok(None);
        };
        let tokens = self.inline(c.whole());
        Ok(Some(Tok::Text {
            raw: c.whole().to_vec(),
            text: c.whole().to_vec(),
            tokens: Some(tokens),
            escaped: false,
        }))
    }

    pub fn escape(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b"\\") {
            return Ok(None);
        }
        Ok(self.r.i_escape.search(src).map(|c| Tok::Escape {
            raw: c.whole().to_vec(),
            text: c.group_or_empty(1).to_vec(),
        }))
    }

    pub fn tag(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !starts_with_any(src, b"<") {
            return Ok(None);
        }
        let Some(c) = r.i_tag.search(src) else {
            return Ok(None);
        };
        let whole = c.whole();
        if !self.in_link && r.o_start_a_tag.test(whole) {
            self.in_link = true;
        } else if self.in_link && r.o_end_a_tag.test(whole) {
            self.in_link = false;
        }
        if !self.in_raw_block && r.o_start_pre_script_tag.test(whole) {
            self.in_raw_block = true;
        } else if self.in_raw_block && r.o_end_pre_script_tag.test(whole) {
            self.in_raw_block = false;
        }
        Ok(Some(Tok::Html {
            raw: whole.to_vec(),
            text: whole.to_vec(),
        }))
    }

    pub fn link(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !starts_with_any(src, b"![") {
            return Ok(None);
        }
        let Some(c) = r.i_link.search(src) else {
            return Ok(None);
        };
        let mut cap0 = c.whole().to_vec();
        let cap1 = c.group_or_empty(1);
        let mut cap2 = c.group_or_empty(2).to_vec();
        let mut cap3: Option<U> = c.group(3).map(<[u16]>::to_vec);
        let trimmed_url = js::trim(&cap2);
        if r.o_start_angle_bracket.test(trimmed_url) {
            // CommonMark requires angle brackets to come in pairs
            if !r.o_end_angle_bracket.test(trimmed_url) {
                return Ok(None);
            }
            // the closing angle bracket cannot be escaped
            let without_backslashes = js::rtrim(js::slice(trimmed_url, 0, -1), 0x5c);
            if (trimmed_url.len() - without_backslashes.len()).is_multiple_of(2) {
                return Ok(None);
            }
        } else {
            // look for the closing parenthesis
            let closing = find_closing_bracket(&cap2);
            if closing == -2 {
                // more open than closed
                return Ok(None);
            }
            if closing > -1 {
                let start = if cap0.first() == Some(&0x21) { 5 } else { 4 };
                let length = start + cap1.len() + closing as usize;
                cap2 = js::head(&cap2, closing as usize).to_vec();
                cap0 = js::trim(js::head(&cap0, length)).to_vec();
                cap3 = Some(U::new());
            }
        }
        let mut href: &[u16] = &cap2;
        let raw_title: U = match &cap3 {
            Some(t) if !t.is_empty() => js::slice(t, 1, -1).to_vec(),
            _ => U::new(),
        };
        href = js::trim(href);
        if r.o_start_angle_bracket.test(href) {
            href = js::slice(href, 1, -1);
        }
        let href = if href.is_empty() {
            U::new()
        } else {
            unescape_punctuation(self, href)
        };
        let title = if raw_title.is_empty() {
            U::new()
        } else {
            unescape_punctuation(self, &raw_title)
        };
        let is_image = cap0.first() == Some(&0x21);
        Ok(Some(self.output_link(cap1, href, title, cap0, is_image)?))
    }

    /// `outputLink(cap, link, raw, lexer, rules)`.
    fn output_link(&mut self, cap1: &[u16], href: U, title: U, raw: U, is_image: bool) -> R<Tok> {
        let text = self
            .r
            .o_output_link_replace
            .replace_all(cap1, |m, f| f.extend_from_slice(m.group_or_empty(1)));
        self.in_link = true;
        let mut tokens = Vec::new();
        let result = self.inline_tokens(&text, &mut tokens);
        self.in_link = false;
        result?;
        Ok(if is_image {
            Tok::Image {
                raw,
                href,
                title,
                text,
                tokens,
            }
        } else {
            Tok::Link {
                raw,
                href,
                title,
                text,
                tokens,
            }
        })
    }

    pub fn reflink(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !starts_with_any(src, b"![") {
            return Ok(None);
        }
        let cap: Option<Captures<'_>> = r.i_reflink.search(src).or_else(|| r.i_nolink.search(src));
        let Some(c) = cap else {
            return Ok(None);
        };
        let base = c
            .group(2)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| c.group_or_empty(1));
        let collapsed = r
            .o_multiple_space_global
            .replace_all(base, |_, f| f.push(0x20));
        let key = js::to_lowercase(&collapsed);
        let Some(def) = self.links.get(&key) else {
            let text = js::head(c.whole(), 1).to_vec();
            return Ok(Some(Tok::Text {
                raw: text.clone(),
                text,
                tokens: None,
                escaped: false,
            }));
        };
        let (href, title) = (def.href.clone(), def.title.clone());
        let is_image = c.whole().first() == Some(&0x21);
        Ok(Some(self.output_link(
            c.group_or_empty(1),
            href,
            title,
            c.whole().to_vec(),
            is_image,
        )?))
    }

    pub fn em_strong(&mut self, src: &[u16], masked: &[u16], prev: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !starts_with_any(src, b"*_") {
            return Ok(None);
        }
        let Some(m) = r.i_em_strong_ldelim.search(src) else {
            return Ok(None);
        };
        if !m.is_truthy(1) && !m.is_truthy(2) && !m.is_truthy(3) && !m.is_truthy(4) {
            return Ok(None);
        }
        // `_` cannot sit between two alphanumerics (\p{L}\p{N}: non-English alphabets too)
        if m.is_truthy(4) && r.o_unicode_alpha_numeric.test(prev) {
            return Ok(None);
        }
        let next_char = if m.is_truthy(1) {
            m.group_or_empty(1)
        } else {
            m.group_or_empty(3)
        };
        if next_char.is_empty() || prev.is_empty() || r.i_punctuation.test(prev) {
            let l_len = js::code_point_count(m.whole()) as i64 - 1;
            let mut delim_total = l_len;
            let mut mid_delim_total = 0i64;
            let rdelim = if m.whole().first() == Some(&0x2a) {
                &r.i_em_strong_rdelim_ast
            } else {
                &r.i_em_strong_rdelim_und
            };
            let aligned = align_masked(masked, src, l_len);

            let mut last_index = 0;
            while let Some(f) = rdelim.exec(aligned, last_index) {
                last_index = f.end();
                let Some(r_delim) = closing_delimiter(&f) else {
                    continue; // a lone `*` inside `__abc*abc__`
                };
                let mut r_len = js::code_point_count(r_delim) as i64;

                if f.is_truthy(3) || f.is_truthy(4) {
                    // another opening delimiter
                    delim_total += r_len;
                    continue;
                } else if (f.is_truthy(5) || f.is_truthy(6))
                    && l_len % 3 != 0
                    && (l_len + r_len) % 3 == 0
                {
                    // CommonMark rules 9-10
                    mid_delim_total += r_len;
                    continue;
                }

                delim_total -= r_len;
                if delim_total > 0 {
                    continue; // closing delimiters are missing
                }

                // Extra characters are removed: `*a***` → `*a*`.
                r_len = r_len.min(r_len + delim_total + mid_delim_total);
                let last_char_len = js::first_code_point_len(f.whole()) as i64;
                let until = l_len + f.start() as i64 + last_char_len + r_len;
                let raw = js::slice(src, 0, until as isize).to_vec();

                // `em` if the smaller delimiter has an odd number of characters.
                if l_len.min(r_len) % 2 != 0 {
                    let text = js::slice(&raw, 1, -1).to_vec();
                    let tokens = self.inline_children(&text)?;
                    return Ok(Some(Tok::Em { raw, text, tokens }));
                }
                let text = js::slice(&raw, 2, -2).to_vec();
                let tokens = self.inline_children(&text)?;
                return Ok(Some(Tok::Strong { raw, text, tokens }));
            }
        }
        Ok(None)
    }

    /// `this.lexer.inlineTokens(text)`: a new list, filled at once.
    pub fn inline_children(&mut self, text: &[u16]) -> R<Vec<Tok>> {
        let mut tokens = Vec::new();
        self.inline_tokens(text, &mut tokens)?;
        Ok(tokens)
    }

    pub fn codespan(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !starts_with_any(src, b"`") {
            return Ok(None);
        }
        let Some(c) = r.i_code.search(src) else {
            return Ok(None);
        };
        let mut text: U = c
            .group_or_empty(2)
            .iter()
            .map(|&x| if x == 0x0a { 0x20 } else { x })
            .collect();
        let has_non_space = r.o_non_space_char.test(&text);
        let has_side_spaces =
            r.o_starting_space_char.test(&text) && r.o_ending_space_char.test(&text);
        if has_non_space && has_side_spaces {
            text = js::slice(&text, 1, text.len() as isize - 1).to_vec();
        }
        Ok(Some(Tok::Codespan {
            raw: c.whole().to_vec(),
            text,
        }))
    }

    pub fn br(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b" \\") {
            return Ok(None);
        }
        Ok(self.r.i_br.search(src).map(|c| Tok::Br {
            raw: c.whole().to_vec(),
        }))
    }

    pub fn del(&mut self, src: &[u16], masked: &[u16], prev: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        if !starts_with_any(src, b"~") {
            return Ok(None);
        }
        let Some(m) = r.i_del_ldelim.search(src) else {
            return Ok(None);
        };
        let next_char = m.group_or_empty(1);
        if next_char.is_empty() || prev.is_empty() || r.i_punctuation.test(prev) {
            let l_len = js::code_point_count(m.whole()) as i64 - 1;
            let mut delim_total = l_len;
            let aligned = align_masked(masked, src, l_len);

            let mut last_index = 0;
            while let Some(f) = r.i_del_rdelim.exec(aligned, last_index) {
                last_index = f.end();
                let Some(r_delim) = closing_delimiter(&f) else {
                    continue;
                };
                let mut r_len = js::code_point_count(r_delim) as i64;
                if r_len != l_len {
                    continue;
                }
                if f.is_truthy(3) || f.is_truthy(4) {
                    delim_total += r_len;
                    continue;
                }
                delim_total -= r_len;
                if delim_total > 0 {
                    continue;
                }
                r_len = r_len.min(r_len + delim_total);
                let last_char_len = js::first_code_point_len(f.whole()) as i64;
                let until = l_len + f.start() as i64 + last_char_len + r_len;
                let raw = js::slice(src, 0, until as isize).to_vec();
                let text = js::slice(&raw, l_len as isize, -(l_len as isize)).to_vec();
                let tokens = self.inline_children(&text)?;
                return Ok(Some(Tok::Del { raw, text, tokens }));
            }
        }
        Ok(None)
    }

    pub fn autolink(&mut self, src: &[u16]) -> R<Option<Tok>> {
        if !starts_with_any(src, b"<") {
            return Ok(None);
        }
        let Some(c) = self.r.i_autolink.search(src) else {
            return Ok(None);
        };
        let text = c.group_or_empty(1).to_vec();
        let href = if c.group(2) == Some(&[0x40][..]) {
            [js::u("mailto:"), text.clone()].concat()
        } else {
            text.clone()
        };
        Ok(Some(plain_link(c.whole().to_vec(), href, text)))
    }

    pub fn url(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let r = self.r;
        let Some(c) = r.i_url.search(src) else {
            return Ok(None);
        };
        let (text, href, raw);
        if c.group(2) == Some(&[0x40][..]) {
            text = c.whole().to_vec();
            href = [js::u("mailto:"), text.clone()].concat();
            raw = c.whole().to_vec();
        } else {
            // the path of the extended address is checked
            let mut cap0 = c.whole().to_vec();
            loop {
                let previous = cap0.clone();
                cap0 = r
                    .i_backpedal
                    .search(&previous)
                    .map(|m| m.whole().to_vec())
                    .unwrap_or_default();
                if previous == cap0 {
                    break;
                }
            }
            text = cap0.clone();
            href = if c.group(1) == Some(&js::u("www.")[..]) {
                [js::u("http://"), cap0.clone()].concat()
            } else {
                cap0.clone()
            };
            raw = cap0;
        }
        Ok(Some(plain_link(raw, href, text)))
    }

    pub fn inline_text(&mut self, src: &[u16]) -> R<Option<Tok>> {
        let escaped = self.in_raw_block;
        // The `inline.text` rule is handwritten (`handwritten`), with the equality test against `regress`.
        Ok(super::handwritten::inline_text_end(src).map(|n| Tok::Text {
            raw: src[..n].to_vec(),
            text: src[..n].to_vec(),
            tokens: None,
            escaped,
        }))
    }
}
