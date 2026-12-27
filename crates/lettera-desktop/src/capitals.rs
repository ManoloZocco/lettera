//! A name in capitals, with some space after each letter, as those of today's app: GPUI has no space between letters.

use std::cell::RefCell;
use std::panic::Location;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, LineLayout, Pixels, SharedString, Style, Window, point, px, size,
};

/// The space after a letter, as a part of its size: `tracking-wider` and `tracking-wide` of Tailwind.
const WIDER: f32 = 0.05;
const WIDE: f32 = 0.025;

pub(crate) struct Capitals {
    text: SharedString,
    space: f32,
}

pub(crate) fn capitals(text: &str) -> Capitals {
    Capitals { text: text.to_uppercase().into(), space: WIDER }
}

impl Capitals {
    /// Nearer to each other.
    pub fn nearer(self) -> Self {
        Self { space: WIDE, ..self }
    }
}

/// The letters, what goes after them if there is no room for all, and how much is between two of them.
#[derive(Default)]
pub(crate) struct Letters {
    line: Arc<LineLayout>,
    dots: Arc<LineLayout>,
    space: Pixels,
}

fn count(line: &LineLayout) -> usize {
    line.runs.iter().map(|run| run.glyphs.len()).sum()
}

/// Where each letter begins, with the space after those before it.
fn places(line: &LineLayout, space: Pixels) -> Vec<Pixels> {
    let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter());
    glyphs.enumerate().map(|(ix, glyph)| glyph.position.x + space * ix as f32).collect()
}

/// How many letters are drawn in some room: all, or as many as leave a place for the dots. `ends` is where each of them ends.
fn fitting(ends: &[Pixels], dots: Pixels, room: Pixels) -> usize {
    // What is lost in rounding cuts nothing.
    if ends.last().is_none_or(|end| *end <= room + px(1.)) {
        return ends.len();
    }
    ends.iter().take_while(|end| **end + dots <= room).count()
}

impl Element for Capitals {
    type RequestLayoutState = Rc<RefCell<Letters>>;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, Self::RequestLayoutState) {
        let letters = Self::RequestLayoutState::default();
        let (text, part, style, kept) = (self.text.clone(), self.space, window.text_style(), letters.clone());
        let layout = window.request_measured_layout(Style::default(), move |known, _, window, _| {
            let font_size = style.font_size.to_pixels(window.rem_size());
            let height = style.line_height.to_pixels(style.font_size, window.rem_size());
            let shape = |text: SharedString| {
                let run = style.to_run(text.len());
                window.text_system().layout_line(text, font_size, &[run], None)
            };
            let (line, dots, space) = (shape(text.clone()), shape("…".into()), font_size * part);
            let width = line.width + space * count(&line) as f32;
            *kept.borrow_mut() = Letters { line, dots, space };
            size(known.width.unwrap_or(width.ceil()), known.height.unwrap_or(height))
        });
        (layout, letters)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut Self::RequestLayoutState, _: &mut Window, _: &mut App) {}

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        letters: &mut Self::RequestLayoutState,
        _: &mut (),
        window: &mut Window,
        _: &mut App,
    ) {
        let Letters { line, dots, space } = &*letters.borrow();
        // The part of the window that is seen can be narrower than the text.
        let room = (bounds.right().min(window.content_mask().bounds.right()) - bounds.left()).max(px(0.));
        let places = places(line, *space);
        let ends: Vec<_> = places.iter().skip(1).copied().chain([line.width + *space * places.len().saturating_sub(1) as f32]).collect();
        let shown = if places.is_empty() { 0 } else { fitting(&ends, dots.width, room) };
        let ink = window.text_style().color;
        let baseline = window.pixel_snap(bounds.top()) + (bounds.size.height - line.ascent - line.descent) / 2. + line.ascent;
        let mut draw = |line: &LineLayout, from: Pixels, places: &[Pixels]| {
            let glyphs = line.runs.iter().flat_map(|run| run.glyphs.iter().map(|glyph| (run.font_id, glyph)));
            for ((font, glyph), place) in glyphs.zip(places) {
                let origin = point(from + *place, baseline + glyph.position.y);
                // A letter that cannot be drawn leaves its place empty, as in the other texts.
                window.paint_glyph(origin, font, glyph.id, line.font_size, ink).ok();
            }
        };
        draw(line, bounds.left(), &places[..shown]);
        if shown < places.len() {
            draw(dots, bounds.left() + places[shown], &[px(0.)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_has_no_room_ends_with_dots() {
        let ends = [10., 20., 30.].map(px);
        assert_eq!(fitting(&ends, px(8.), px(30.)), 3);
        assert_eq!(fitting(&ends, px(8.), px(29.5)), 3, "less than a pixel is a rounding");
        assert_eq!(fitting(&ends, px(8.), px(28.)), 2);
        assert_eq!(fitting(&ends, px(8.), px(5.)), 0);
        assert_eq!(fitting(&[], px(8.), px(5.)), 0);
    }
}
