//! Il parser e il renderer di marked (`src/Parser.ts`, `src/Renderer.ts`, `src/TextRenderer.ts`)
//! con i rimpiazzi di Lettera (`code`, `listitem`, `list` e i renderer delle estensioni, in
//! `src/lib/markdown.ts`). L'uscita è una stringa UTF-16, come in JavaScript.

use std::collections::HashMap;

use super::js16::{self as js, U};
use super::lexer::{R, PROFONDITA_MASSIMA};
use super::regole::Regole;
use super::token::{Allineamento, Cella, Tok, Voce};
use super::Errore;

/// `escapeHtmlEntities(html, encode)` di `helpers.ts`. Con `encode` ogni `&` diventa `&amp;`;
/// senza, le entità già scritte (`&amp;`, `&#39;`, `&#x41;`) restano come sono.
pub(super) fn escape_entita(s: &[u16], encode: bool, fuori: &mut U) {
    for (i, &c) in s.iter().enumerate() {
        match c {
            0x3c => fuori.extend(js::u("&lt;")),
            0x3e => fuori.extend(js::u("&gt;")),
            0x22 => fuori.extend(js::u("&quot;")),
            0x27 => fuori.extend(js::u("&#39;")),
            0x26 if encode || !e_entita(&s[i + 1..]) => fuori.extend(js::u("&amp;")),
            c => fuori.push(c),
        }
    }
}

/// Il resto che segue un `&` è un'entità: `(#\d{1,7}|#[Xx][a-fA-F0-9]{1,6}|\w+);`.
fn e_entita(resto: &[u16]) -> bool {
    fn decimale(c: u16) -> bool {
        (0x30..=0x39).contains(&c)
    }
    fn esadecimale(c: u16) -> bool {
        decimale(c) || (0x41..=0x46).contains(&c) || (0x61..=0x66).contains(&c)
    }
    fn parola(c: u16) -> bool {
        decimale(c) || (0x41..=0x5a).contains(&c) || (0x61..=0x7a).contains(&c) || c == 0x5f
    }
    let cifre = |ok: fn(u16) -> bool, max: usize, da: usize| {
        let n = resto.get(da..).unwrap_or(&[]).iter().take_while(|&&c| ok(c)).count();
        (1..=max).contains(&n) && resto.get(da + n) == Some(&0x3b)
    };
    (resto.first() == Some(&0x23) && cifre(decimale, 7, 1))
        || (resto.first() == Some(&0x23)
            && matches!(resto.get(1), Some(0x58 | 0x78))
            && cifre(esadecimale, 6, 2))
        || {
            let n = resto.iter().take_while(|&&c| parola(c)).count();
            n >= 1 && resto.get(n) == Some(&0x3b)
        }
}

/// `escapeHtml` di `src/lib/html-content.ts`: sempre con `&`.
fn escape_html(s: &[u16], fuori: &mut U) {
    escape_entita(s, true, fuori);
}

/// `cleanUrl(href)`: `encodeURI(href).replace(/%25/g, '%')`, o `None` se `href` non si codifica.
fn pulisci_url(href: &[u16]) -> Option<U> {
    let codificato = js::encode_uri(href)?;
    let mut fuori = U::with_capacity(codificato.len());
    let mut i = 0;
    while i < codificato.len() {
        if codificato[i..].starts_with(&[0x25, 0x32, 0x35]) {
            fuori.push(0x25);
            i += 3;
        } else {
            fuori.push(codificato[i]);
            i += 1;
        }
    }
    Some(fuori)
}

fn s(fuori: &mut U, testo: &str) {
    fuori.extend(testo.encode_utf16());
}

pub(super) struct Parser<'a> {
    liste: &'a [Vec<Tok>],
    r: &'a Regole,
    /// `footnoteLabelIndex`: il numero che si vede per ogni etichetta, in ordine di comparsa.
    note: HashMap<U, usize>,
    profondita: usize,
}

impl<'a> Parser<'a> {
    pub fn nuovo(liste: &'a [Vec<Tok>], r: &'a Regole) -> Self {
        Parser {
            liste,
            r,
            note: HashMap::new(),
            profondita: 0,
        }
    }

    fn entra(&mut self) -> R<()> {
        self.profondita += 1;
        if self.profondita > PROFONDITA_MASSIMA {
            return Err(Errore::TroppoAnnidato);
        }
        Ok(())
    }

    /// `footnoteDisplayIndex(label)`.
    fn indice_nota(&mut self, etichetta: &[u16]) -> usize {
        let prossimo = self.note.len() + 1;
        *self.note.entry(etichetta.to_vec()).or_insert(prossimo)
    }

    /// `Parser.parse(tokens)`.
    pub fn parse(&mut self, tokens: &[Tok], fuori: &mut U) -> R<()> {
        self.entra()?;
        let liste = self.liste;
        for tok in tokens {
            match tok {
                Tok::Space { .. } | Tok::Def { .. } => {}
                Tok::Hr { .. } => s(fuori, "<hr>\n"),
                Tok::Heading { depth, tokens, .. } => {
                    s(fuori, &format!("<h{depth}>"));
                    self.parse_inline(&liste[*tokens], fuori, false)?;
                    s(fuori, &format!("</h{depth}>\n"));
                }
                Tok::Code { text, lang, .. } => self.code(text, lang.as_deref(), fuori),
                Tok::Table { header, rows, .. } => self.table(header, rows, fuori)?,
                Tok::Blockquote { tokens, .. } => {
                    s(fuori, "<blockquote>\n");
                    self.parse(tokens, fuori)?;
                    s(fuori, "</blockquote>\n");
                }
                Tok::List { ordered, start, items, .. } => self.list(*ordered, *start, items, fuori)?,
                Tok::Checkbox { checked, .. } => self.checkbox(*checked, fuori),
                Tok::Html { text, .. } => fuori.extend_from_slice(text),
                Tok::Paragraph { tokens, .. } => {
                    s(fuori, "<p>");
                    self.parse_inline(&liste[*tokens], fuori, false)?;
                    s(fuori, "</p>\n");
                }
                Tok::Text { text, tokens, escaped, .. } => self.testo(text, *tokens, *escaped, fuori)?,
                // Le estensioni di Lettera.
                Tok::Callout { kind, tokens, .. } => {
                    let mut corpo = U::new();
                    self.parse(tokens, &mut corpo)?;
                    if corpo.is_empty() {
                        s(&mut corpo, "<p></p>");
                    }
                    s(fuori, r#"<div data-type="callout" class="lettera-callout" data-callout-type=""#);
                    fuori.extend_from_slice(kind);
                    s(fuori, "\">");
                    fuori.extend(corpo);
                    s(fuori, "</div>\n");
                }
                Tok::MathBlock { text, .. } => {
                    s(fuori, r#"<div data-type="math-block" class="lettera-math-block">"#);
                    escape_html(text, fuori);
                    s(fuori, "</div>\n");
                }
                Tok::FootnoteDef { label, tokens, .. } => {
                    let indice = self.indice_nota(label);
                    s(fuori, r#"<div data-footnote-content data-footnote-id="fn-loaded-"#);
                    escape_html(label, fuori);
                    s(
                        fuori,
                        &format!(
                            r#"" class="lettera-footnote-content"><span class="lettera-footnote-back">{indice}. </span><span class="lettera-footnote-text">"#
                        ),
                    );
                    self.parse_inline(tokens, fuori, false)?;
                    s(fuori, "</span></div>\n");
                }
                Tok::LayoutRow { tokens, .. } => {
                    s(fuori, r#"<div data-type="layout-row">"#);
                    self.parse(tokens, fuori)?;
                    s(fuori, "</div>\n");
                }
                Tok::LayoutColumn { width, tokens, .. } => {
                    s(fuori, r#"<div data-type="layout-column""#);
                    if !width.is_empty() {
                        s(fuori, " data-width=\"");
                        fuori.extend_from_slice(width);
                        s(fuori, "\"");
                    }
                    s(fuori, ">");
                    self.parse(tokens, fuori)?;
                    s(fuori, "</div>\n");
                }
                // Un token in linea al livello di blocco: marked lancia «Token with … was not found».
                altro => return Err(Errore::TokenSconosciuto(nome_token(altro))),
            }
        }
        self.profondita -= 1;
        Ok(())
    }

    /// `Parser.parseInline(tokens, renderer)`: con `testo` il renderer è il `TextRenderer`
    /// (il testo dell'attributo `alt` di un'immagine).
    pub fn parse_inline(&mut self, tokens: &[Tok], fuori: &mut U, testo: bool) -> R<()> {
        self.entra()?;
        for tok in tokens {
            match tok {
                // Le estensioni passano sempre dal renderer normale.
                Tok::Highlight { tokens, .. } => {
                    s(fuori, "<mark>");
                    self.parse_inline(tokens, fuori, false)?;
                    s(fuori, "</mark>");
                }
                Tok::Superscript { text, .. } => {
                    s(fuori, "<sup>");
                    escape_html(text, fuori);
                    s(fuori, "</sup>");
                }
                Tok::Subscript { text, .. } => {
                    s(fuori, "<sub>");
                    escape_html(text, fuori);
                    s(fuori, "</sub>");
                }
                Tok::MathInline { text, .. } => {
                    s(fuori, r#"<span data-type="math-inline" class="lettera-math-inline">"#);
                    escape_html(text, fuori);
                    s(fuori, "</span>");
                }
                Tok::FootnoteRef { label, .. } => {
                    let indice = self.indice_nota(label);
                    s(fuori, r#"<sup data-footnote-ref data-footnote-id="fn-loaded-"#);
                    escape_html(label, fuori);
                    s(fuori, &format!("\" class=\"lettera-footnote-ref\">{indice}</sup>"));
                }
                Tok::Variable { key, .. } => {
                    s(fuori, r#"<span data-type="variable" data-key=""#);
                    escape_html(key, fuori);
                    s(fuori, "\"></span>");
                }
                // `escape`, `html`, `text`: nel TextRenderer solo il testo.
                Tok::Escape { text, .. } => {
                    if testo {
                        fuori.extend_from_slice(text);
                    } else {
                        escape_entita(text, false, fuori);
                    }
                }
                Tok::Html { text, .. } => fuori.extend_from_slice(text),
                Tok::Text { text, tokens, escaped, .. } => {
                    if testo {
                        fuori.extend_from_slice(text);
                    } else {
                        self.testo(text, *tokens, *escaped, fuori)?;
                    }
                }
                Tok::Link { href, title, text, tokens, .. } => {
                    if testo {
                        fuori.extend_from_slice(text);
                    } else {
                        let mut corpo = U::new();
                        self.parse_inline(tokens, &mut corpo, false)?;
                        match pulisci_url(href) {
                            None => fuori.extend(corpo),
                            Some(h) => {
                                s(fuori, "<a href=\"");
                                fuori.extend(h);
                                s(fuori, "\"");
                                if !title.is_empty() {
                                    s(fuori, " title=\"");
                                    escape_entita(title, false, fuori);
                                    s(fuori, "\"");
                                }
                                s(fuori, ">");
                                fuori.extend(corpo);
                                s(fuori, "</a>");
                            }
                        }
                    }
                }
                Tok::Image { href, title, text, tokens, .. } => {
                    if testo {
                        fuori.extend_from_slice(text);
                    } else {
                        let mut alt = U::new();
                        self.parse_inline(tokens, &mut alt, true)?;
                        match pulisci_url(href) {
                            None => escape_entita(&alt, false, fuori),
                            Some(h) => {
                                s(fuori, "<img src=\"");
                                fuori.extend(h);
                                s(fuori, "\" alt=\"");
                                escape_entita(&alt, false, fuori);
                                s(fuori, "\"");
                                if !title.is_empty() {
                                    s(fuori, " title=\"");
                                    escape_entita(title, false, fuori);
                                    s(fuori, "\"");
                                }
                                s(fuori, ">");
                            }
                        }
                    }
                }
                Tok::Checkbox { raw, checked, .. } => {
                    if testo {
                        fuori.extend_from_slice(raw);
                    } else {
                        self.checkbox(*checked, fuori);
                    }
                }
                Tok::Strong { text, tokens, .. } => {
                    if testo {
                        fuori.extend_from_slice(text);
                    } else {
                        s(fuori, "<strong>");
                        self.parse_inline(tokens, fuori, false)?;
                        s(fuori, "</strong>");
                    }
                }
                Tok::Em { text, tokens, .. } => {
                    if testo {
                        fuori.extend_from_slice(text);
                    } else {
                        s(fuori, "<em>");
                        self.parse_inline(tokens, fuori, false)?;
                        s(fuori, "</em>");
                    }
                }
                Tok::Codespan { text, .. } => {
                    if testo {
                        fuori.extend_from_slice(text);
                    } else {
                        s(fuori, "<code>");
                        escape_entita(text, true, fuori);
                        s(fuori, "</code>");
                    }
                }
                Tok::Br { .. } => {
                    if !testo {
                        s(fuori, "<br>");
                    }
                }
                Tok::Del { text, tokens, .. } => {
                    if testo {
                        fuori.extend_from_slice(text);
                    } else {
                        s(fuori, "<del>");
                        self.parse_inline(tokens, fuori, false)?;
                        s(fuori, "</del>");
                    }
                }
                altro => return Err(Errore::TokenSconosciuto(nome_token(altro))),
            }
        }
        self.profondita -= 1;
        Ok(())
    }

    /// `renderer.text(token)` di un token di blocco o in linea.
    fn testo(&mut self, text: &[u16], tokens: Option<usize>, escaped: bool, fuori: &mut U) -> R<()> {
        match tokens {
            Some(id) => {
                let liste = self.liste;
                self.parse_inline(&liste[id], fuori, false)
            }
            None => {
                if escaped {
                    fuori.extend_from_slice(text);
                } else {
                    escape_entita(text, false, fuori);
                }
                Ok(())
            }
        }
    }

    fn checkbox(&self, checked: bool, fuori: &mut U) {
        s(fuori, "<input ");
        if checked {
            s(fuori, "checked=\"\" ");
        }
        s(fuori, "disabled=\"\" type=\"checkbox\"> ");
    }

    /// `renderer.code` (con il rimpiazzo di Lettera per `mermaid`).
    fn code(&self, text: &[u16], lang: Option<&[u16]>, fuori: &mut U) {
        if lang.is_some_and(|l| js::uguale(l, "mermaid")) {
            s(fuori, r#"<div data-type="mermaid-diagram" class="lettera-mermaid-diagram"><pre><code>"#);
            escape_html(text, fuori);
            s(fuori, "</code></pre></div>\n");
            return;
        }
        // `(lang || '').match(/^\S*/)[0]`
        let lingua: &[u16] = match lang {
            Some(l) => &l[..l.iter().take_while(|&&c| !js::e_spazio(c)).count()],
            None => &[],
        };
        let mut codice = js::rtrim_una_volta(text, 0x0a).to_vec();
        codice.push(0x0a);
        if lingua.is_empty() {
            s(fuori, "<pre><code>");
        } else {
            s(fuori, "<pre><code class=\"language-");
            escape_entita(lingua, false, fuori);
            s(fuori, "\">");
        }
        escape_entita(&codice, true, fuori);
        s(fuori, "</code></pre>\n");
    }

    fn list(&mut self, ordinato: bool, inizio: u64, voci: &[Voce], fuori: &mut U) -> R<()> {
        // Lettera: un elenco con una voce di attività è tutto un elenco di attività.
        if voci.iter().any(|v| v.task) {
            s(fuori, "<ul data-type=\"taskList\">\n");
            for v in voci {
                self.voce(v, fuori)?;
            }
            s(fuori, "</ul>\n");
            return Ok(());
        }
        let tipo = if ordinato { "ol" } else { "ul" };
        s(fuori, &format!("<{tipo}"));
        if ordinato && inizio != 1 {
            s(fuori, &format!(" start=\"{inizio}\""));
        }
        s(fuori, ">\n");
        for v in voci {
            self.voce(v, fuori)?;
        }
        s(fuori, &format!("</{tipo}>\n"));
        Ok(())
    }

    /// `renderer.listitem(item)`, con il rimpiazzo di Lettera per le voci di attività.
    fn voce(&mut self, v: &Voce, fuori: &mut U) -> R<()> {
        let mut grezzo = U::new();
        self.parse(&v.tokens, &mut grezzo)?;
        if !v.task {
            s(fuori, "<li>");
            fuori.extend(grezzo);
            s(fuori, "</li>\n");
            return Ok(());
        }
        // Marked ha già scritto la sua casella (spenta, senza stile): si toglie una volta sola,
        // perché non compaia accanto a quella della voce.
        let contenuto = match self.r.e_task_checkbox.cerca(&grezzo) {
            Some(m) => [&grezzo[..m.inizio()], &grezzo[m.fine()..]].concat(),
            None => grezzo,
        };
        let spuntata = v.checked == Some(true);
        s(
            fuori,
            &format!(
                "<li data-type=\"taskItem\" data-checked=\"{}\"><label><input type=\"checkbox\"{}><span></span></label><div>",
                if spuntata { "true" } else { "false" },
                if spuntata { " checked" } else { "" }
            ),
        );
        fuori.extend(contenuto);
        s(fuori, "</div></li>\n");
        Ok(())
    }

    fn table(&mut self, header: &[Cella], rows: &[Vec<Cella>], fuori: &mut U) -> R<()> {
        let mut intestazione = U::new();
        for c in header {
            self.cella(c, &mut intestazione)?;
        }
        let mut corpo = U::new();
        for riga in rows {
            let mut celle = U::new();
            for c in riga {
                self.cella(c, &mut celle)?;
            }
            s(&mut corpo, "<tr>\n");
            corpo.extend(celle);
            s(&mut corpo, "</tr>\n");
        }
        s(fuori, "<table>\n<thead>\n<tr>\n");
        fuori.extend(intestazione);
        s(fuori, "</tr>\n</thead>\n");
        if !corpo.is_empty() {
            s(fuori, "<tbody>");
            fuori.extend(corpo);
            s(fuori, "</tbody>");
        }
        s(fuori, "</table>\n");
        Ok(())
    }

    fn cella(&mut self, c: &Cella, fuori: &mut U) -> R<()> {
        let tipo = if c.header { "th" } else { "td" };
        match c.align {
            Some(a) => {
                let a = match a {
                    Allineamento::Destra => "right",
                    Allineamento::Centro => "center",
                    Allineamento::Sinistra => "left",
                };
                s(fuori, &format!("<{tipo} align=\"{a}\">"));
            }
            None => s(fuori, &format!("<{tipo}>")),
        }
        let liste = self.liste;
        self.parse_inline(&liste[c.tokens], fuori, false)?;
        s(fuori, &format!("</{tipo}>\n"));
        Ok(())
    }
}

/// Il nome del tipo del token, per l'errore.
fn nome_token(t: &Tok) -> &'static str {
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
