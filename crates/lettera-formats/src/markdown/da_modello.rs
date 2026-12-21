//! Dal modello all'albero che turndown legge.
//!
//! Oggi il Markdown nasce da JSON → HTML (`editor.getHTML()`) → DOM → turndown. Qui si salta
//! l'HTML: ogni nodo e ogni mark diventano gli elementi che il suo `renderHTML` scrive
//! (`src/components/editor/extensions/*.ts` e le estensioni di TipTap 3.35), con la forma
//! che il DOM ha dopo il parser di turndown. Il raggruppamento dei mark è quello di
//! `DOMSerializer.serializeFragment` di ProseMirror.

use lettera_model::{schema, Mark, MarkType, Node, NodeType, Valore};

use super::albero::{Albero, Elemento, Id, Tag};
use super::js;
use super::Errore;

/// L'albero e la radice.
pub(super) struct Costruito {
    pub(super) albero: Albero,
    pub(super) radice: Id,
    /// Vero se qualche testo ha una tabulazione (serve a `tab::proteggi`).
    pub(super) ha_tab: bool,
}

pub(super) fn costruisci(doc: &Node) -> Result<Costruito, Errore> {
    if doc.kind != NodeType::Doc {
        return Err(Errore::RadiceNonDoc(doc.kind.nome().to_owned()));
    }
    let mut c = Costruttore {
        albero: Albero::nuovo(),
        ha_tab: false,
    };
    let radice = c.albero.elemento(Elemento::nuovo(Tag::Radice));
    c.contenuto(radice, &doc.content)?;
    Ok(Costruito {
        albero: c.albero,
        radice,
        ha_tab: c.ha_tab,
    })
}

struct Costruttore {
    albero: Albero,
    ha_tab: bool,
}

/// Il valore di un attributo di un nodo, con il default dello schema se manca.
fn attr_nodo(n: &Node, nome: &str) -> Valore {
    if let Some(v) = n.attrs.get(nome) {
        return v.clone();
    }
    schema()
        .nodo(&n.kind)
        .and_then(|d| d.attrs.iter().find(|a| a.nome == nome))
        .map_or(Valore::Null, |a| a.predefinito.a_valore())
}

fn attr_mark(m: &Mark, nome: &str) -> Valore {
    if let Some(v) = m.attrs.get(nome) {
        return v.clone();
    }
    schema()
        .mark(&m.kind)
        .and_then(|d| d.attrs.iter().find(|a| a.nome == nome))
        .map_or(Valore::Null, |a| a.predefinito.a_valore())
}

/// Come `Mark.eq`: stesso tipo e stessi attributi (quelli che mancano contano come i default).
fn mark_uguali(a: &Mark, b: &Mark) -> bool {
    if a.kind != b.kind {
        return false;
    }
    if a.attrs == b.attrs {
        return true;
    }
    let nomi: Vec<&str> = a.attrs.chiavi().chain(b.attrs.chiavi()).collect();
    nomi.iter().all(|n| attr_mark(a, n) == attr_mark(b, n))
}

/// L'attributo HTML di un valore che si scrive solo se non è `null` (come fa ProseMirror).
fn con_attributo(e: Elemento, nome: &'static str, v: &Valore) -> Elemento {
    match js::attributo(v) {
        Some(s) => e.con(nome, js::valore_attributo_html(&s)),
        None => e,
    }
}

/// Come `isAllowedUri` di `@tiptap/extension-link` (`link.ts:176`), con i protocolli predefiniti.
fn uri_permesso(uri: &str) -> bool {
    let pulito: String = uri
        .chars()
        .filter(|c| {
            !matches!(c, '\u{0}'..='\u{20}' | '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{2029}' | '\u{205f}' | '\u{3000}')
        })
        .collect();
    const PROTOCOLLI: [&str; 10] = [
        "http", "https", "ftp", "ftps", "mailto", "tel", "callto", "sms", "cid", "xmpp",
    ];
    let minuscolo = pulito.to_ascii_lowercase();
    // `(?:protocollo):`
    if PROTOCOLLI.iter().any(|p| {
        minuscolo
            .strip_prefix(p)
            .is_some_and(|r| r.starts_with(':'))
    }) {
        return true;
    }
    let car: Vec<char> = pulito.chars().collect();
    let Some(&primo) = car.first() else {
        return false;
    };
    // `[^a-z]`, senza distinguere maiuscole e minuscole: tutto ciò che non è una lettera ASCII.
    if !primo.is_ascii_alphabetic() {
        return true;
    }
    // `[a-z0-9+.\-]+(?:[^a-z+.\-:]|$)`
    let schema_car = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '.' | '-');
    let mut k = 0;
    while k < car.len() && schema_car(car[k]) {
        k += 1;
        match car.get(k) {
            None => return true,
            Some(&c) if !(c.is_ascii_alphabetic() || matches!(c, '+' | '.' | '-' | ':')) => {
                return true
            }
            Some(_) => {}
        }
    }
    false
}

impl Costruttore {
    /// `serializeFragment`: i nodi di un contenuto, con i mark raggruppati come fa ProseMirror.
    fn contenuto(&mut self, bersaglio: Id, frammento: &[Node]) -> Result<(), Errore> {
        let mut cima = bersaglio;
        // I mark aperti, ciascuno con l'elemento in cui è stato aperto.
        let mut attivi: Vec<(&Mark, Id)> = Vec::new();
        for nodo in frammento {
            if !attivi.is_empty() || !nodo.marks.is_empty() {
                let (mut tenuti, mut resi) = (0, 0);
                while tenuti < attivi.len() && resi < nodo.marks.len() {
                    if !mark_uguali(&nodo.marks[resi], attivi[tenuti].0) {
                        break;
                    }
                    tenuti += 1;
                    resi += 1;
                }
                while tenuti < attivi.len() {
                    if let Some((_, sopra)) = attivi.pop() {
                        cima = sopra;
                    }
                }
                while resi < nodo.marks.len() {
                    let aggiunto = &nodo.marks[resi];
                    resi += 1;
                    let elemento = self.elemento_del_mark(aggiunto)?;
                    attivi.push((aggiunto, cima));
                    cima = self.albero.appendi_elemento(cima, elemento);
                }
            }
            self.nodo(cima, nodo)?;
        }
        Ok(())
    }

    /// Il `renderHTML` di un mark.
    fn elemento_del_mark(&mut self, m: &Mark) -> Result<Elemento, Errore> {
        Ok(match m.kind {
            MarkType::Link => {
                let href = attr_mark(m, "href");
                let permesso = !js::vero(&href) || uri_permesso(&js::a_stringa(&href));
                let mut e = Elemento::nuovo(Tag::A);
                if !permesso {
                    e = e.con("href", "");
                } else {
                    e = con_attributo(e, "href", &href);
                }
                con_attributo(e, "title", &attr_mark(m, "title"))
            }
            MarkType::Highlight => Elemento::nuovo(Tag::Mark),
            MarkType::TextStyle => Elemento::nuovo(Tag::Span),
            MarkType::Bold => Elemento::nuovo(Tag::Strong),
            MarkType::Code => Elemento::nuovo(Tag::Code),
            MarkType::Italic => Elemento::nuovo(Tag::Em),
            MarkType::Strike => Elemento::nuovo(Tag::S),
            MarkType::Underline => Elemento::nuovo(Tag::U),
            MarkType::Superscript => Elemento::nuovo(Tag::Sup),
            MarkType::Subscript => Elemento::nuovo(Tag::Sub),
            MarkType::Altro(ref nome) => return Err(Errore::MarkSconosciuto(nome.clone())),
        })
    }

    /// Un blocco con il tag dato e i suoi figli.
    fn con_figli(&mut self, genitore: Id, e: Elemento, n: &Node) -> Result<Id, Errore> {
        let id = self.albero.appendi_elemento(genitore, e);
        self.contenuto(id, &n.content)?;
        Ok(id)
    }

    /// Il `renderHTML` di un nodo, messo in fondo a `genitore`.
    fn nodo(&mut self, genitore: Id, n: &Node) -> Result<(), Errore> {
        match &n.kind {
            NodeType::Text => {
                let t = n.text.as_deref().ok_or(Errore::TestoMancante)?;
                self.ha_tab |= t.contains('\t');
                self.albero.appendi_testo(genitore, &js::testo_html(t));
            }
            NodeType::Paragraph => {
                self.con_figli(genitore, Elemento::nuovo(Tag::P), n)?;
            }
            NodeType::Heading => {
                // `levels.includes(level)`: uguaglianza stretta con 1..6, altrimenti h1.
                let livello = match attr_nodo(n, "level") {
                    Valore::Numero(x) if (1.0..=6.0).contains(&x) && x.fract() == 0.0 => x as u8,
                    _ => 1,
                };
                self.con_figli(genitore, Elemento::nuovo(Tag::H(livello)), n)?;
            }
            NodeType::Blockquote => {
                self.con_figli(genitore, Elemento::nuovo(Tag::Blockquote), n)?;
            }
            NodeType::BulletList => {
                self.con_figli(genitore, Elemento::nuovo(Tag::Ul), n)?;
            }
            NodeType::OrderedList => {
                let mut e = Elemento::nuovo(Tag::Ol);
                // `if (start !== 1) attrs.start = start`
                let start = attr_nodo(n, "start");
                if start != Valore::Numero(1.0) {
                    e = con_attributo(e, "start", &start);
                }
                self.con_figli(genitore, e, n)?;
            }
            NodeType::ListItem => {
                self.con_figli(genitore, Elemento::nuovo(Tag::Li), n)?;
            }
            NodeType::TaskList => {
                self.con_figli(
                    genitore,
                    Elemento::nuovo(Tag::Ul).con("data-type", "taskList"),
                    n,
                )?;
            }
            NodeType::TaskItem => {
                let li = self.albero.appendi_elemento(
                    genitore,
                    Elemento::nuovo(Tag::Li).con("data-type", "taskItem"),
                );
                let label = self
                    .albero
                    .appendi_elemento(li, Elemento::nuovo(Tag::Label));
                let mut input = Elemento::nuovo(Tag::Input).con("type", "checkbox");
                if js::vero(&attr_nodo(n, "checked")) {
                    input = input.con("checked", "checked");
                }
                self.albero.appendi_elemento(label, input);
                self.albero
                    .appendi_elemento(label, Elemento::nuovo(Tag::Span));
                self.con_figli(li, Elemento::nuovo(Tag::Div), n)?;
            }
            NodeType::CodeBlock => {
                let pre = self
                    .albero
                    .appendi_elemento(genitore, Elemento::nuovo(Tag::Pre));
                let lingua = attr_nodo(n, "language");
                let mut code = Elemento::nuovo(Tag::Code);
                if js::vero(&lingua) {
                    code = code.con(
                        "class",
                        js::valore_attributo_html(&format!("language-{}", js::a_stringa(&lingua))),
                    );
                }
                self.con_figli(pre, code, n)?;
            }
            NodeType::HorizontalRule => {
                self.albero
                    .appendi_elemento(genitore, Elemento::nuovo(Tag::Hr));
            }
            NodeType::HardBreak => {
                self.albero
                    .appendi_elemento(genitore, Elemento::nuovo(Tag::Br));
            }
            NodeType::Image => {
                let mut e = Elemento::nuovo(Tag::Img);
                e = con_attributo(e, "src", &attr_nodo(n, "src"));
                e = con_attributo(e, "alt", &attr_nodo(n, "alt"));
                e = con_attributo(e, "title", &attr_nodo(n, "title"));
                let v = attr_nodo(n, "relativeSrc");
                if js::vero(&v) {
                    e = con_attributo(e, "data-relative-src", &v);
                }
                e = con_attributo(e, "data-width", &attr_nodo(n, "width"));
                for (attr, html) in [
                    ("widthPreset", "data-width-preset"),
                    ("caption", "data-caption"),
                ] {
                    let v = attr_nodo(n, attr);
                    if js::vero(&v) {
                        e = con_attributo(e, html, &v);
                    }
                }
                if js::vero(&attr_nodo(n, "placeholder")) {
                    e = e.con("data-placeholder", "true");
                }
                e = con_attributo(e, "data-ph-width", &attr_nodo(n, "phWidth"));
                e = con_attributo(e, "data-ph-height", &attr_nodo(n, "phHeight"));
                self.albero.appendi_elemento(genitore, e);
            }
            NodeType::Table => {
                let tabella = self
                    .albero
                    .appendi_elemento(genitore, Elemento::nuovo(Tag::Table));
                self.con_figli(tabella, Elemento::nuovo(Tag::Tbody), n)?;
            }
            NodeType::TableRow => {
                self.con_figli(genitore, Elemento::nuovo(Tag::Tr), n)?;
            }
            NodeType::TableCell => {
                self.con_figli(genitore, Elemento::nuovo(Tag::Td), n)?;
            }
            NodeType::TableHeader => {
                self.con_figli(genitore, Elemento::nuovo(Tag::Th), n)?;
            }
            NodeType::MathBlock => {
                // `prepareForTurndown` mette il LaTeX in un <pre>: turndown non ne tocca gli spazi.
                let div = self.albero.appendi_elemento(
                    genitore,
                    Elemento::nuovo(Tag::Div).con("data-type", "math-block"),
                );
                let pre = self.albero.appendi_elemento(div, Elemento::nuovo(Tag::Pre));
                self.contenuto(pre, &n.content)?;
                // Il parser HTML scarta un a capo subito dopo `<pre>`.
                let primo = self.albero.primo(pre);
                if primo != super::albero::NESSUNO
                    && self.albero.e_testo(primo)
                    && self.albero.dati(primo).starts_with('\n')
                {
                    let resto = self.albero.dati(primo)[1..].to_owned();
                    if resto.is_empty() {
                        self.albero.rimuovi(primo);
                    } else {
                        self.albero.imposta_dati(primo, resto);
                    }
                }
            }
            NodeType::MathInline => {
                self.con_figli(
                    genitore,
                    Elemento::nuovo(Tag::Span).con("data-type", "math-inline"),
                    n,
                )?;
            }
            NodeType::MermaidDiagram => {
                let div = self.albero.appendi_elemento(
                    genitore,
                    Elemento::nuovo(Tag::Div).con("data-type", "mermaid-diagram"),
                );
                let pre = self.albero.appendi_elemento(div, Elemento::nuovo(Tag::Pre));
                self.con_figli(pre, Elemento::nuovo(Tag::Code), n)?;
            }
            NodeType::Callout => {
                let e = con_attributo(
                    Elemento::nuovo(Tag::Div).con("data-type", "callout"),
                    "data-callout-type",
                    &attr_nodo(n, "type"),
                );
                self.con_figli(genitore, e, n)?;
            }
            NodeType::FootnoteRef => {
                let indice = js::a_stringa(&attr_nodo(n, "index"));
                let sup = self.albero.appendi_elemento(
                    genitore,
                    Elemento::nuovo(Tag::Sup).con("data-footnote-ref", ""),
                );
                self.albero.appendi_testo(sup, &js::testo_html(&indice));
            }
            NodeType::FootnoteContent => {
                let indice = js::a_stringa(&attr_nodo(n, "index"));
                let div = self.albero.appendi_elemento(
                    genitore,
                    Elemento::nuovo(Tag::Div).con("data-footnote-content", ""),
                );
                let dietro = self.albero.appendi_elemento(
                    div,
                    Elemento::nuovo(Tag::Span).con("class", "lettera-footnote-back"),
                );
                self.albero
                    .appendi_testo(dietro, &js::testo_html(&format!("{indice}. ")));
                self.con_figli(
                    div,
                    Elemento::nuovo(Tag::Span).con("class", "lettera-footnote-text"),
                    n,
                )?;
            }
            NodeType::Variable => {
                let chiave = attr_nodo(n, "key");
                let mut e = Elemento::nuovo(Tag::Span).con("data-type", "variable");
                let testo = js::attributo(&chiave);
                if let Some(t) = &testo {
                    e = e.con("data-key", js::valore_attributo_html(t));
                }
                let span = self.albero.appendi_elemento(genitore, e);
                // `prepareForTurndown` dà alla variabile la sua chiave come testo, se ha `data-key`.
                if let Some(t) = testo {
                    self.albero
                        .appendi_testo(span, &format!("{{{{{}}}}}", js::testo_html(&t)));
                }
            }
            NodeType::LayoutRow => {
                self.con_figli(
                    genitore,
                    Elemento::nuovo(Tag::Div).con("data-type", "layout-row"),
                    n,
                )?;
            }
            NodeType::LayoutColumn => {
                let mut e = Elemento::nuovo(Tag::Div).con("data-type", "layout-column");
                let larghezza = attr_nodo(n, "width");
                if js::vero(&larghezza) {
                    e = con_attributo(e, "data-width", &larghezza);
                }
                self.con_figli(genitore, e, n)?;
            }
            NodeType::Doc | NodeType::FootnoteRenumber => {
                return Err(Errore::NodoNonScrivibile(n.kind.nome().to_owned()))
            }
            NodeType::Altro(nome) => return Err(Errore::NodoNonScrivibile(nome.clone())),
        }
        Ok(())
    }
}
