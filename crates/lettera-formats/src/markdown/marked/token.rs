//! The tokens of marked (`src/Tokens.ts`) and those of Lettera's extensions.
//!
//! marked's lexer fills the inline token lists later (`this.lexer.inline(text)` returns an empty
//! array and puts it in a queue): there the tokens hold the index of the list (`Id`) in
//! `Lexer::lists`; where marked fills them right away (emphasis, links, extensions) the tokens
//! hold the `Vec` directly.

use super::js16::U;

/// The index of an inline token list in `Lexer::lists`.
pub(super) type Id = usize;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Alignment {
    Right,
    Center,
    Left,
}

#[derive(Debug, Clone)]
pub(super) struct Cell {
    pub tokens: Id,
    pub header: bool,
    pub align: Option<Alignment>,
}

#[derive(Debug, Clone)]
pub(super) struct ListItem {
    pub raw: U,
    pub task: bool,
    /// `item.checked`: present only if `taskRaw` found the checkbox.
    pub checked: Option<bool>,
    pub text: U,
    pub tokens: Vec<Tok>,
}

/// The marked fields that nobody reads are missing (`Heading.text`, `List.loose`).
#[derive(Debug, Clone)]
pub(super) enum Tok {
    Space {
        raw: U,
    },
    /// `lang`: `None` is `undefined` (indented code has no language).
    Code {
        raw: U,
        text: U,
        lang: Option<U>,
    },
    Heading {
        raw: U,
        depth: usize,
        tokens: Id,
    },
    Hr {
        raw: U,
    },
    Blockquote {
        raw: U,
        text: U,
        tokens: Vec<Tok>,
    },
    List {
        raw: U,
        ordered: bool,
        start: u64,
        items: Vec<ListItem>,
    },
    Html {
        raw: U,
        text: U,
    },
    Def {
        raw: U,
    },
    Table {
        raw: U,
        header: Vec<Cell>,
        rows: Vec<Vec<Cell>>,
    },
    Paragraph {
        raw: U,
        text: U,
        tokens: Id,
    },
    /// `tokens`: present in block text, absent in inline text.
    Text {
        raw: U,
        text: U,
        tokens: Option<Id>,
        escaped: bool,
    },
    Escape {
        raw: U,
        text: U,
    },
    Link {
        raw: U,
        href: U,
        title: U,
        text: U,
        tokens: Vec<Tok>,
    },
    Image {
        raw: U,
        href: U,
        title: U,
        text: U,
        tokens: Vec<Tok>,
    },
    Em {
        raw: U,
        text: U,
        tokens: Vec<Tok>,
    },
    Strong {
        raw: U,
        text: U,
        tokens: Vec<Tok>,
    },
    Del {
        raw: U,
        text: U,
        tokens: Vec<Tok>,
    },
    Codespan {
        raw: U,
        text: U,
    },
    Br {
        raw: U,
    },
    Checkbox {
        raw: U,
        checked: bool,
    },
    // Lettera's extensions (`src/lib/markdown.ts`).
    Callout {
        raw: U,
        kind: U,
        tokens: Vec<Tok>,
    },
    MathBlock {
        raw: U,
        text: U,
    },
    MathInline {
        raw: U,
        text: U,
    },
    Highlight {
        raw: U,
        tokens: Vec<Tok>,
    },
    Superscript {
        raw: U,
        text: U,
    },
    Subscript {
        raw: U,
        text: U,
    },
    FootnoteRef {
        raw: U,
        label: U,
    },
    FootnoteDef {
        raw: U,
        label: U,
        tokens: Vec<Tok>,
    },
    Variable {
        raw: U,
        key: U,
    },
    LayoutRow {
        raw: U,
        tokens: Vec<Tok>,
    },
    LayoutColumn {
        raw: U,
        width: U,
        tokens: Vec<Tok>,
    },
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

    /// `token.raw`, to modify it (`lastToken.raw += '\n'`).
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
