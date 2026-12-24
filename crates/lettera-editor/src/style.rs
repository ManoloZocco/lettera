//! How a document looks: fonts, sizes, colours.

use crate::layout::Align;
use crate::syntax::Token;
use gpui::{FontFeatures, Hsla, Pixels, SharedString, hsla, px, rgba};

/// The look of an editor. Sizes that are not in pixels are relative to [`Style::size`].
#[derive(Debug, Clone, PartialEq)]
pub struct Style {
    /// The font of the text.
    pub font: SharedString,
    /// The font of the code.
    pub code_font: SharedString,
    /// The features of the font of the text.
    pub features: FontFeatures,
    /// The size of the text.
    pub size: Pixels,
    /// The height of a line, relative to the size of its text.
    pub line_height: f32,
    /// The widest that the column of text can be.
    pub measure: Pixels,
    /// How the lines are placed, where the document does not say it.
    pub align: Align,
    /// The space after a paragraph.
    pub paragraph_gap: f32,
    /// How much the space after a heading grows.
    pub heading_gap: f32,
    /// How much the space around a list grows.
    pub list_gap: f32,
    /// How much the space between the items of a list grows.
    pub item_gap: f32,
    /// How much the first line of a paragraph after another one is moved in.
    pub first_indent: f32,
    /// The space at the sides of the document.
    pub side: Pixels,
    /// The space above the document.
    pub top: Pixels,
    /// The space below the document.
    pub bottom: Pixels,
    /// The colours.
    pub colors: Colors,
}

/// The colours of an editor.
#[derive(Debug, Clone, PartialEq)]
pub struct Colors {
    /// Behind everything.
    pub background: Hsla,
    /// The text.
    pub text: Hsla,
    /// The text that matters less: quotes, notes, captions.
    pub muted: Hsla,
    /// Links, and whatever can be clicked.
    pub accent: Hsla,
    /// Behind the code and the headers of a table.
    pub surface: Hsla,
    /// The lines around things.
    pub border: Hsla,
    /// Behind the highlighted text.
    pub highlight: Hsla,
    /// Under the words that are wrong.
    pub wrong: Hsla,
    /// Behind what a search found.
    pub found: Hsla,
    /// Behind the one where the search is.
    pub current: Hsla,
    /// Behind the selected text.
    pub selection: Hsla,
    /// The cursor.
    pub cursor: Hsla,
    /// The words of the code.
    pub code: CodeColors,
}

/// The colours of the words of the code, by their [`Token`].
#[derive(Debug, Clone, PartialEq)]
#[allow(missing_docs)]
pub struct CodeColors {
    pub keyword: Hsla,
    pub string: Hsla,
    pub number: Hsla,
    pub builtin: Hsla,
    pub function: Hsla,
    pub variable: Hsla,
    pub meta: Hsla,
    pub comment: Hsla,
}

impl CodeColors {
    pub(crate) fn of(&self, token: Token) -> Hsla {
        match token {
            Token::Keyword => self.keyword,
            Token::String => self.string,
            Token::Number => self.number,
            Token::Builtin => self.builtin,
            Token::Function => self.function,
            Token::Variable => self.variable,
            Token::Meta => self.meta,
            Token::Comment => self.comment,
        }
    }
}

impl Default for Style {
    fn default() -> Self {
        Style {
            font: "Literata".into(),
            code_font: "JetBrains Mono".into(),
            features: FontFeatures::default(),
            size: px(18.),
            line_height: 1.8,
            measure: px(680.),
            align: Align::Left,
            paragraph_gap: 1.25,
            heading_gap: 1.,
            list_gap: 1.,
            item_gap: 1.,
            first_indent: 0.,
            top: px(48.),
            bottom: px(240.),
            side: px(40.),
            colors: Colors::default(),
        }
    }
}

impl Default for Colors {
    fn default() -> Self {
        Colors {
            background: rgba(0xffffffff).into(),
            text: rgba(0x000000f2).into(),
            muted: rgba(0x615d59ff).into(),
            accent: rgba(0x0075deff).into(),
            surface: rgba(0xf6f5f4ff).into(),
            border: rgba(0x0000001a).into(),
            highlight: rgba(0xffd54f66).into(),
            wrong: rgba(0xd4183dff).into(),
            found: rgba(0xffd54f66).into(),
            current: rgba(0xff980099).into(),
            selection: hsla(0.58, 0.8, 0.55, 0.25),
            cursor: rgba(0x0075deff).into(),
            code: CodeColors {
                keyword: rgba(0xa626a4ff).into(),
                string: rgba(0x3e7d3dff).into(),
                number: rgba(0x956601ff).into(),
                builtin: rgba(0x966701ff).into(),
                function: rgba(0x2665f0ff).into(),
                variable: rgba(0xd32e1fff).into(),
                meta: rgba(0x696c77ff).into(),
                comment: rgba(0x615d59ff).into(),
            },
        }
    }
}

/// The shape of a heading: its size, and the space above and below, relative to its own size.
pub(crate) fn heading(level: u32) -> (f32, f32, f32) {
    match level {
        1 => (2.667, 0.6, 0.6),
        2 => (1.667, 1.4, 0.8),
        3 => (1.333, 1.5, 0.6),
        _ => (1., 1.6, 0.45),
    }
}

/// The colour of a kind of callout.
pub(crate) fn callout(kind: &str) -> Hsla {
    let color = match kind {
        "warning" | "caution" => 0xf59e0bff,
        "error" => 0xef4444ff,
        "success" | "tip" => 0x22c55eff,
        "note" | "important" => 0x8b5cf6ff,
        _ => 0x3b82f6ff,
    };
    rgba(color).into()
}
