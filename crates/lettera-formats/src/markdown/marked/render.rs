//! marked's parser and renderer (`src/Parser.ts`, `src/Renderer.ts`, `src/TextRenderer.ts`)
//! with Lettera's overrides (`code`, `listitem`, `list` and the renderers of the extensions, in
//! `src/lib/markdown.ts`). The output is a UTF-16 string, as in JavaScript.

use std::collections::HashMap;

use super::js16::{self as js, U};
use super::lexer::{MAX_DEPTH, R};
use super::rules::Rules;
use super::token::{Alignment, Cell, ListItem, Tok};
use super::Error;

/// `escapeHtmlEntities(html, encode)` of `helpers.ts`. With `encode` every `&` becomes `&amp;`;
/// without it, the entities already written (`&amp;`, `&#39;`, `&#x41;`) stay as they are.
pub(super) fn escape_entities(s: &[u16], encode: bool, out: &mut U) {
    for (i, &c) in s.iter().enumerate() {
        match c {
            0x3c => out.extend(js::u("&lt;")),
            0x3e => out.extend(js::u("&gt;")),
            0x22 => out.extend(js::u("&quot;")),
            0x27 => out.extend(js::u("&#39;")),
            0x26 if encode || !is_entity(&s[i + 1..]) => out.extend(js::u("&amp;")),
            c => out.push(c),
        }
    }
}

/// Whether what follows a `&` is an entity: `(#\d{1,7}|#[Xx][a-fA-F0-9]{1,6}|\w+);`.
fn is_entity(rest: &[u16]) -> bool {
    fn is_digit(c: u16) -> bool {
        (0x30..=0x39).contains(&c)
    }
    fn is_hex_digit(c: u16) -> bool {
        is_digit(c) || (0x41..=0x46).contains(&c) || (0x61..=0x66).contains(&c)
    }
    fn is_word(c: u16) -> bool {
        is_digit(c) || (0x41..=0x5a).contains(&c) || (0x61..=0x7a).contains(&c) || c == 0x5f
    }
    let digits = |ok: fn(u16) -> bool, max: usize, from: usize| {
        let n = rest
            .get(from..)
            .unwrap_or(&[])
            .iter()
            .take_while(|&&c| ok(c))
            .count();
        (1..=max).contains(&n) && rest.get(from + n) == Some(&0x3b)
    };
    (rest.first() == Some(&0x23) && digits(is_digit, 7, 1))
        || (rest.first() == Some(&0x23)
            && matches!(rest.get(1), Some(0x58 | 0x78))
            && digits(is_hex_digit, 6, 2))
        || {
            let n = rest.iter().take_while(|&&c| is_word(c)).count();
            n >= 1 && rest.get(n) == Some(&0x3b)
        }
}

/// `escapeHtml` of `src/lib/html-content.ts`: always with `&`.
fn escape_html(s: &[u16], out: &mut U) {
    escape_entities(s, true, out);
}

/// `cleanUrl(href)`: `encodeURI(href).replace(/%25/g, '%')`, or `None` if `href` cannot be encoded.
fn clean_url(href: &[u16]) -> Option<U> {
    let encoded = js::encode_uri(href)?;
    let mut out = U::with_capacity(encoded.len());
    let mut i = 0;
    while i < encoded.len() {
        if encoded[i..].starts_with(&[0x25, 0x32, 0x35]) {
            out.push(0x25);
            i += 3;
        } else {
            out.push(encoded[i]);
            i += 1;
        }
    }
    Some(out)
}

fn s(out: &mut U, text: &str) {
    out.extend(text.encode_utf16());
}

pub(super) struct Parser<'a> {
    lists: &'a [Vec<Tok>],
    r: &'a Rules,
    /// `footnoteLabelIndex`: the number shown for each label, in order of appearance.
    footnotes: HashMap<U, usize>,
    depth: usize,
}

impl<'a> Parser<'a> {
    pub fn new(lists: &'a [Vec<Tok>], r: &'a Rules) -> Self {
        Parser {
            lists,
            r,
            footnotes: HashMap::new(),
            depth: 0,
        }
    }

    fn enter(&mut self) -> R<()> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(Error::TooDeeplyNested);
        }
        Ok(())
    }

    /// `footnoteDisplayIndex(label)`.
    fn footnote_index(&mut self, label: &[u16]) -> usize {
        let next = self.footnotes.len() + 1;
        *self.footnotes.entry(label.to_vec()).or_insert(next)
    }

    /// `Parser.parse(tokens)`.
    pub fn parse(&mut self, tokens: &[Tok], out: &mut U) -> R<()> {
        self.enter()?;
        let lists = self.lists;
        for tok in tokens {
            match tok {
                Tok::Space { .. } | Tok::Def { .. } => {}
                Tok::Hr { .. } => s(out, "<hr>\n"),
                Tok::Heading { depth, tokens, .. } => {
                    s(out, &format!("<h{depth}>"));
                    self.parse_inline(&lists[*tokens], out, false)?;
                    s(out, &format!("</h{depth}>\n"));
                }
                Tok::Code { text, lang, .. } => self.code(text, lang.as_deref(), out),
                Tok::Table { header, rows, .. } => self.table(header, rows, out)?,
                Tok::Blockquote { tokens, .. } => {
                    s(out, "<blockquote>\n");
                    self.parse(tokens, out)?;
                    s(out, "</blockquote>\n");
                }
                Tok::List {
                    ordered,
                    start,
                    items,
                    ..
                } => self.list(*ordered, *start, items, out)?,
                Tok::Checkbox { checked, .. } => self.checkbox(*checked, out),
                Tok::Html { text, .. } => out.extend_from_slice(text),
                // The editor's image is a block: inside a <p> it would leave an empty paragraph above itself.
                Tok::Paragraph { tokens, .. } if only_images(&lists[*tokens]) => {
                    self.parse_inline(&lists[*tokens], out, false)?;
                    s(out, "\n");
                }
                Tok::Paragraph { tokens, .. } => {
                    s(out, "<p>");
                    self.parse_inline(&lists[*tokens], out, false)?;
                    s(out, "</p>\n");
                }
                Tok::Text {
                    text,
                    tokens,
                    escaped,
                    ..
                } => self.text(text, *tokens, *escaped, out)?,
                // Lettera's extensions.
                Tok::Callout { kind, tokens, .. } => {
                    let mut body = U::new();
                    self.parse(tokens, &mut body)?;
                    if body.is_empty() {
                        s(&mut body, "<p></p>");
                    }
                    s(
                        out,
                        r#"<div data-type="callout" class="lettera-callout" data-callout-type=""#,
                    );
                    out.extend_from_slice(kind);
                    s(out, "\">");
                    out.extend(body);
                    s(out, "</div>\n");
                }
                Tok::MathBlock { text, .. } => {
                    s(
                        out,
                        r#"<div data-type="math-block" class="lettera-math-block">"#,
                    );
                    escape_html(text, out);
                    s(out, "</div>\n");
                }
                Tok::FootnoteDef { label, tokens, .. } => {
                    let index = self.footnote_index(label);
                    s(
                        out,
                        r#"<div data-footnote-content data-footnote-id="fn-loaded-"#,
                    );
                    escape_html(label, out);
                    s(
                        out,
                        &format!(
                            r#"" class="lettera-footnote-content"><span class="lettera-footnote-back">{index}. </span><span class="lettera-footnote-text">"#
                        ),
                    );
                    self.parse_inline(tokens, out, false)?;
                    s(out, "</span></div>\n");
                }
                Tok::LayoutRow { tokens, .. } => {
                    s(out, r#"<div data-type="layout-row">"#);
                    self.parse(tokens, out)?;
                    s(out, "</div>\n");
                }
                Tok::LayoutColumn { width, tokens, .. } => {
                    s(out, r#"<div data-type="layout-column""#);
                    if !width.is_empty() {
                        s(out, " data-width=\"");
                        out.extend_from_slice(width);
                        s(out, "\"");
                    }
                    s(out, ">");
                    self.parse(tokens, out)?;
                    s(out, "</div>\n");
                }
                // An inline token at block level: marked throws "Token with … was not found".
                other => return Err(Error::UnknownToken(token_name(other))),
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// `Parser.parseInline(tokens, renderer)`: with `as_text` the renderer is the `TextRenderer`
    /// (the text of an image's `alt` attribute).
    pub fn parse_inline(&mut self, tokens: &[Tok], out: &mut U, as_text: bool) -> R<()> {
        self.enter()?;
        for tok in tokens {
            match tok {
                // The extensions always go through the normal renderer.
                Tok::Highlight { tokens, .. } => {
                    s(out, "<mark>");
                    self.parse_inline(tokens, out, false)?;
                    s(out, "</mark>");
                }
                Tok::Superscript { text, .. } => {
                    s(out, "<sup>");
                    escape_html(text, out);
                    s(out, "</sup>");
                }
                Tok::Subscript { text, .. } => {
                    s(out, "<sub>");
                    escape_html(text, out);
                    s(out, "</sub>");
                }
                Tok::MathInline { text, .. } => {
                    s(
                        out,
                        r#"<span data-type="math-inline" class="lettera-math-inline">"#,
                    );
                    escape_html(text, out);
                    s(out, "</span>");
                }
                Tok::FootnoteRef { label, .. } => {
                    let index = self.footnote_index(label);
                    s(
                        out,
                        r#"<sup data-footnote-ref data-footnote-id="fn-loaded-"#,
                    );
                    escape_html(label, out);
                    s(
                        out,
                        &format!("\" class=\"lettera-footnote-ref\">{index}</sup>"),
                    );
                }
                Tok::Variable { key, .. } => {
                    s(out, r#"<span data-type="variable" data-key=""#);
                    escape_html(key, out);
                    s(out, "\"></span>");
                }
                // `escape`, `html`, `text`: in the TextRenderer only the text.
                Tok::Escape { text, .. } => {
                    if as_text {
                        out.extend_from_slice(text);
                    } else {
                        escape_entities(text, false, out);
                    }
                }
                Tok::Html { text, .. } => out.extend_from_slice(text),
                Tok::Text {
                    text,
                    tokens,
                    escaped,
                    ..
                } => {
                    if as_text {
                        out.extend_from_slice(text);
                    } else {
                        self.text(text, *tokens, *escaped, out)?;
                    }
                }
                Tok::Link {
                    href,
                    title,
                    text,
                    tokens,
                    ..
                } => {
                    if as_text {
                        out.extend_from_slice(text);
                    } else {
                        let mut body = U::new();
                        self.parse_inline(tokens, &mut body, false)?;
                        match clean_url(href) {
                            None => out.extend(body),
                            Some(h) => {
                                s(out, "<a href=\"");
                                out.extend(h);
                                s(out, "\"");
                                if !title.is_empty() {
                                    s(out, " title=\"");
                                    escape_entities(title, false, out);
                                    s(out, "\"");
                                }
                                s(out, ">");
                                out.extend(body);
                                s(out, "</a>");
                            }
                        }
                    }
                }
                Tok::Image {
                    href,
                    title,
                    text,
                    tokens,
                    ..
                } => {
                    if as_text {
                        out.extend_from_slice(text);
                    } else {
                        let mut alt = U::new();
                        self.parse_inline(tokens, &mut alt, true)?;
                        match clean_url(href) {
                            None => escape_entities(&alt, false, out),
                            Some(h) => {
                                s(out, "<img src=\"");
                                out.extend(h);
                                s(out, "\" alt=\"");
                                escape_entities(&alt, false, out);
                                s(out, "\"");
                                if !title.is_empty() {
                                    s(out, " title=\"");
                                    escape_entities(title, false, out);
                                    s(out, "\"");
                                }
                                s(out, ">");
                            }
                        }
                    }
                }
                Tok::Checkbox { raw, checked, .. } => {
                    if as_text {
                        out.extend_from_slice(raw);
                    } else {
                        self.checkbox(*checked, out);
                    }
                }
                Tok::Strong { text, tokens, .. } => {
                    if as_text {
                        out.extend_from_slice(text);
                    } else {
                        s(out, "<strong>");
                        self.parse_inline(tokens, out, false)?;
                        s(out, "</strong>");
                    }
                }
                Tok::Em { text, tokens, .. } => {
                    if as_text {
                        out.extend_from_slice(text);
                    } else {
                        s(out, "<em>");
                        self.parse_inline(tokens, out, false)?;
                        s(out, "</em>");
                    }
                }
                Tok::Codespan { text, .. } => {
                    if as_text {
                        out.extend_from_slice(text);
                    } else {
                        s(out, "<code>");
                        escape_entities(text, true, out);
                        s(out, "</code>");
                    }
                }
                Tok::Br { .. } => {
                    if !as_text {
                        s(out, "<br>");
                    }
                }
                Tok::Del { text, tokens, .. } => {
                    if as_text {
                        out.extend_from_slice(text);
                    } else {
                        s(out, "<del>");
                        self.parse_inline(tokens, out, false)?;
                        s(out, "</del>");
                    }
                }
                other => return Err(Error::UnknownToken(token_name(other))),
            }
        }
        self.depth -= 1;
        Ok(())
    }

    /// `renderer.text(token)` of a block or inline token.
    fn text(&mut self, text: &[u16], tokens: Option<usize>, escaped: bool, out: &mut U) -> R<()> {
        match tokens {
            Some(id) => {
                let lists = self.lists;
                self.parse_inline(&lists[id], out, false)
            }
            None => {
                if escaped {
                    out.extend_from_slice(text);
                } else {
                    escape_entities(text, false, out);
                }
                Ok(())
            }
        }
    }

    fn checkbox(&self, checked: bool, out: &mut U) {
        s(out, "<input ");
        if checked {
            s(out, "checked=\"\" ");
        }
        s(out, "disabled=\"\" type=\"checkbox\"> ");
    }

    /// `renderer.code` (with Lettera's override for `mermaid`).
    fn code(&self, text: &[u16], lang: Option<&[u16]>, out: &mut U) {
        if lang.is_some_and(|l| js::equals(l, "mermaid")) {
            s(
                out,
                r#"<div data-type="mermaid-diagram" class="lettera-mermaid-diagram"><pre><code>"#,
            );
            escape_html(text, out);
            s(out, "</code></pre></div>\n");
            return;
        }
        // `(lang || '').match(/^\S*/)[0]`
        let language: &[u16] = match lang {
            Some(l) => &l[..l.iter().take_while(|&&c| !js::is_space(c)).count()],
            None => &[],
        };
        // marked adds a line break here, which the editor would show as one more, empty line.
        let code = js::rtrim_once(text, 0x0a);
        if language.is_empty() {
            s(out, "<pre><code>");
        } else {
            s(out, "<pre><code class=\"language-");
            escape_entities(language, false, out);
            s(out, "\">");
        }
        escape_entities(code, true, out);
        s(out, "</code></pre>\n");
    }

    fn list(&mut self, ordered: bool, start: u64, items: &[ListItem], out: &mut U) -> R<()> {
        // Lettera: a list with one task item is a task list as a whole.
        if items.iter().any(|v| v.task) {
            s(out, "<ul data-type=\"taskList\">\n");
            for v in items {
                self.list_item(v, out)?;
            }
            s(out, "</ul>\n");
            return Ok(());
        }
        let tag = if ordered { "ol" } else { "ul" };
        s(out, &format!("<{tag}"));
        if ordered && start != 1 {
            s(out, &format!(" start=\"{start}\""));
        }
        s(out, ">\n");
        for v in items {
            self.list_item(v, out)?;
        }
        s(out, &format!("</{tag}>\n"));
        Ok(())
    }

    /// `renderer.listitem(item)`, with Lettera's override for task items.
    fn list_item(&mut self, v: &ListItem, out: &mut U) -> R<()> {
        let mut raw = U::new();
        self.parse(&v.tokens, &mut raw)?;
        if !v.task {
            s(out, "<li>");
            out.extend(raw);
            s(out, "</li>\n");
            return Ok(());
        }
        // Marked has already written its own checkbox (disabled, unstyled): it is removed once,
        // so that it does not show up next to the item's one.
        let content = match self.r.ext_task_checkbox.search(&raw) {
            Some(m) => [&raw[..m.start()], &raw[m.end()..]].concat(),
            None => raw,
        };
        let checked = v.checked == Some(true);
        s(
            out,
            &format!(
                "<li data-type=\"taskItem\" data-checked=\"{}\"><label><input type=\"checkbox\"{}><span></span></label><div>",
                if checked { "true" } else { "false" },
                if checked { " checked" } else { "" }
            ),
        );
        out.extend(content);
        s(out, "</div></li>\n");
        Ok(())
    }

    fn table(&mut self, header: &[Cell], rows: &[Vec<Cell>], out: &mut U) -> R<()> {
        let mut header_html = U::new();
        for c in header {
            self.cell(c, &mut header_html)?;
        }
        let mut body = U::new();
        for row in rows {
            let mut cells = U::new();
            for c in row {
                self.cell(c, &mut cells)?;
            }
            s(&mut body, "<tr>\n");
            body.extend(cells);
            s(&mut body, "</tr>\n");
        }
        s(out, "<table>\n<thead>\n<tr>\n");
        out.extend(header_html);
        s(out, "</tr>\n</thead>\n");
        if !body.is_empty() {
            s(out, "<tbody>");
            out.extend(body);
            s(out, "</tbody>");
        }
        s(out, "</table>\n");
        Ok(())
    }

    fn cell(&mut self, c: &Cell, out: &mut U) -> R<()> {
        let tag = if c.header { "th" } else { "td" };
        match c.align {
            Some(a) => {
                let a = match a {
                    Alignment::Right => "right",
                    Alignment::Center => "center",
                    Alignment::Left => "left",
                };
                s(out, &format!("<{tag} align=\"{a}\">"));
            }
            None => s(out, &format!("<{tag}>")),
        }
        let lists = self.lists;
        self.parse_inline(&lists[c.tokens], out, false)?;
        s(out, &format!("</{tag}>\n"));
        Ok(())
    }
}

/// The name of the token's type, for the error.
fn token_name(t: &Tok) -> &'static str {
    match t {
        Tok::Space { .. } => "space",
        Tok::Code { .. } => "code",
        Tok::Heading { .. } => "heading",
        Tok::Hr { .. } => "hr",
        Tok::Blockquote { .. } => "blockquote",
        Tok::List { .. } => "list",
        Tok::Html { .. } => "html",
        Tok::Def { .. } => "def",
        Tok::Table { .. } => "table",
        Tok::Paragraph { .. } => "paragraph",
        Tok::Text { .. } => "text",
        Tok::Escape { .. } => "escape",
        Tok::Link { .. } => "link",
        Tok::Image { .. } => "image",
        Tok::Em { .. } => "em",
        Tok::Strong { .. } => "strong",
        Tok::Del { .. } => "del",
        Tok::Codespan { .. } => "codespan",
        Tok::Br { .. } => "br",
        Tok::Checkbox { .. } => "checkbox",
        Tok::Callout { .. } => "callout",
        Tok::MathBlock { .. } => "mathBlock",
        Tok::MathInline { .. } => "mathInline",
        Tok::Highlight { .. } => "highlight",
        Tok::Superscript { .. } => "superscript",
        Tok::Subscript { .. } => "subscript",
        Tok::FootnoteRef { .. } => "footnoteRef",
        Tok::FootnoteDef { .. } => "footnoteDef",
        Tok::Variable { .. } => "variable",
        Tok::LayoutRow { .. } => "layoutRow",
        Tok::LayoutColumn { .. } => "layoutColumn",
    }
}

/// Whether a paragraph holds images, their metadata comments and nothing else.
fn only_images(tokens: &[Tok]) -> bool {
    let comment: Vec<u16> = "<!--".encode_utf16().collect();
    tokens.iter().any(|t| matches!(t, Tok::Image { .. }))
        && tokens.iter().all(|t| match t {
            Tok::Image { .. } => true,
            Tok::Html { raw, .. } => raw.starts_with(&comment),
            Tok::Text { raw, .. } => js::trim(raw).is_empty(),
            _ => false,
        })
}
