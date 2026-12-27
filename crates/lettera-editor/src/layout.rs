//! Lines of text: where they break, where each glyph goes, where the cursor can stop.
//!
//! GPUI lays out a text with a single size and does not say where the cursor goes when the text
//! is not aligned to the left. Here GPUI only shapes the text, and the lines are made by us.

use std::ops::Range;

use gpui::{
    Bounds, FontId, GlyphId, Hsla, Pixels, Point, StrikethroughStyle, TextRun, UnderlineStyle,
    Window, fill, point, px, size,
};

use crate::inline::BOX_AROUND;
use unicode_linebreak::{BreakOpportunity, linebreaks};
use unicode_segmentation::UnicodeSegmentation;

use crate::inline::{Inline, Look};

/// How the lines are placed between the two sides.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Align {
    /// At the left.
    #[default]
    Left,
    /// In the middle.
    Center,
    /// At the right.
    Right,
    /// As wide as the column, except the last one.
    Justify,
}

/// What the lines of a text depend on, besides the text.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Shape {
    pub width: Pixels,
    pub align: Align,
    /// The height of a line, relative to the size of its text.
    pub line_height: f32,
    /// How much the first line is moved in.
    pub indent: Pixels,
    /// The look of the text when there is none.
    pub base: Look,
}

#[derive(Debug)]
struct Glyph {
    byte: usize,
    /// From the left of the text, and from the baseline.
    at: Point<Pixels>,
    id: GlyphId,
    font: FontId,
    item: usize,
    emoji: bool,
}

/// A place where the cursor can be.
#[derive(Debug, Clone, Copy)]
struct Stop {
    byte: usize,
    x: Pixels,
}

/// A line.
#[derive(Debug)]
pub(crate) struct Line {
    /// The text of the line, without the line break that ends it.
    pub bytes: Range<usize>,
    pub top: Pixels,
    pub height: Pixels,
    baseline: Pixels,
    glyphs: Vec<Glyph>,
    /// In order. The first is the start of the line, the last is its end.
    stops: Vec<Stop>,
    /// The pieces with the same look, from an x to another.
    spans: Vec<(usize, Pixels, Pixels)>,
}

impl Look {
    /// The lines under and through a piece of text.
    fn paint_lines(
        &self,
        baseline: Point<Pixels>,
        (from, to): (Pixels, Pixels),
        color: Hsla,
        window: &mut Window,
    ) {
        let start = baseline + point(from, -self.raise);
        let (color, thickness) = (Some(color), px(1.));
        if self.underline {
            let style = UnderlineStyle {
                color,
                thickness,
                wavy: false,
            };
            window.paint_underline(start + point(px(0.), px(2.)), to - from, &style);
        }
        if self.strike {
            let style = StrikethroughStyle { color, thickness };
            let start = start - point(px(0.), self.size * 0.28);
            window.paint_strikethrough(start, to - from, &style);
        }
    }
}

impl Line {
    fn x(&self, byte: usize) -> Pixels {
        let ix = self.stops.partition_point(|stop| stop.byte < byte);
        self.stops
            .get(ix)
            .or(self.stops.last())
            .map_or(Pixels::ZERO, |s| s.x)
    }

    /// Where the first and the last glyph start.
    #[cfg(test)]
    pub fn from(&self) -> Pixels {
        self.glyphs.first().map_or(Pixels::ZERO, |glyph| glyph.at.x)
    }

    #[cfg(test)]
    pub fn to(&self) -> Pixels {
        self.glyphs.last().map_or(Pixels::ZERO, |glyph| glyph.at.x)
    }

    pub fn bottom(&self) -> Pixels {
        self.top + self.height
    }

    /// Where the text of the line starts and ends.
    pub fn ends(&self) -> (Pixels, Pixels) {
        let x = |stop: Option<&Stop>| stop.map_or(Pixels::ZERO, |stop| stop.x);
        (x(self.stops.first()), x(self.stops.last()))
    }
}

/// The lines of a text.
#[derive(Debug)]
pub(crate) struct Paragraph {
    pub lines: Vec<Line>,
    pub height: Pixels,
}

/// A place in a text for the cursor. Where a line is broken, the same byte is both at the end of
/// it and at the start of the next one: `upstream` says which.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caret {
    pub byte: usize,
    pub upstream: bool,
}

/// The text between two line breaks, shaped as if it were on a single line.
struct Shaped {
    glyphs: Vec<(usize, Glyph)>,
    stops: Vec<Stop>,
    /// Where a text with something around it begins, and its space before the text.
    insets: Vec<(usize, Pixels)>,
}

impl Shaped {
    /// The x of a byte, and the index of its stop.
    fn stop(&self, byte: usize) -> usize {
        self.stops
            .partition_point(|stop| stop.byte < byte)
            .min(self.stops.len() - 1)
    }

    fn x(&self, byte: usize) -> Pixels {
        self.stops[self.stop(byte)].x
    }

    /// The x where a line that begins with a byte begins.
    fn start(&self, byte: usize) -> Pixels {
        let inset = self.insets.iter().find(|(at, _)| *at == byte);
        self.x(byte) - inset.map_or(Pixels::ZERO, |(_, inset)| *inset)
    }
}

fn shape(inline: &Inline, piece: Range<usize>, tab: Pixels, window: &Window) -> Shaped {
    let mut shaped = Shaped {
        glyphs: Vec::new(),
        stops: Vec::new(),
        insets: Vec::new(),
    };
    let edged = |ix: Option<usize>| {
        ix.and_then(|ix| inline.items.get(ix))
            .is_some_and(|item| item.look.inset() > Pixels::ZERO)
    };
    let mut x = Pixels::ZERO;
    let mut first = inline
        .items
        .partition_point(|item| item.bytes.end <= piece.start);
    let mut at = piece.start;
    while at < piece.end {
        let Some(item) = inline.items.get(first) else {
            break;
        };
        if inline.text.as_bytes()[at] == b'\t' {
            shaped.stops.push(Stop { byte: at, x });
            x = tab * ((x / tab).floor() + 1.);
            at += 1;
            if at >= item.bytes.end {
                first += 1;
            }
            continue;
        }
        if let Some(drawn) = item.drawn {
            shaped.stops.push(Stop { byte: at, x });
            x += drawn.size.width;
            at = item.bytes.end;
            first += 1;
            continue;
        }
        if edged(Some(first)) && at == item.bytes.start && !edged(first.checked_sub(1)) {
            x += item.look.inset();
            shaped.insets.push((at, item.look.inset()));
        }
        // The pieces with the same size are shaped together.
        let start = at;
        let first_item = first;
        let mut runs = Vec::new();
        while let Some(next) = inline.items.get(first) {
            if at >= piece.end
                || next.drawn.is_some()
                || next.look.size != item.look.size
                || next.look.raise != item.look.raise
                || next.look.edge != item.look.edge
                || next.look.is_lit != item.look.is_lit
            {
                break;
            }
            let mut end = next.bytes.end.min(piece.end);
            let tab = inline.text[at..end].find('\t');
            if let Some(tab) = tab {
                end = at + tab;
            }
            if end > at {
                runs.push(TextRun {
                    len: end - at,
                    font: next.look.font.clone(),
                    color: next.look.color,
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            at = end;
            if tab.is_some() {
                break;
            }
            if at >= next.bytes.end {
                first += 1;
            }
        }
        let text = &inline.text[start..at];
        let line = window
            .text_system()
            .layout_line(text, item.look.size, &runs, None);
        // Where each glyph starts, in the order of the text.
        let mut starts = Vec::new();
        for run in &line.runs {
            for glyph in run.glyphs.iter() {
                let byte = start + glyph.index;
                let owner = first_item
                    + inline.items[first_item..].partition_point(|item| item.bytes.end <= byte);
                starts.push(Stop {
                    byte,
                    x: x + glyph.position.x,
                });
                shaped.glyphs.push((
                    byte,
                    Glyph {
                        byte,
                        at: point(x + glyph.position.x, glyph.position.y - item.look.raise),
                        id: glyph.id,
                        font: run.font_id,
                        item: owner.min(inline.items.len() - 1),
                        emoji: glyph.is_emoji,
                    },
                ));
            }
        }
        starts.sort_by_key(|stop| stop.byte);
        starts.dedup_by_key(|stop| stop.byte);
        let end = Stop {
            byte: at,
            x: x + line.width,
        };
        let mut ix = 0;
        for (offset, _) in text.grapheme_indices(true) {
            let byte = start + offset;
            while starts.get(ix + 1).is_some_and(|next| next.byte <= byte) {
                ix += 1;
            }
            // Inside a ligature the cursor goes in proportion.
            let from = starts.get(ix).copied().unwrap_or(end);
            let to = starts.get(ix + 1).copied().unwrap_or(end);
            let part = if byte > from.byte && to.byte > from.byte {
                (byte - from.byte) as f32 / (to.byte - from.byte) as f32
            } else {
                0.
            };
            shaped.stops.push(Stop {
                byte,
                x: from.x + (to.x - from.x) * part,
            });
        }
        x += line.width;
        if edged(Some(first_item)) && first > first_item && !edged(Some(first)) {
            x += item.look.inset();
        }
    }
    shaped.stops.push(Stop { byte: piece.end, x });
    // A node is a single thing: the cursor does not stop inside.
    shaped
        .stops
        .retain(|stop| inline.atom_at(stop.byte).is_none());
    shaped
}

/// Where the lines of a piece end.
fn break_lines(
    text: &str,
    piece: &Range<usize>,
    shaped: &Shaped,
    shape: &Shape,
    first: bool,
) -> Vec<usize> {
    let mut ends = Vec::new();
    let mut start = piece.start;
    let mut fit = piece.start;
    // Half a pixel of tolerance, for what the sums of the widths lose.
    let room = |line: usize| {
        let indent = if line == 0 && first {
            shape.indent
        } else {
            Pixels::ZERO
        };
        (shape.width - indent).max(px(1.)) + px(0.5)
    };
    // Other than the line break: those that come from other programs with a pasted text.
    let forced = ['\u{b}', '\u{c}', '\r', '\u{85}', '\u{2028}', '\u{2029}'];
    if shaped.x(piece.end) <= room(0) && !text[piece.clone()].contains(forced) {
        return vec![piece.end];
    }
    for (offset, kind) in linebreaks(&text[piece.clone()]) {
        let end = piece.start + offset;
        // The spaces at the end of a line do not count.
        let ink = |from: usize| from + text[from..end].trim_end_matches(' ').len();
        if shaped.x(ink(start)) - shaped.start(start) > room(ends.len()) {
            if fit > start {
                ends.push(fit);
                start = fit;
            }
            // A word longer than the line is broken where it has to be.
            while shaped.x(ink(start)) - shaped.start(start) > room(ends.len()) {
                let limit = shaped.start(start) + room(ends.len());
                let from = shaped.stop(start);
                let over = from + shaped.stops[from..].partition_point(|stop| stop.x <= limit);
                let cut = shaped.stops[(over - 1).max(from + 1).min(shaped.stops.len() - 1)].byte;
                if cut >= end {
                    break;
                }
                ends.push(cut);
                start = cut;
            }
        }
        fit = end;
        if kind == BreakOpportunity::Mandatory && end < piece.end {
            ends.push(end);
            start = end;
        }
    }
    ends.push(piece.end);
    ends
}

impl Paragraph {
    pub fn new(inline: &Inline, how: &Shape, window: &Window) -> Self {
        let mut lines: Vec<Line> = Vec::new();
        let mut top = Pixels::ZERO;
        let text = inline.text.as_ref();
        let tab = how.base.size * 2.;
        let strut = extent(&how.base, how, window);
        let extents: Vec<_> = inline
            .items
            .iter()
            .map(|item| match item.drawn {
                Some(drawn) => (drawn.baseline, drawn.size.height - drawn.baseline),
                None => extent(&item.look, how, window),
            })
            .collect();
        let mut start = 0;
        for part in text.split('\n') {
            let piece = start..start + part.len();
            start = piece.end + 1;
            let mut shaped = shape(inline, piece.clone(), tab, window);
            // In the order of the text, to be given to the lines one after the other.
            shaped.glyphs.sort_by_key(|(byte, _)| *byte);
            let ends = break_lines(text, &piece, &shaped, how, lines.is_empty());
            let mut glyphs = std::mem::take(&mut shaped.glyphs).into_iter().peekable();
            let mut from = piece.start;
            for (ix, end) in ends.iter().copied().enumerate() {
                let bytes = from..end;
                from = end;
                let ink = bytes.start + text[bytes.clone()].trim_end_matches(' ').len();
                let origin = shaped.start(bytes.start);
                let indent = if lines.is_empty() {
                    how.indent
                } else {
                    Pixels::ZERO
                };
                let free = (how.width - indent - (shaped.x(ink) - origin)).max(Pixels::ZERO);
                let range = shaped.stop(bytes.start)..shaped.stop(bytes.end) + 1;
                let mut stops = shaped.stops[range].to_vec();
                // Not those inside a node, which stays as it is.
                let is_space = |stop: &Stop| stop.byte < ink && text.as_bytes()[stop.byte] == b' ';
                let spaces = stops.iter().filter(|stop| is_space(stop)).count();
                let (left, stretch) = match how.align {
                    Align::Left => (indent, Pixels::ZERO),
                    Align::Center => (indent + free / 2., Pixels::ZERO),
                    Align::Right => (indent + free, Pixels::ZERO),
                    Align::Justify if ix + 1 < ends.len() && spaces > 0 => {
                        (indent, free / spaces as f32)
                    }
                    Align::Justify => (indent, Pixels::ZERO),
                };
                let mut passed = 0;
                for stop in &mut stops {
                    stop.x += left - origin + stretch * passed as f32;
                    if is_space(stop) {
                        passed += 1;
                    }
                }
                let items = inline
                    .items
                    .partition_point(|item| item.bytes.end <= bytes.start)
                    ..inline
                        .items
                        .partition_point(|item| item.bytes.start < bytes.end);
                let (above, below) = extents[items.start..items.end.max(items.start)]
                    .iter()
                    .fold(strut, |(a, b), (c, d)| (a.max(*c), b.max(*d)));
                let mut line = Line {
                    top,
                    height: window.pixel_snap(above + below),
                    baseline: above,
                    glyphs: Vec::new(),
                    stops,
                    spans: Vec::new(),
                    bytes,
                };
                while let Some((byte, mut glyph)) = glyphs.next_if(|(byte, _)| *byte < end) {
                    let shift = line.x(byte) - shaped.x(byte);
                    glyph.at.x += shift;
                    line.glyphs.push(glyph);
                }
                for item in items {
                    let range = &inline.items[item].bytes;
                    let to = line.x(range.end.min(ink.max(line.bytes.start)));
                    line.spans
                        .push((item, line.x(range.start.max(line.bytes.start)), to));
                }
                top += line.height;
                lines.push(line);
            }
        }
        Paragraph { lines, height: top }
    }

    /// Where an item is, if it is whole on a line: its left end, on the line of the text.
    pub fn origin_of(&self, item: usize) -> Option<Point<Pixels>> {
        self.lines.iter().find_map(|line| {
            let (_, from, _) = line.spans.iter().find(|(own, ..)| *own == item)?;
            Some(point(*from, line.top + line.baseline))
        })
    }

    /// The line where a cursor is.
    pub fn line_of(&self, caret: Caret) -> usize {
        let ix = self
            .lines
            .partition_point(|line| line.bytes.start <= caret.byte)
            .max(1)
            - 1;
        if caret.upstream && ix > 0 && self.lines[ix - 1].bytes.end == caret.byte {
            return ix - 1;
        }
        ix
    }

    /// Where a cursor is drawn: from its top, as high as the line.
    pub fn caret(&self, caret: Caret) -> Bounds<Pixels> {
        let line = &self.lines[self.line_of(caret)];
        Bounds::new(
            point(line.x(caret.byte), line.top),
            size(px(0.), line.height),
        )
    }

    /// The place for the cursor on a line that is the nearest to an x.
    pub fn closest(&self, line: usize, x: Pixels) -> Caret {
        let line = &self.lines[line];
        let far = |stop: &&Stop| (stop.x - x).abs();
        let nearest = line.stops.iter().min_by(|a, b| far(a).cmp(&far(b)));
        let byte = nearest.map_or(line.bytes.start, |stop| stop.byte);
        Caret {
            byte,
            upstream: byte == line.bytes.end && byte > line.bytes.start,
        }
    }

    /// The place for the cursor that is the nearest to a point.
    pub fn hit(&self, at: Point<Pixels>) -> Caret {
        let line = self.lines.partition_point(|line| line.bottom() <= at.y);
        self.closest(line.min(self.lines.len() - 1), at.x)
    }

    /// The rectangles of a piece of the text, one for each line. `width` is how far a selection
    /// that goes on to the next line reaches.
    pub fn rects(&self, bytes: &Range<usize>, width: Pixels, goes_on: bool) -> Vec<Bounds<Pixels>> {
        let mut rects = Vec::new();
        for (ix, line) in self.lines.iter().enumerate() {
            let last = ix + 1 == self.lines.len();
            if bytes.start > line.bytes.end || bytes.end < line.bytes.start {
                continue;
            }
            // At a line that is broken, the end is the start of the next.
            if bytes.start == line.bytes.end
                && !last
                && self.lines[ix + 1].bytes.start == bytes.start
            {
                continue;
            }
            let from = line.x(bytes.start.max(line.bytes.start));
            let past = if last {
                goes_on
            } else {
                bytes.end > line.bytes.end
            };
            let to = if past {
                width.max(from)
            } else {
                line.x(bytes.end)
            };
            if to > from {
                rects.push(Bounds::from_corners(
                    point(from, line.top),
                    point(to, line.bottom()),
                ));
            }
        }
        rects
    }

    /// Draws the backgrounds of the text.
    pub fn paint_background(&self, inline: &Inline, origin: Point<Pixels>, window: &mut Window) {
        for line in &self.lines {
            for (item, from, to) in &line.spans {
                let look = &inline.items[*item].look;
                let Some(color) = look.background.filter(|_| to > from) else {
                    continue;
                };
                let baseline = line.top + line.baseline - look.raise;
                // The space before the text is there once, however many looks the text has.
                let begins = line.bytes.start <= inline.items[*item].bytes.start
                    && item
                        .checked_sub(1)
                        .is_none_or(|before| inline.items[before].look.inset() == Pixels::ZERO);
                let left = if begins { look.inset() } else { Pixels::ZERO };
                if let Some(edge) = look.edge.filter(|_| look.is_boxed) {
                    let middle = baseline - look.size * 0.41;
                    let high = look.size * 1.333 / 2. + px(3.);
                    let corners = Bounds::from_corners(
                        point(*from - left + BOX_AROUND, middle - high),
                        point(*to - BOX_AROUND, middle + high),
                    );
                    window.paint_quad(
                        fill(corners + origin, color)
                            .corner_radii(px(8.))
                            .border_widths(px(1.))
                            .border_color(edge),
                    );
                    continue;
                }
                if let Some(edge) = look.edge {
                    let corners = Bounds::from_corners(
                        point(*from - left, baseline - look.size * 1.17 - px(1.)),
                        point(*to, baseline + look.size * 0.45 + px(1.)),
                    );
                    window.paint_quad(
                        fill(corners + origin, color)
                            .corner_radii(px(4.))
                            .border_widths(px(1.))
                            .border_color(edge),
                    );
                    continue;
                }
                if look.is_lit {
                    let corners = Bounds::from_corners(
                        point(*from - left, baseline - look.size * 1.23),
                        point(*to, baseline + look.size * 0.36),
                    );
                    window.paint_quad(fill(corners + origin, color).corner_radii(px(2.)));
                    continue;
                }
                let corners = Bounds::from_corners(
                    point(*from - px(1.), baseline - look.size * 1.),
                    point(*to + px(1.), baseline + look.size * 0.32),
                );
                window.paint_quad(fill(corners + origin, color).corner_radii(px(3.)));
            }
        }
    }

    /// Draws the text. What is out of the lit parts, if there are some, is as faded as it is told.
    pub fn paint(
        &self,
        inline: &Inline,
        origin: Point<Pixels>,
        fade: Option<&(Vec<Range<usize>>, f32)>,
        window: &mut Window,
    ) {
        let visible = window.content_mask().bounds;
        for line in &self.lines {
            if origin.y + line.bottom() < visible.top() || origin.y + line.top > visible.bottom() {
                continue;
            }
            let baseline = origin + point(Pixels::ZERO, line.top + line.baseline);
            for (item, from, to) in &line.spans {
                let look = &inline.items[*item].look;
                let Some((lit, opacity)) = fade else {
                    look.paint_lines(baseline, (*from, *to), look.color, window);
                    continue;
                };
                look.paint_lines(baseline, (*from, *to), look.color.opacity(*opacity), window);
                for lit in lit {
                    let (start, end) =
                        (lit.start.max(line.bytes.start), lit.end.min(line.bytes.end));
                    if start < end {
                        let part = (line.x(start).max(*from), line.x(end).min(*to));
                        look.paint_lines(baseline, part, look.color, window);
                    }
                }
            }
            for glyph in &line.glyphs {
                let look = &inline.items[glyph.item].look;
                let at = baseline + glyph.at;
                let color = match fade {
                    Some((lit, opacity)) if !lit.iter().any(|lit| lit.contains(&glyph.byte)) => {
                        look.color.opacity(*opacity)
                    }
                    _ => look.color,
                };
                // A glyph that cannot be drawn leaves a hole: there is nothing better to do.
                let _ = if glyph.emoji {
                    window.paint_emoji(at, glyph.font, glyph.id, look.size)
                } else {
                    window.paint_glyph(at, glyph.font, glyph.id, look.size, color)
                };
            }
        }
    }
}

/// How much of a line a look takes, above and below the baseline.
fn extent(look: &Look, how: &Shape, window: &Window) -> (Pixels, Pixels) {
    let system = window.text_system();
    let font = system.resolve_font(&look.font);
    let (ascent, descent) = (
        system.ascent(font, look.size),
        system.descent(font, look.size).abs(),
    );
    // What is raised or lowered does not make the line taller, or the lines would be uneven.
    if look.raise != Pixels::ZERO {
        return (Pixels::ZERO, Pixels::ZERO);
    }
    let gap = (look.size * how.line_height - ascent - descent) / 2.;
    (ascent + gap, descent + gap)
}
