//! Le regole che trasformano un elemento in Markdown: quelle predefinite di turndown 7.2.5 che
//! l'app usa, e quelle di `src/lib/markdown.ts` (`turndown.addRule`). Ogni regola è una funzione
//! con il nome della regola originale; il commento dice dove sta l'originale.
//!
//! L'ordine con cui si cercano è quello di turndown: le regole aggiunte per ultime vanno per
//! prime (`Rules.add` fa `unshift`), poi quelle predefinite nell'ordine in cui sono scritte.

use lettera_model::{numero_js, stringa_json};

use super::albero::{Id, Tag, NESSUNO};
use super::js;
use super::turndown::{senza_a_capo, Convertitore};

/// Quale regola vale per un elemento. L'ordine delle varianti è quello di ricerca.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Regola {
    BlankReplacement,
    ImageWithMetadata,
    TableSection,
    GfmTable,
    Underline,
    Subscript,
    Superscript,
    FootnoteContent,
    FootnoteRef,
    MathInline,
    MathBlock,
    MermaidDiagram,
    Callout,
    LayoutColumn,
    LayoutRow,
    Highlight,
    Strikethrough,
    Variable,
    TaskListItem,
    Paragraph,
    LineBreak,
    Heading,
    Blockquote,
    List,
    ListItem,
    FencedCodeBlock,
    HorizontalRule,
    InlineLink,
    Emphasis,
    Strong,
    Code,
    DefaultReplacement,
}

impl Regola {
    /// Vero se la regola legge il suo `content` (il Markdown dei figli). Le altre non lo usano:
    /// turndown lo calcola lo stesso, senza effetti, e qui si risparmia il lavoro.
    fn usa_il_contenuto(self) -> bool {
        !matches!(
            self,
            Regola::BlankReplacement
                | Regola::ImageWithMetadata
                | Regola::TableSection
                | Regola::GfmTable
                | Regola::FootnoteContent
                | Regola::FootnoteRef
                | Regola::MathInline
                | Regola::MathBlock
                | Regola::MermaidDiagram
                | Regola::Variable
                | Regola::HorizontalRule
                | Regola::FencedCodeBlock
        )
    }
}

impl Convertitore {
    /// Il genitore come lo vede turndown: la radice di questa conversione non è un elemento.
    fn genitore_visibile(&self, id: Id) -> Option<Id> {
        let g = self.albero.genitore(id);
        (g != NESSUNO && g != self.radice).then_some(g)
    }

    fn tipo_dati(&self, id: Id, valore: &str) -> bool {
        self.albero.attr(id, "data-type") == Some(valore)
    }

    /// `Rules.forNode` (turndown.browser.es.js:229).
    fn regola_per(&self, id: Id) -> Regola {
        let Some(tag) = self.albero.tag(id) else {
            return Regola::DefaultReplacement;
        };
        if self.e_vuoto(id) {
            return Regola::BlankReplacement;
        }
        let a = &self.albero;
        match tag {
            Tag::Img => Regola::ImageWithMetadata,
            Tag::Tbody | Tag::Tr | Tag::Th | Tag::Td => Regola::TableSection,
            Tag::Table => Regola::GfmTable,
            Tag::U => Regola::Underline,
            Tag::Sub => Regola::Subscript,
            Tag::Sup if a.attr(id, "data-footnote-ref").is_none() => Regola::Superscript,
            Tag::Div if a.attr(id, "data-footnote-content").is_some() => Regola::FootnoteContent,
            Tag::Sup => Regola::FootnoteRef,
            Tag::Span if self.tipo_dati(id, "math-inline") => Regola::MathInline,
            Tag::Div if self.tipo_dati(id, "math-block") => Regola::MathBlock,
            Tag::Div if self.tipo_dati(id, "mermaid-diagram") => Regola::MermaidDiagram,
            Tag::Div if self.tipo_dati(id, "callout") => Regola::Callout,
            Tag::Div if self.tipo_dati(id, "layout-column") => Regola::LayoutColumn,
            Tag::Div if self.tipo_dati(id, "layout-row") => Regola::LayoutRow,
            Tag::Mark => Regola::Highlight,
            Tag::S => Regola::Strikethrough,
            Tag::Span if self.tipo_dati(id, "variable") => Regola::Variable,
            Tag::Li
                if self
                    .genitore_visibile(id)
                    .is_some_and(|g| self.tipo_dati(g, "taskList")) =>
            {
                Regola::TaskListItem
            }
            Tag::P => Regola::Paragraph,
            Tag::Br => Regola::LineBreak,
            Tag::H(_) => Regola::Heading,
            Tag::Blockquote => Regola::Blockquote,
            Tag::Ul | Tag::Ol => Regola::List,
            Tag::Li => Regola::ListItem,
            Tag::Pre if a.tag(a.primo(id)) == Some(Tag::Code) => Regola::FencedCodeBlock,
            Tag::Hr => Regola::HorizontalRule,
            Tag::A if a.attr(id, "href").is_some_and(|h| !h.is_empty()) => Regola::InlineLink,
            Tag::Em => Regola::Emphasis,
            Tag::Strong => Regola::Strong,
            Tag::Code if !self.e_blocco_di_codice(id) => Regola::Code,
            _ => Regola::DefaultReplacement,
        }
    }

    /// Il filtro di `rules.code`: un `<code>` solo dentro un `<pre>` è un blocco di codice.
    fn e_blocco_di_codice(&self, id: Id) -> bool {
        let a = &self.albero;
        let ha_fratelli = a.prec(id) != NESSUNO || a.succ(id) != NESSUNO;
        self.genitore_visibile(id)
            .is_some_and(|g| a.tag(g) == Some(Tag::Pre))
            && !ha_fratelli
    }

    /// `replacementForNode` (turndown.browser.es.js:668).
    pub(super) fn sostituzione_per_nodo(&mut self, id: Id) -> String {
        let regola = self.regola_per(id);
        let mut contenuto = if regola.usa_il_contenuto() {
            self.elabora(id)
        } else {
            String::new()
        };
        let (iniziale, finale) = self.spazi_ai_bordi(id);
        if !iniziale.is_empty() || !finale.is_empty() {
            contenuto = js::trim(&contenuto).to_owned();
        }
        let corpo = self.applica(regola, &contenuto, id);
        if iniziale.is_empty() && finale.is_empty() {
            return corpo;
        }
        format!("{iniziale}{corpo}{finale}")
    }

    fn applica(&mut self, regola: Regola, contenuto: &str, id: Id) -> String {
        match regola {
            Regola::BlankReplacement => self.blank_replacement(id),
            Regola::ImageWithMetadata => self.image_with_metadata(id),
            Regola::TableSection => String::new(),
            Regola::GfmTable => self.gfm_table(id),
            Regola::Underline => format!("<u>{contenuto}</u>"),
            Regola::Subscript => format!("~{contenuto}~"),
            Regola::Superscript => format!("^{contenuto}^"),
            Regola::FootnoteContent => self.footnote_content(id),
            Regola::FootnoteRef => self.footnote_ref(id),
            Regola::MathInline => format!("${}$", js::trim(&self.albero.contenuto_testo(id))),
            Regola::MathBlock => self.math_block(id),
            Regola::MermaidDiagram => self.mermaid_diagram(id),
            Regola::Callout => self.callout(contenuto, id),
            Regola::LayoutColumn => self.layout_column(contenuto, id),
            Regola::LayoutRow => format!("\n::: layout-row\n{}\n:::\n\n", js::trim(contenuto)),
            Regola::Highlight => format!("=={contenuto}=="),
            Regola::Strikethrough => format!("~~{contenuto}~~"),
            Regola::Variable => {
                format!("{{{{{}}}}}", self.albero.attr(id, "data-key").unwrap_or(""))
            }
            Regola::TaskListItem => self.task_list_item(contenuto, id),
            Regola::Paragraph => format!("\n\n{contenuto}\n\n"),
            Regola::LineBreak => "  \n".to_owned(),
            Regola::Heading => self.heading(contenuto, id),
            Regola::Blockquote => blockquote(contenuto),
            Regola::List => self.list(contenuto, id),
            Regola::ListItem => self.list_item(contenuto, id),
            Regola::FencedCodeBlock => self.fenced_code_block(id),
            Regola::HorizontalRule => "\n\n---\n\n".to_owned(),
            Regola::InlineLink => self.inline_link(contenuto, id),
            Regola::Emphasis => delimitato(contenuto, "*"),
            Regola::Strong => delimitato(contenuto, "**"),
            Regola::Code => code(contenuto),
            Regola::DefaultReplacement => self.default_replacement(contenuto, id),
        }
    }

    // --- turndown: opzioni e regole predefinite ---

    /// `blankReplacement` di `src/lib/markdown.ts:22` (le opzioni di turndown).
    fn blank_replacement(&self, id: Id) -> String {
        let a = &self.albero;
        if a.tag(id) == Some(Tag::Span) && self.tipo_dati(id, "variable") {
            return format!("{{{{{}}}}}", a.attr(id, "data-key").unwrap_or(""));
        }
        if a.tag(id).is_some_and(|t| t.blocco()) {
            "\n\n".to_owned()
        } else {
            String::new()
        }
    }

    /// `defaultReplacement` (turndown.browser.es.js:540).
    fn default_replacement(&self, contenuto: &str, id: Id) -> String {
        if self.albero.tag(id).is_some_and(|t| t.blocco()) {
            format!("\n\n{contenuto}\n\n")
        } else {
            contenuto.to_owned()
        }
    }

    /// `rules.heading` (turndown.browser.es.js:76), con `headingStyle: "atx"`.
    fn heading(&self, contenuto: &str, id: Id) -> String {
        let livello = match self.albero.tag(id) {
            Some(Tag::H(n)) => n as usize,
            _ => 1,
        };
        format!("\n\n{} {contenuto}\n\n", "#".repeat(livello))
    }

    /// `rules.list` (turndown.browser.es.js:96).
    fn list(&self, contenuto: &str, id: Id) -> String {
        let a = &self.albero;
        if let Some(g) = self.genitore_visibile(id) {
            if a.tag(g) == Some(Tag::Li) && ultimo_elemento_figlio(self, g) == id {
                return format!("\n{contenuto}");
            }
        }
        format!("\n\n{contenuto}\n\n")
    }

    /// `rules.listItem` (turndown.browser.es.js:105), con `bulletListMarker: "-"`.
    fn list_item(&self, contenuto: &str, id: Id) -> String {
        let a = &self.albero;
        let mut prefisso = "-   ".to_owned();
        if let Some(g) = self.genitore_visibile(id) {
            if a.tag(g) == Some(Tag::Ol) {
                let start = a.attr(g, "start").filter(|s| !s.is_empty());
                let indice = a
                    .figli(g)
                    .take_while(|&f| f != id)
                    .filter(|&f| a.tag(f).is_some())
                    .count();
                let numero = match start {
                    Some(s) => js::stringa_a_numero(s) + indice as f64,
                    None => (indice + 1) as f64,
                };
                prefisso = format!("{}.  ", js::numero_a_stringa(numero));
            }
        }
        let e_paragrafo = contenuto.ends_with('\n');
        let mut c = senza_a_capo(contenuto).to_owned();
        if e_paragrafo {
            c.push('\n');
        }
        let rientro = format!("\n{}", " ".repeat(js::lunghezza(&prefisso)));
        let c = c.replace('\n', &rientro);
        let coda = if a.succ(id) != NESSUNO { "\n" } else { "" };
        format!("{prefisso}{c}{coda}")
    }

    /// `rules.fencedCodeBlock` (turndown.browser.es.js:123), con `codeBlockStyle: "fenced"`.
    fn fenced_code_block(&self, id: Id) -> String {
        let a = &self.albero;
        let code = a.primo(id);
        let classe = a.attr(code, "class").unwrap_or("");
        let lingua = lingua_dalla_classe(classe);
        let testo = a.contenuto_testo(code);
        // `^```{3,}` con i flag `gm`: i filari di apici a inizio riga. Si cresce di uno oltre il più lungo.
        let car: Vec<char> = testo.chars().collect();
        let mut grandezza = 3;
        let mut inizio_riga = true;
        let mut i = 0;
        while i < car.len() {
            if inizio_riga {
                let n = car[i..].iter().take_while(|&&c| c == '`').count();
                if n >= 3 && n >= grandezza {
                    grandezza = n + 1;
                }
                if n > 0 {
                    i += n;
                    inizio_riga = false;
                    continue;
                }
            }
            inizio_riga = js::fine_riga(car[i]);
            i += 1;
        }
        let fence = "`".repeat(grandezza);
        let codice = testo.strip_suffix('\n').unwrap_or(&testo);
        format!("\n\n{fence}{lingua}\n{codice}\n{fence}\n\n")
    }

    /// `rules.inlineLink` (turndown.browser.es.js:145), con `linkStyle: "inlined"`.
    fn inline_link(&self, contenuto: &str, id: Id) -> String {
        let a = &self.albero;
        let href = escape_link_destination(a.attr(id, "href").unwrap_or(""));
        let titolo = escape_link_title(&pulisci_attributo(a.attr(id, "title").unwrap_or("")));
        let parte_titolo = if titolo.is_empty() {
            String::new()
        } else {
            format!(" \"{titolo}\"")
        };
        format!("[{contenuto}]({href}{parte_titolo})")
    }

    // --- le regole di `src/lib/markdown.ts` ---

    /// `taskListItem` (`markdown.ts:36`).
    fn task_list_item(&self, contenuto: &str, id: Id) -> String {
        let a = &self.albero;
        let casella = a.trova(id, &|a, d| {
            a.tag(d) == Some(Tag::Input) && a.attr(d, "type") == Some("checkbox")
        });
        let spuntata = casella.is_some_and(|c| a.attr(c, "checked").is_some());
        let prefisso = if spuntata { "- [x] " } else { "- [ ] " };
        // `content.trim().replace(/\n(?=.)/g, "\n  ")`: il punto non vede le fine riga.
        let c = js::trim(contenuto);
        let mut fuori = String::with_capacity(prefisso.len() + c.len() + 8);
        fuori.push_str(prefisso);
        let mut it = c.chars().peekable();
        while let Some(ch) = it.next() {
            fuori.push(ch);
            if ch == '\n' && it.peek().is_some_and(|&n| !js::fine_riga(n)) {
                fuori.push_str("  ");
            }
        }
        fuori.push('\n');
        fuori
    }

    /// `layoutColumn` (`markdown.ts:90`).
    fn layout_column(&self, contenuto: &str, id: Id) -> String {
        let larghezza = self.albero.attr(id, "data-width").filter(|w| !w.is_empty());
        let attributo = larghezza.map_or(String::new(), |w| format!(" {{width=\"{w}\"}}"));
        format!(
            "\n::: layout-column{attributo}\n{}\n:::\n\n",
            js::trim(contenuto)
        )
    }

    /// `callout` (`markdown.ts:116`).
    fn callout(&self, contenuto: &str, id: Id) -> String {
        let tipo = self
            .albero
            .attr(id, "data-callout-type")
            .filter(|t| !t.is_empty())
            .unwrap_or("info");
        let corpo = js::trim(contenuto)
            .split('\n')
            .map(|riga| {
                if riga.is_empty() {
                    ">".to_owned()
                } else {
                    format!("> {riga}")
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        format!("\n> [!{tipo}]\n{corpo}\n\n")
    }

    /// `mermaidDiagram` (`markdown.ts:134`): il testo grezzo del diagramma.
    fn mermaid_diagram(&self, id: Id) -> String {
        let a = &self.albero;
        let origine = a
            .trova(id, &|a, d| a.tag(d) == Some(Tag::Code))
            .unwrap_or(id);
        format!(
            "\n```mermaid\n{}\n```\n\n",
            js::trim(&a.contenuto_testo(origine))
        )
    }

    /// `mathBlock` (`markdown.ts:151`): il testo grezzo della formula.
    fn math_block(&self, id: Id) -> String {
        let a = &self.albero;
        let origine = a
            .trova(id, &|a, d| a.tag(d) == Some(Tag::Code))
            .unwrap_or(id);
        format!("\n$$\n{}\n$$\n\n", js::trim(&a.contenuto_testo(origine)))
    }

    /// `footnoteRef` (`markdown.ts:178`).
    fn footnote_ref(&self, id: Id) -> String {
        let testo = self.albero.contenuto_testo(id);
        format!("[^{}]", if testo.is_empty() { "1" } else { &testo })
    }

    /// `footnoteContent` (`markdown.ts:192`): il corpo della nota passa di nuovo da turndown.
    fn footnote_content(&mut self, id: Id) -> String {
        let a = &self.albero;
        let con_classe = |classe: &'static str| {
            a.trova(id, &move |a, d| {
                a.attr(d, "class")
                    .is_some_and(|c| c.split_ascii_whitespace().any(|t| t == classe))
            })
        };
        let dietro = con_classe("lettera-footnote-back");
        let testo_el = con_classe("lettera-footnote-text");
        // `backRef?.textContent?.replace(/\.\s*$/, "").trim() || "1"`
        let indice = dietro.map(|d| {
            let t = a.contenuto_testo(d);
            let senza_spazi = t.trim_end_matches(js::spazio);
            let senza_punto = senza_spazi.strip_suffix('.').unwrap_or(&t);
            js::trim(senza_punto).to_owned()
        });
        let indice = indice
            .filter(|i| !i.is_empty())
            .unwrap_or_else(|| "1".to_owned());
        let testo = match testo_el {
            Some(t) => js::trim(&self.converti_figli(t)).to_owned(),
            None => js::trim(&self.elabora(id)).to_owned(),
        };
        format!("\n[^{indice}]: {testo}\n")
    }

    /// `gfmTable` (`markdown.ts:228`): la tabella intera in una regola sola.
    fn gfm_table(&mut self, id: Id) -> String {
        let righe: Vec<Id> = self
            .albero
            .discendenti(id)
            .into_iter()
            .filter(|&d| self.albero.tag(d) == Some(Tag::Tr))
            .collect();
        if righe.is_empty() {
            return String::new();
        }
        let mut matrice: Vec<Vec<String>> = Vec::with_capacity(righe.len());
        for &riga in &righe {
            let celle: Vec<Id> = self
                .albero
                .discendenti(riga)
                .into_iter()
                .filter(|&d| matches!(self.albero.tag(d), Some(Tag::Th | Tag::Td)))
                .collect();
            let mut r = Vec::with_capacity(celle.len());
            for c in celle {
                // Una barra verticale spezzerebbe la cella e sposterebbe il resto della riga.
                let md = self
                    .converti_figli(c)
                    .replace('\n', " ")
                    .replace('|', "\\|");
                r.push(js::trim(&md).to_owned());
            }
            matrice.push(r);
        }
        let colonne = matrice.iter().map(Vec::len).max().unwrap_or(0);
        for riga in &mut matrice {
            while riga.len() < colonne {
                riga.push(String::new());
            }
        }
        let larghezze: Vec<usize> = (0..colonne)
            .map(|c| {
                matrice
                    .iter()
                    .map(|r| js::lunghezza(r.get(c).map_or("", String::as_str)))
                    .max()
                    .unwrap_or(0)
                    .max(3)
            })
            .collect();
        let formatta = |riga: &[String]| {
            let celle: Vec<String> = riga
                .iter()
                .enumerate()
                .map(|(i, cella)| {
                    let mut s = cella.clone();
                    for _ in js::lunghezza(cella)..larghezze[i] {
                        s.push(' ');
                    }
                    s
                })
                .collect();
            format!("| {} |", celle.join(" | "))
        };
        let separatore = format!(
            "| {} |",
            larghezze
                .iter()
                .map(|&w| "-".repeat(w))
                .collect::<Vec<_>>()
                .join(" | ")
        );
        let prima_riga = self
            .albero
            .discendenti(righe[0])
            .into_iter()
            .find(|&d| matches!(self.albero.tag(d), Some(Tag::Th | Tag::Td)));
        let con_intestazione = prima_riga.is_some_and(|c| self.albero.tag(c) == Some(Tag::Th));
        let mut linee: Vec<String> = Vec::with_capacity(matrice.len() + 2);
        if con_intestazione {
            linee.push(formatta(&matrice[0]));
            linee.push(separatore);
            for riga in &matrice[1..] {
                linee.push(formatta(riga));
            }
        } else {
            linee.push(formatta(&vec![String::new(); colonne]));
            linee.push(separatore);
            for riga in &matrice {
                linee.push(formatta(riga));
            }
        }
        format!("\n\n{}\n\n", linee.join("\n"))
    }

    /// `imageWithMetadata` (`markdown.ts:277`): l'immagine con i suoi attributi in un commento JSON.
    fn image_with_metadata(&self, id: Id) -> String {
        let a = &self.albero;
        let non_vuoto = |nome: &str| a.attr(id, nome).filter(|v| !v.is_empty());
        let src = non_vuoto("data-relative-src")
            .or_else(|| non_vuoto("src"))
            .unwrap_or("");
        let alt = non_vuoto("alt").unwrap_or("");
        let img = match non_vuoto("title") {
            Some(titolo) => format!("![{alt}]({src} \"{titolo}\")"),
            None => format!("![{alt}]({src})"),
        };
        let numero = |s: &str| numero_js(js::stringa_a_numero(s));
        let mut meta: Vec<String> = Vec::new();
        if let Some(w) = non_vuoto("data-width") {
            meta.push(format!("\"width\":{}", numero(w)));
        }
        if let Some(p) = non_vuoto("data-width-preset") {
            meta.push(format!("\"widthPreset\":{}", stringa_json(p)));
        }
        if let Some(c) = non_vuoto("data-caption") {
            meta.push(format!("\"caption\":{}", stringa_json(c)));
        }
        if a.attr(id, "data-placeholder") == Some("true") {
            meta.push("\"placeholder\":true".to_owned());
            if let Some(w) = non_vuoto("data-ph-width") {
                meta.push(format!("\"phWidth\":{}", numero(w)));
            }
            if let Some(h) = non_vuoto("data-ph-height") {
                meta.push(format!("\"phHeight\":{}", numero(h)));
            }
        }
        if meta.is_empty() {
            return img;
        }
        format!("{img}<!-- img:{{{}}} -->", meta.join(","))
    }
}

/// `rules.blockquote` (turndown.browser.es.js:86): `trimNewlines(content).replace(/^/gm, '> ')`.
fn blockquote(contenuto: &str) -> String {
    let c = senza_a_capo(contenuto);
    let mut fuori = String::with_capacity(c.len() + 16);
    fuori.push_str("\n\n> ");
    for ch in c.chars() {
        fuori.push(ch);
        if js::fine_riga(ch) {
            fuori.push_str("> ");
        }
    }
    fuori.push_str("\n\n");
    fuori
}

/// `rules.emphasis` e `rules.strong` (turndown.browser.es.js:166, 173).
fn delimitato(contenuto: &str, delimitatore: &str) -> String {
    if js::trim(contenuto).is_empty() {
        return String::new();
    }
    format!("{delimitatore}{contenuto}{delimitatore}")
}

/// `rules.code` (turndown.browser.es.js:180).
fn code(contenuto: &str) -> String {
    if contenuto.is_empty() {
        return String::new();
    }
    // `content.replace(/\r?\n|\r/g, ' ')`
    let mut c = String::with_capacity(contenuto.len());
    let mut it = contenuto.chars().peekable();
    while let Some(ch) = it.next() {
        match ch {
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                c.push(' ');
            }
            '\n' => c.push(' '),
            ch => c.push(ch),
        }
    }
    let spazio_in_piu = if extra_space(&c) { " " } else { "" };
    // L'apice più corto che non compare, da solo, nel testo.
    let mut filari = Vec::new();
    let mut corrente = 0usize;
    for ch in c.chars().chain(std::iter::once('\0')) {
        if ch == '`' {
            corrente += 1;
        } else {
            if corrente > 0 {
                filari.push(corrente);
            }
            corrente = 0;
        }
    }
    let mut lunghezza = 1;
    while filari.contains(&lunghezza) {
        lunghezza += 1;
    }
    let d = "`".repeat(lunghezza);
    format!("{d}{spazio_in_piu}{c}{spazio_in_piu}{d}")
}

/// `/^`|^ .*?[^ ].* $|`$/.test(content)`: il punto non attraversa le fine riga.
fn extra_space(c: &str) -> bool {
    if c.starts_with('`') || c.ends_with('`') {
        return true;
    }
    let car: Vec<char> = c.chars().collect();
    if car.len() < 3 || car[0] != ' ' || car[car.len() - 1] != ' ' {
        return false;
    }
    let mezzo = &car[1..car.len() - 1];
    let fine_riga = mezzo.iter().filter(|&&ch| js::fine_riga(ch)).count();
    match fine_riga {
        0 => mezzo.iter().any(|&ch| ch != ' '),
        1 => true,
        _ => false,
    }
}

/// `className.match(/language-(\S+)/)`.
fn lingua_dalla_classe(classe: &str) -> &str {
    let mut da = 0;
    while let Some(p) = classe[da..].find("language-") {
        let inizio = da + p + "language-".len();
        let fine = classe[inizio..]
            .find(js::spazio)
            .map_or(classe.len(), |f| inizio + f);
        if fine > inizio {
            return &classe[inizio..fine];
        }
        da += p + 1;
    }
    ""
}

/// `escapeLinkDestination` (turndown.browser.es.js:218).
fn escape_link_destination(destinazione: &str) -> String {
    let mut s = String::with_capacity(destinazione.len() + 4);
    for c in destinazione.chars() {
        if matches!(c, '<' | '>' | '(' | ')') {
            s.push('\\');
        }
        s.push(c);
    }
    if s.contains(' ') {
        format!("<{s}>")
    } else {
        s
    }
}

/// `escapeLinkTitle` (turndown.browser.es.js:222).
fn escape_link_title(titolo: &str) -> String {
    titolo.replace('"', "\\\"")
}

/// `cleanAttribute` (turndown.browser.es.js:214): `attribute.replace(/(\n+\s*)+/g, '\n')`.
fn pulisci_attributo(attributo: &str) -> String {
    let mut s = String::with_capacity(attributo.len());
    let mut it = attributo.chars().peekable();
    while let Some(c) = it.next() {
        s.push(c);
        if c == '\n' {
            while it.peek().is_some_and(|&n| js::spazio(n)) {
                it.next();
            }
        }
    }
    s
}

/// L'ultimo figlio che è un elemento (`lastElementChild`).
fn ultimo_elemento_figlio(c: &Convertitore, id: Id) -> Id {
    let a = &c.albero;
    let mut f = a.ultimo(id);
    while f != NESSUNO && a.e_testo(f) {
        f = a.prec(f);
    }
    f
}
