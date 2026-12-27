//! The text of a block, ready to be laid out: what is shown, how it looks, and which position of
//! the document each byte comes from.

use std::fmt::Write as _;
use std::ops::Range;

use gpui::{Font, FontStyle, FontWeight, Hsla, Pixels, SharedString, font};
use lettera_doc::Node;
use lettera_model::{MarkType, NodeType, Value};

use crate::formula::Formula;
use crate::pictures::Extent;
use crate::style::Style;
use crate::syntax::Token;

/// In the box of a variable, from the text to the outside of its line, and around the box.
pub(crate) const BOX_SPACE: Pixels = gpui::px(7.);
pub(crate) const BOX_AROUND: Pixels = gpui::px(2.);

/// How a piece of text looks.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Look {
    pub font: Font,
    pub size: Pixels,
    pub color: Hsla,
    pub background: Option<Hsla>,
    /// The line around it, with a little space inside: that of the code.
    pub edge: Option<Hsla>,
    /// It is in a box of its own, with some space around it: a variable.
    pub is_boxed: bool,
    /// It is highlighted: its background goes a little beyond the text.
    pub is_lit: bool,
    pub underline: bool,
    pub strike: bool,
    /// How much it is raised, in pixels.
    pub raise: Pixels,
}

impl Look {
    pub fn text(style: &Style) -> Self {
        let mut font = font(style.font.clone());
        font.features = style.features.clone();
        Look {
            font,
            size: style.size,
            color: style.colors.text,
            background: None,
            edge: None,
            is_boxed: false,
            is_lit: false,
            underline: false,
            strike: false,
            raise: Pixels::ZERO,
        }
    }

    pub fn code(style: &Style) -> Self {
        Look {
            font: font(style.code_font.clone()),
            size: style.size * 0.78,
            ..Look::text(style)
        }
    }

    /// The space between the text and the end of what is around it.
    pub fn inset(&self) -> Pixels {
        match self.edge {
            Some(_) if self.is_boxed => BOX_SPACE + BOX_AROUND,
            Some(_) => self.size * 0.35 + gpui::px(1.),
            None if self.is_lit => self.size * 0.1,
            None => Pixels::ZERO,
        }
    }

    pub fn with_mark(mut self, mark: &lettera_doc::Mark, style: &Style) -> Self {
        let color = || match mark.attrs().get("color") {
            Some(Value::String(color)) => parse_color(color),
            _ => None,
        };
        match mark.kind() {
            MarkType::Bold => self.font.weight = FontWeight::BOLD,
            MarkType::Italic => {
                // Italic in a text that is already italic stands out by being upright.
                self.font.style = match self.font.style {
                    FontStyle::Normal => FontStyle::Italic,
                    _ => FontStyle::Normal,
                }
            }
            MarkType::Underline => self.underline = true,
            MarkType::Strike => self.strike = true,
            MarkType::Code => {
                self.font = font(style.code_font.clone());
                self.font.weight = FontWeight::SEMIBOLD;
                self.edge = Some(style.colors.border);
                self.size *= 0.85;
                self.background = Some(style.colors.surface);
            }
            MarkType::Highlight => {
                self.is_lit = true;
                self.background = Some(color().unwrap_or(style.colors.highlight));
            }
            MarkType::TextStyle => self.color = color().unwrap_or(self.color),
            MarkType::Link => {
                self.color = style.colors.accent;
                self.underline = true;
                if self.font.weight < FontWeight::MEDIUM {
                    self.font.weight = FontWeight::MEDIUM;
                }
            }
            MarkType::Superscript | MarkType::Subscript => {
                let up = if *mark.kind() == MarkType::Superscript {
                    0.4
                } else {
                    -0.2
                };
                self.raise += self.size * up;
                self.size *= 0.75;
            }
            _ => {}
        }
        self
    }
}

/// `#rgb`, `#rrggbb` or `#rrggbbaa`, and the few names that Lettera writes.
pub fn parse_color(text: &str) -> Option<Hsla> {
    let text = text.trim();
    let named = match text {
        "red" => "#ff0000",
        "blue" => "#0000ff",
        "green" => "#008000",
        "yellow" => "#ffff00",
        "orange" => "#ffa500",
        "purple" => "#800080",
        "black" => "#000000",
        "white" => "#ffffff",
        "gray" | "grey" => "#808080",
        other => other,
    };
    if let Some(args) = named
        .strip_prefix("rgb")
        .and_then(|t| t.trim_start_matches('a').strip_prefix('('))
    {
        let mut parts = args
            .trim_end_matches(')')
            .split([',', ' ', '/'])
            .filter(|p| !p.is_empty());
        let mut next = |scale: f32| {
            parts
                .next()
                .and_then(|p| p.parse::<f32>().ok())
                .map(|v| v / scale)
        };
        let (r, g, b) = (next(255.)?, next(255.)?, next(255.)?);
        let a = next(1.).unwrap_or(1.);
        return Some(gpui::Rgba { r, g, b, a }.into());
    }
    gpui::Rgba::try_from(named).ok().map(Into::into)
}

/// A piece of a text with the same look.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Item {
    /// Where it is in the text.
    pub bytes: Range<usize>,
    /// Where it is in the content of the block.
    pub units: Range<usize>,
    pub look: Look,
    /// It is a node: the cursor does not go inside.
    pub atom: bool,
    /// The room that its picture takes, if it is a formula that is drawn.
    pub drawn: Option<Extent>,
}

/// What is in the text where a formula is drawn, or has nothing in it. A line does not break between it
/// and a comma, as it would with the sign of an object.
const FORMULA: &str = "∑";

/// What a leaf is in a plain text.
pub(crate) fn leaf_text(node: &Node) -> String {
    match (node.kind(), node.attrs()) {
        (NodeType::HardBreak, _) => "\n".into(),
        (NodeType::Variable, attrs) => match attrs.get("key") {
            Some(Value::String(key)) => format!("{{{{{key}}}}}"),
            _ => String::new(),
        },
        _ => String::new(),
    }
}

/// The text of a block.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Inline {
    pub text: SharedString,
    pub items: Vec<Item>,
    /// The formulas, by their item.
    pub formulas: Vec<(usize, Formula)>,
}

/// How the formulas are found: which one it is, for a source and a look, and its size if it is known.
pub(crate) type Draw<'a> = &'a dyn Fn(&str, &Look) -> Option<(Formula, Option<Extent>)>;

impl Inline {
    pub fn new(block: &Node, look: &Look, style: &Style) -> Self {
        Self::drawn(block, look, style, &|_, _| None)
    }

    /// A block that is a formula: a single thing, that is drawn.
    pub fn formula(block: &Node, look: &Look, formula: Formula, extent: Extent) -> Self {
        let text = SharedString::from(FORMULA);
        Inline {
            items: vec![Item {
                bytes: 0..text.len(),
                units: 0..block.content().size(),
                look: look.clone(),
                atom: true,
                drawn: Some(extent),
            }],
            text,
            formulas: vec![(0, formula)],
        }
    }

    /// The same as [`Inline::new`], with the formulas drawn.
    pub fn drawn(block: &Node, look: &Look, style: &Style, draw: Draw) -> Self {
        let mut formulas = Vec::new();
        let mut text = String::new();
        let mut items = Vec::new();
        let mut unit = 0;
        for node in block.content().iter() {
            let mut own = look.clone();
            // The code comes last, because it changes the font and the size of the others.
            for mark in node.marks() {
                own = own.with_mark(mark, style);
            }
            let start = text.len();
            let mut drawn = None;
            match node.kind() {
                NodeType::Text => text.push_str(node.text().unwrap_or_default()),
                NodeType::HardBreak => text.push('\n'),
                NodeType::FootnoteRef => {
                    let index = match node.attrs().get("index") {
                        Some(Value::Number(n)) => *n,
                        _ => 0.,
                    };
                    text.push_str(&index.to_string());
                    own.raise += own.size * 0.4;
                    own.size *= 0.75;
                    own.color = style.colors.accent;
                    own.font.weight = FontWeight::SEMIBOLD;
                }
                NodeType::Variable => {
                    let key = match node.attrs().get("key") {
                        Some(Value::String(key)) => key.as_str(),
                        _ => "",
                    };
                    if let Some(values) = &style.variables {
                        let value = values.get(key).filter(|value| !value.is_empty());
                        own.color = match value {
                            Some(_) => style.colors.filled,
                            None => style.colors.empty,
                        };
                        match value {
                            // On one line, as everything in a line.
                            Some(value) => text.push_str(&value.replace(['\n', '\t'], " ")),
                            None => {
                                let _ = write!(text, "{{{key}}}");
                            }
                        }
                        // Its middle is that of the small letters around it.
                        own.raise -= own.size * 0.11;
                        own.size *= 0.667;
                        own.font.weight = FontWeight::SEMIBOLD;
                        own.background = Some(own.color.opacity(0.1));
                        own.edge = Some(own.color.opacity(0.3));
                        own.is_boxed = true;
                    } else {
                        text.push_str(&leaf_text(node));
                        own.color = style.colors.accent;
                        own.background = Some(style.colors.surface);
                    }
                }
                NodeType::MathInline => {
                    // A line break in the source is a space, or the line would be cut in two.
                    let source = node.text_content().replace('\n', " ");
                    if let Some((formula, extent)) = draw(&source, &own) {
                        formulas.push((items.len(), formula));
                        drawn = extent;
                    }
                    if drawn.is_some() || source.trim().is_empty() {
                        text.push_str(FORMULA);
                    } else {
                        text.push_str(&source);
                    }
                    if drawn.is_none() {
                        own.font.style = FontStyle::Italic;
                        own.background = Some(style.colors.surface);
                    }
                }
                _ => text.push('\u{fffc}'),
            }
            let units = unit..unit + node.size();
            unit = units.end;
            items.push(Item {
                bytes: start..text.len(),
                units,
                look: own,
                atom: !node.is_text(),
                drawn,
            });
        }
        Inline {
            text: text.into(),
            items,
            formulas,
        }
    }

    /// Gives the words of the code their colours.
    pub fn colored(mut self, tokens: &[(Range<usize>, Token)], style: &Style) -> Self {
        let mut items = Vec::with_capacity(self.items.len() + tokens.len() * 2);
        let mut tokens = tokens.iter().peekable();
        for item in self.items.drain(..) {
            let mut start = (item.bytes.start, item.units.start);
            // A piece of this item, up to a byte.
            let mut piece = |to: usize, token: Option<Token>| {
                if to <= start.0 {
                    return;
                }
                let units = self.text[start.0..to].encode_utf16().count();
                let mut look = item.look.clone();
                if let Some(token) = token {
                    look.color = style.colors.code.of(token);
                    if token == Token::Comment {
                        look.font.style = FontStyle::Italic;
                    }
                }
                items.push(Item {
                    bytes: start.0..to,
                    units: start.1..start.1 + units,
                    look,
                    atom: false,
                    drawn: None,
                });
                start = (to, start.1 + units);
            };
            if item.atom {
                items.push(item);
                continue;
            }
            while let Some((bytes, token)) =
                tokens.next_if(|(bytes, _)| bytes.end <= item.bytes.end)
            {
                piece(bytes.start, None);
                piece(bytes.end, Some(*token));
            }
            piece(item.bytes.end, None);
        }
        self.items = items;
        self
    }

    /// The byte where a position of the content is shown.
    pub fn byte(&self, unit: usize) -> usize {
        let ix = self.items.partition_point(|item| item.units.end <= unit);
        let Some(item) = self.items.get(ix) else {
            return self.text.len();
        };
        if item.atom {
            return if unit > item.units.start {
                item.bytes.end
            } else {
                item.bytes.start
            };
        }
        let mut at = item.units.start;
        for (byte, c) in self.text[item.bytes.clone()].char_indices() {
            if at >= unit {
                return item.bytes.start + byte;
            }
            at += c.len_utf16();
        }
        item.bytes.end
    }

    /// The position of the content that a byte comes from. Inside a node, the nearest side.
    pub fn unit(&self, byte: usize) -> usize {
        let ix = self.items.partition_point(|item| item.bytes.end <= byte);
        let Some(item) = self.items.get(ix) else {
            return self.items.last().map_or(0, |item| item.units.end);
        };
        if item.atom {
            let middle = item.bytes.start + item.bytes.len().div_ceil(2);
            return if byte < middle {
                item.units.start
            } else {
                item.units.end
            };
        }
        let before = &self.text[item.bytes.start..byte.max(item.bytes.start)];
        item.units.start + before.encode_utf16().count()
    }

    /// The node that contains the byte, if the cursor cannot go inside it.
    pub fn atom_at(&self, byte: usize) -> Option<&Item> {
        let ix = self.items.partition_point(|item| item.bytes.end <= byte);
        self.items
            .get(ix)
            .filter(|item| item.atom && item.bytes.start < byte)
    }
}
