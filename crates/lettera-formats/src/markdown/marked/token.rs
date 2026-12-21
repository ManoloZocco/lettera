//! I token di marked (`src/Tokens.ts`) e quelli delle estensioni di Lettera.
//!
//! Il lexer di marked riempie in un secondo momento le liste di token in linea
//! (`this.lexer.inline(testo)` restituisce un array vuoto e lo mette in una coda): lì i token
//! tengono l'indice della lista (`Id`) in `Lexer::liste`; dove marked le riempie subito
//! (enfasi, collegamenti, estensioni) i token tengono direttamente il `Vec`.

use super::js16::U;

/// L'indice di una lista di token in linea in `Lexer::liste`.
pub(super) type Id = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Allineamento {
    Destra,
    Centro,
    Sinistra,
}

#[derive(Debug, Clone)]
pub(super) struct Cella {
    pub tokens: Id,
    pub header: bool,
    pub align: Option<Allineamento>,
}

#[derive(Debug, Clone)]
pub(super) struct Voce {
    pub raw: U,
    pub task: bool,
    /// `item.checked`: c'è solo se `taskRaw` ha trovato la casella.
    pub checked: Option<bool>,
    pub text: U,
    pub tokens: Vec<Tok>,
}

/// Mancano i campi di marked che nessuno legge (`Heading.text`, `List.loose`).
#[derive(Debug, Clone)]
pub(super) enum Tok {
    Space { raw: U },
    /// `lang`: `None` è `undefined` (il codice rientrato non ha lingua).
    Code { raw: U, text: U, lang: Option<U> },
    Heading { raw: U, depth: usize, tokens: Id },
    Hr { raw: U },
    Blockquote { raw: U, text: U, tokens: Vec<Tok> },
    List { raw: U, ordered: bool, start: u64, items: Vec<Voce> },
    Html { raw: U, text: U },
    Def { raw: U },
    Table { raw: U, header: Vec<Cella>, rows: Vec<Vec<Cella>> },
    Paragraph { raw: U, text: U, tokens: Id },
    /// `tokens`: presente nel testo di blocco, assente in quello in linea.
    Text { raw: U, text: U, tokens: Option<Id>, escaped: bool },
    Escape { raw: U, text: U },
    Link { raw: U, href: U, title: U, text: U, tokens: Vec<Tok> },
    Image { raw: U, href: U, title: U, text: U, tokens: Vec<Tok> },
    Em { raw: U, text: U, tokens: Vec<Tok> },
    Strong { raw: U, text: U, tokens: Vec<Tok> },
    Del { raw: U, text: U, tokens: Vec<Tok> },
    Codespan { raw: U, text: U },
    Br { raw: U },
    Checkbox { raw: U, checked: bool },
    // Le estensioni di Lettera (`src/lib/markdown.ts`).
    Callout { raw: U, kind: U, tokens: Vec<Tok> },
    MathBlock { raw: U, text: U },
    MathInline { raw: U, text: U },
    Highlight { raw: U, tokens: Vec<Tok> },
    Superscript { raw: U, text: U },
    Subscript { raw: U, text: U },
    FootnoteRef { raw: U, label: U },
    FootnoteDef { raw: U, label: U, tokens: Vec<Tok> },
    Variable { raw: U, key: U },
    LayoutRow { raw: U, tokens: Vec<Tok> },
    LayoutColumn { raw: U, width: U, tokens: Vec<Tok> },
}

impl Tok {
    /// `token.raw`.
    pub fn raw(&self) -> &U {
        match self {
            Tok::Space { raw }
            | Tok::Code { raw, .. }
            | Tok::Heading { raw, .. }
            | Tok::Hr { raw }
            | Tok::Blockquote { raw, .. }
            | Tok::List { raw, .. }
            | Tok::Html { raw, .. }
            | Tok::Def { raw }
            | Tok::Table { raw, .. }
            | Tok::Paragraph { raw, .. }
            | Tok::Text { raw, .. }
            | Tok::Escape { raw, .. }
            | Tok::Link { raw, .. }
            | Tok::Image { raw, .. }
            | Tok::Em { raw, .. }
            | Tok::Strong { raw, .. }
            | Tok::Del { raw, .. }
            | Tok::Codespan { raw, .. }
            | Tok::Br { raw }
            | Tok::Checkbox { raw, .. }
            | Tok::Callout { raw, .. }
            | Tok::MathBlock { raw, .. }
            | Tok::MathInline { raw, .. }
            | Tok::Highlight { raw, .. }
            | Tok::Superscript { raw, .. }
            | Tok::Subscript { raw, .. }
            | Tok::FootnoteRef { raw, .. }
            | Tok::FootnoteDef { raw, .. }
            | Tok::Variable { raw, .. }
            | Tok::LayoutRow { raw, .. }
            | Tok::LayoutColumn { raw, .. } => raw,
        }
    }

    /// `token.raw` da modificare (`lastToken.raw += '\n'`).
    pub fn raw_mut(&mut self) -> &mut U {
        match self {
            Tok::Space { raw }
            | Tok::Code { raw, .. }
            | Tok::Heading { raw, .. }
            | Tok::Hr { raw }
            | Tok::Blockquote { raw, .. }
            | Tok::List { raw, .. }
            | Tok::Html { raw, .. }
            | Tok::Def { raw }
            | Tok::Table { raw, .. }
            | Tok::Paragraph { raw, .. }
            | Tok::Text { raw, .. }
            | Tok::Escape { raw, .. }
            | Tok::Link { raw, .. }
            | Tok::Image { raw, .. }
            | Tok::Em { raw, .. }
            | Tok::Strong { raw, .. }
            | Tok::Del { raw, .. }
            | Tok::Codespan { raw, .. }
            | Tok::Br { raw }
            | Tok::Checkbox { raw, .. }
            | Tok::Callout { raw, .. }
            | Tok::MathBlock { raw, .. }
            | Tok::MathInline { raw, .. }
            | Tok::Highlight { raw, .. }
            | Tok::Superscript { raw, .. }
            | Tok::Subscript { raw, .. }
            | Tok::FootnoteRef { raw, .. }
            | Tok::FootnoteDef { raw, .. }
            | Tok::Variable { raw, .. }
            | Tok::LayoutRow { raw, .. }
            | Tok::LayoutColumn { raw, .. } => raw,
        }
    }
}
