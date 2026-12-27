//! How a document looks: fonts, sizes, colours.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::layout::Align;
use crate::syntax::Token;
use gpui::{FontFeatures, FontWeight, Hsla, Pixels, SharedString, hsla, px, rgba};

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
    /// If the space above a heading is there at the start of the document, too.
    pub airy: bool,
    /// How much the space around a list grows.
    pub list_gap: f32,
    /// How much the space between the items of a list grows.
    pub item_gap: f32,
    /// How much the first line of a paragraph after another one is moved in.
    pub first_indent: f32,
    /// The space at the sides of the document.
    pub side: Pixels,
    /// The largest part of the width that each of them takes.
    pub side_share: f32,
    /// The space above the document.
    pub top: Pixels,
    /// The space below the document.
    pub bottom: Pixels,
    /// The same, as a share of the height of the window: the larger of the two counts.
    pub bottom_share: f32,
    /// The colours.
    pub colors: Colors,
    /// The values of the variables, by their name. Without them a variable shows how it is written.
    pub variables: Option<Rc<BTreeMap<String, String>>>,
    /// What is said in the place of a picture that cannot be shown.
    pub missing: SharedString,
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
    /// A variable that has a value.
    pub filled: Hsla,
    /// A variable that has none.
    pub empty: Hsla,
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
            paragraph_gap: 0.667,
            heading_gap: 1.,
            airy: false,
            list_gap: 1.,
            item_gap: 1.,
            first_indent: 0.,
            top: px(48.),
            bottom: px(240.),
            bottom_share: 0.,
            side: px(40.),
            side_share: 1.,
            colors: Colors::default(),
            variables: None,
            missing: "This picture cannot be shown".into(),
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
            filled: rgba(0x92400eff).into(),
            empty: rgba(0xd4183dff).into(),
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

/// The shape of a heading. Everything but the height of a line is relative to the size of the text.
pub(crate) struct Heading {
    pub size: f32,
    pub above: f32,
    pub below: f32,
    pub line_height: f32,
    pub weight: FontWeight,
}

pub(crate) fn heading(level: u32) -> Heading {
    // What it is where the text is of 18 pixels.
    let (size, above, below, line_height) = match level {
        1 => (32., 40., 16., 1.3),
        2 => (24., 32., 12., 1.35),
        3 => (20., 24., 8., 1.4),
        4 => (18., 32., 8., 1.556),
        5 => (18., 20., 8., 1.5),
        _ => (16.2, 20., 8., 1.5),
    };
    Heading {
        size: size / 18.,
        above: above / 18.,
        below: below / 18.,
        line_height,
        weight: if level == 1 {
            FontWeight::BOLD
        } else {
            FontWeight::SEMIBOLD
        },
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
