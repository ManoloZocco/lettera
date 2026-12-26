//! The document for a screen reader.
//!
//! AccessKit wants the text of an editor as `TextRun` nodes below it, one for each line, with
//! what a character is and where words start. The whole document is there, so that it can be read
//! without stopping: the lines are those on the screen for the blocks that are laid out, and the
//! whole paragraphs for the others. The runs of a block are kept until the block changes.

use std::ops::Range;

use gpui::{Bounds, Pixels, Point, accesskit, point, px, size};
use lettera_doc::Node;
use lettera_model::{NodeType, Value};
use unicode_segmentation::UnicodeSegmentation as _;

use crate::flow::{Flow, PlacedText};
use crate::inline::{Inline, Item, Look};
use crate::layout::Caret;
use crate::style::Style;

/// AccessKit keeps the lengths and the starts of the words in a byte.
const MAX: usize = u8::MAX as usize;

/// A piece of a line.
struct Run {
    node: accesskit::Node,
    /// The text that it is a piece of, and which one.
    text: usize,
    bytes: Range<usize>,
    /// From the origin of the block, if it is laid out.
    bounds: Option<Bounds<Pixels>>,
}

/// The runs of a block.
pub(crate) struct Reading {
    /// The texts of the block, with where their content starts.
    texts: Vec<(usize, Inline)>,
    runs: Vec<Run>,
}

/// A place in the runs: which one, and how many characters before.
pub(crate) type Place = (usize, usize);

/// A run in the document: its block, and which one of the block.
pub(crate) type RunKey = (u64, usize);

/// The run of each node, for what the screen reader asks.
pub(crate) type RunIds = std::rc::Rc<std::cell::RefCell<Vec<(accesskit::NodeId, RunKey)>>>;

impl Reading {
    pub fn new(block: &Node, flow: Option<&Flow>, style: &Style) -> Self {
        let mut reading = Reading {
            texts: Vec::new(),
            runs: Vec::new(),
        };
        reading.add(block, 0, flow, style);
        if reading.runs.is_empty() {
            // Something that has no text, such as a rule: it is still a line.
            reading.leaf(block, 0);
        }
        reading
    }

    fn add(&mut self, node: &Node, pos: usize, flow: Option<&Flow>, style: &Style) {
        if node.is_textblock() {
            let start = pos + 1;
            let placed = flow.and_then(|flow| {
                let mut texts = flow.texts.iter().filter(|text| !text.label);
                texts.find(|text| text.start == start && text.shows(node))
            });
            let inline = match placed {
                // A formula that is drawn is read as its source.
                Some(placed) if placed.text.inline.formulas.is_empty() => {
                    placed.text.inline.clone()
                }
                _ => Inline::new(node, &Look::text(style), style),
            };
            let same = placed.filter(|placed| placed.text.inline.formulas.is_empty());
            self.text(start, inline, same);
        } else if node.is_leaf() || node.is_atom() {
            self.leaf(node, pos);
        } else {
            let mut at = pos + 1;
            for child in node.content().iter() {
                self.add(child, at, flow, style);
                at += child.size();
            }
        }
    }

    /// Something that is read as a whole, with its description if it has one.
    fn leaf(&mut self, node: &Node, pos: usize) {
        let text = match (node.kind(), node.attrs().get("alt")) {
            (_, Some(Value::String(alt))) => alt.replace('\n', " "),
            (NodeType::MathBlock, _) => node.text_content().replace('\n', " "),
            _ => String::new(),
        };
        let item = Item {
            bytes: 0..text.len(),
            units: 0..node.size(),
            look: Look::text(&Style::default()),
            drawn: None,
            atom: true,
        };
        let inline = Inline {
            text: text.into(),
            items: vec![item],
            formulas: Vec::new(),
        };
        self.text(pos, inline, None);
    }

    fn text(&mut self, start: usize, inline: Inline, placed: Option<&PlacedText>) {
        let text = self.texts.len();
        let end = inline.text.len();
        let starts: Vec<usize> = match placed {
            Some(placed) => {
                let lines = placed.text.paragraph.lines.iter();
                lines.map(|line| line.bytes.start).collect()
            }
            None => {
                let breaks = inline.text.match_indices('\n').map(|(at, _)| at + 1);
                std::iter::once(0).chain(breaks).collect()
            }
        };
        for (ix, from) in starts.iter().enumerate() {
            let to = starts.get(ix + 1).copied().unwrap_or(end);
            self.line(text, &inline, *from..to, to == end, placed.map(|p| (p, ix)));
        }
        self.texts.push((start, inline));
    }

    fn line(
        &mut self,
        text: usize,
        inline: &Inline,
        bytes: Range<usize>,
        last: bool,
        placed: Option<(&PlacedText, usize)>,
    ) {
        let words: Vec<usize> = inline.text[bytes.clone()]
            .unicode_word_indices()
            .map(|(at, _)| bytes.start + at)
            .collect();
        let mut characters: Vec<Range<usize>> = Vec::new();
        for (at, character) in inline.text[bytes.clone()].grapheme_indices(true) {
            let at = bytes.start + at;
            if character.len() <= MAX {
                characters.push(at..at + character.len());
            } else {
                let parts = character.char_indices();
                characters.extend(parts.map(|(i, c)| at + i..at + i + c.len_utf8()));
            }
        }
        if last {
            // The end of the paragraph is a character too, but not of the text.
            characters.push(bytes.end..bytes.end + 1);
        }
        let first = self.runs.len();
        let count = characters.len().div_ceil(MAX);
        for piece in characters.chunks(MAX) {
            let (Some(from), Some(to)) = (piece.first(), piece.last()) else {
                continue;
            };
            let bytes = from.start..to.end.min(inline.text.len());
            let mut node = accesskit::Node::new(accesskit::Role::TextRun);
            node.set_text_direction(accesskit::TextDirection::LeftToRight);
            let mut value = inline.text[bytes.clone()].to_owned();
            if to.end > inline.text.len() {
                value.push('\n');
            }
            node.set_value(value);
            node.set_character_lengths(piece.iter().map(|c| c.len() as u8).collect::<Vec<_>>());
            let starts = words.iter().filter_map(|word| {
                let ix = piece.binary_search_by(|c| c.start.cmp(word)).ok()?;
                Some(ix as u8)
            });
            node.set_word_starts(starts.collect::<Vec<_>>());
            let bounds = placed.map(|(placed, ix)| {
                let paragraph = &placed.text.paragraph;
                let line = &paragraph.lines[ix];
                let x = |byte: usize| {
                    let byte = byte.min(line.bytes.end);
                    let upstream = byte == line.bytes.end && byte > line.bytes.start;
                    paragraph.caret(Caret { byte, upstream }).left()
                };
                let left = x(from.start);
                let positions = piece.iter().map(|c| f32::from(x(c.start) - left));
                node.set_character_positions(positions.collect::<Vec<_>>());
                let widths = piece.iter().map(|c| f32::from(x(c.end) - x(c.start)));
                node.set_character_widths(widths.collect::<Vec<_>>());
                let width = (x(to.end) - left).max(px(1.));
                Bounds::new(point(left, line.top), size(width, line.height)) + placed.at
            });
            self.runs.push(Run {
                node,
                text,
                bytes,
                bounds,
            });
        }
        debug_assert_eq!(self.runs.len(), first + count);
    }

    /// Where a position is, given from the start of the block.
    pub fn place(&self, pos: usize) -> Place {
        let text = self
            .texts
            .partition_point(|(start, _)| *start <= pos)
            .max(1)
            - 1;
        let (start, inline) = &self.texts[text];
        let byte = inline.byte(pos.saturating_sub(*start));
        let mut runs = self.runs.iter().enumerate().rev();
        let run = runs.find(|(_, run)| run.text == text && run.bytes.start <= byte);
        let Some((ix, run)) = run else { return (0, 0) };
        let mut at = run.bytes.start;
        let lengths = run.node.character_lengths().iter();
        let before = lengths.take_while(|len| {
            at += usize::from(**len);
            at <= byte
        });
        (ix, before.count())
    }

    /// The position of a place, from the start of the block.
    pub fn position(&self, (run, characters): Place) -> Option<usize> {
        let run = self.runs.get(run)?;
        let (start, inline) = &self.texts[run.text];
        let lengths = run.node.character_lengths().iter().take(characters);
        let before: usize = lengths.map(|len| usize::from(*len)).sum();
        let byte = (run.bytes.start + before).min(inline.text.len());
        Some(start + inline.unit(byte))
    }

    /// The nodes for a frame, for a block drawn at `origin`.
    pub fn nodes(
        &self,
        origin: Option<Point<Pixels>>,
        scale: f32,
        language: Option<&str>,
    ) -> impl Iterator<Item = accesskit::Node> {
        self.runs.iter().map(move |run| {
            let mut node = run.node.clone();
            if let Some(language) = language {
                node.set_language(language);
            }
            match (run.bounds, origin) {
                (Some(bounds), Some(origin)) => {
                    let bounds = bounds + origin;
                    let scale_up = |x: Pixels| f64::from(f32::from(x) * scale);
                    node.set_bounds(accesskit::Rect {
                        x0: scale_up(bounds.left()),
                        y0: scale_up(bounds.top()),
                        x1: scale_up(bounds.right()),
                        y1: scale_up(bounds.bottom()),
                    });
                    let scaled = |v: &[f32]| v.iter().map(|x| x * scale).collect::<Vec<_>>();
                    let positions = node.character_positions().map(scaled);
                    let widths = node.character_widths().map(scaled);
                    node.set_character_positions(positions.unwrap_or_default());
                    node.set_character_widths(widths.unwrap_or_default());
                }
                _ => {
                    node.clear_character_positions();
                    node.clear_character_widths();
                }
            }
            node
        })
    }

    /// Does a run go on in the next one, on the same line?
    pub fn goes_on(&self, run: usize) -> bool {
        let (Some(this), Some(next)) = (self.runs.get(run), self.runs.get(run + 1)) else {
            return false;
        };
        this.text == next.text && this.node.character_lengths().len() == MAX
    }

    #[cfg(test)]
    pub fn texts(&self) -> Vec<&str> {
        self.runs
            .iter()
            .filter_map(|run| run.node.value())
            .collect()
    }
}

/// All that is said to the screen reader in a frame. A run is known by its block and its index.
pub(crate) struct Spoken {
    pub nodes: Vec<(RunKey, bool, accesskit::Node)>,
    /// The anchor and the head.
    pub selection: [(RunKey, usize); 2],
    pub language: Option<String>,
    pub ids: RunIds,
}

impl Spoken {
    /// The part of the text that is on the screen, in units of UTF-16: from `top` to `bottom`, in the
    /// pixels of the nodes. All of it, if nothing was drawn yet.
    #[cfg(any(test, target_os = "macos"))]
    pub fn visible(&self, top: f64, bottom: f64) -> Range<usize> {
        let mut at = 0;
        let mut shown: Option<Range<usize>> = None;
        for (.., node) in &self.nodes {
            let start = at;
            at += node.value().unwrap_or_default().encode_utf16().count();
            if node
                .bounds()
                .is_some_and(|it| it.y1 > top && it.y0 < bottom)
            {
                shown = Some(shown.map_or(start, |shown| shown.start)..at);
            }
        }
        shown.unwrap_or(0..at)
    }

    pub fn push(self, builder: &mut gpui::A11ySubtreeBuilder) {
        let ids: Vec<_> = self
            .nodes
            .iter()
            .map(|(key, ..)| (builder.synthetic_node_id(key), *key))
            .collect();
        let text: String = self
            .nodes
            .iter()
            .filter_map(|(.., node)| node.value())
            .collect();
        let mut previous = None;
        for (ix, (_, goes_on, mut node)) in self.nodes.into_iter().enumerate() {
            if let Some(previous) = previous.take() {
                node.set_previous_on_line(previous);
            }
            if goes_on {
                node.set_next_on_line(ids[ix + 1].0);
                previous = Some(ids[ix].0);
            }
            builder.push_child(ids[ix].0, node);
        }
        let [anchor, focus] =
            self.selection
                .map(|(key, character_index)| accesskit::TextPosition {
                    node: builder.synthetic_node_id(key),
                    character_index,
                });
        let parent = builder.parent_node();
        // AccessKit gives no value to a text of many lines: VoiceOver would find it empty.
        parent.set_value(text);
        parent.set_text_selection(accesskit::TextSelection { anchor, focus });
        if let Some(language) = self.language {
            parent.set_language(language);
        }
        *self.ids.borrow_mut() = ids;
    }
}
