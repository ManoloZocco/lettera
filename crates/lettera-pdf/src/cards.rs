//! Some short texts as cards: each one is a page of its own, with the letters that it asks for.

use lettera_model::Node;

use crate::{Error, Pages, Resources, compile, source};

/// What is behind the text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Background {
    /// One colour.
    Plain([u8; 3]),
    /// From a colour to another.
    Gradient {
        /// The first colour.
        from: [u8; 3],
        /// The last one.
        to: [u8; 3],
        /// Where it goes, in degrees: from the bottom to the top, and then clockwise.
        angle: f64,
    },
}

/// The line above or below the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Strip {
    /// What it says.
    pub text: String,
    /// Its font.
    pub font: String,
    /// The number of the card, and if it is on the left.
    pub number: Option<(String, bool)>,
}

/// A short text over the cards.
#[derive(Debug, Clone, PartialEq)]
pub struct Mark {
    /// What it says.
    pub text: String,
    /// Left or right, and top or bottom, as -1 and 1; two zeros are the middle.
    pub place: (i8, i8),
    /// From 0 to 1.
    pub opacity: f64,
}

/// What all the cards have, with the measures in points.
#[derive(Debug, Clone, PartialEq)]
pub struct CardLook {
    /// The title in the properties of the file.
    pub title: String,
    /// The language, as `it` or `en`.
    pub language: String,
    /// Width and height.
    pub size: (f64, f64),
    /// Top, right, bottom, left.
    pub margins: [f64; 4],
    /// Behind the text.
    pub background: Background,
    /// The background is dark.
    pub is_dark: bool,
    /// The text.
    pub color: [u8; 3],
    /// The height of the lines, in sizes of the text.
    pub line_height: f64,
    /// The space between two paragraphs, besides that of the lines.
    pub paragraph_gap: f64,
    /// The strips: how high they are, the size of their text, and the space around it.
    pub strip: (f64, f64, f64),
    /// Over the cards.
    pub mark: Option<Mark>,
}

/// A card.
#[derive(Debug, Clone)]
pub struct Card {
    /// Its text.
    pub doc: Node,
    /// The size of the letters, in points.
    pub size: f64,
    /// The font, whose files are among the resources.
    pub font: String,
    /// `left`, `center`, `right` or `justify`.
    pub align: Option<&'static str>,
    /// Above the text.
    pub header: Option<Strip>,
    /// Below the text.
    pub footer: Option<Strip>,
}

/// Makes a page of each card. A text that is a little too long is made smaller; one that is much too long is cut.
pub fn lay_out_cards(
    cards: &[Card],
    look: &CardLook,
    resources: &Resources,
) -> Result<Pages, Error> {
    let docs: Vec<&Node> = cards.iter().map(|card| &card.doc).collect();
    compile(
        &docs,
        look.is_dark,
        resources,
        &|has_picture, diagrams, refused| {
            source::cards(cards, look, has_picture, diagrams, refused)
        },
    )
}
