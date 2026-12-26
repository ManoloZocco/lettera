//! Text of the interface that goes to a new line where a browser would. The one of GPUI counts the space at the end of
//! a line, and in a list of extensions it can put a comma at the start of the next one.

use std::cell::RefCell;
use std::panic::Location;
use std::rc::Rc;

use gpui::{
    App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, LayoutId, Pixels, ShapedLine, SharedString,
    Style, TextAlign, Window, point, px, size,
};

pub(crate) struct Prose {
    text: SharedString,
    most: usize,
}

/// A text in as many lines as it needs.
pub(crate) fn prose(text: impl Into<SharedString>) -> Prose {
    Prose { text: text.into(), most: usize::MAX }
}

impl Prose {
    /// No more lines than these: the last one says that there was more.
    pub fn at_most(mut self, lines: usize) -> Self {
        self.most = lines;
        self
    }
}

/// The parts of a text that stay whole.
fn words(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let end = rest.char_indices().zip(rest.chars().skip(1)).find(|((_, c), next)| (*c == ' ' && *next != ' ') || (*c == '-' && next.is_alphabetic()));
        let end = end.map_or(rest.len(), |((at, c), _)| at + c.len_utf8());
        let (word, after) = rest.split_at(end);
        rest = after;
        (!word.is_empty()).then_some(word)
    })
}

/// The lines of a text, where `width` is how wide a part of it is.
fn lines(text: &str, room: Pixels, width: impl Fn(std::ops::Range<usize>) -> Pixels) -> Vec<std::ops::Range<usize>> {
    let (mut lines, mut start, mut end) = (Vec::new(), 0, 0);
    for word in words(text) {
        let next = end + word.len();
        // The space at the end takes no place.
        if end > start && width(start..end + word.trim_end().len()) > room {
            lines.push(start..end);
            start = end;
        }
        end = next;
    }
    lines.push(start..end);
    lines
}

/// The lines, and how high each of them is.
type Shaped = Rc<RefCell<(Vec<ShapedLine>, Pixels)>>;

impl Element for Prose {
    type RequestLayoutState = Shaped;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, _: &mut App) -> (LayoutId, Shaped) {
        let shaped = Shaped::default();
        let (text, most, style, kept) = (self.text.clone(), self.most, window.text_style(), shaped.clone());
        let layout = window.request_measured_layout(Style::default(), move |known, available, window, _| {
            let font_size = style.font_size.to_pixels(window.rem_size());
            let height = style.line_height.to_pixels(style.font_size, window.rem_size());
            let shape = |text: SharedString| {
                let run = style.to_run(text.len());
                window.text_system().shape_line(text, font_size, &[run], None)
            };
            let room = known.width.unwrap_or(match available.width {
                AvailableSpace::Definite(width) => width,
                AvailableSpace::MinContent => px(0.),
                AvailableSpace::MaxContent => Pixels::MAX,
            });
            let whole = shape(text.clone());
            let mut found = lines(&text, room, |part| whole.x_for_index(part.end) - whole.x_for_index(part.start));
            let is_cut = found.len() > most;
            found.truncate(most);
            let last = found.len() - 1;
            let shown = found.into_iter().enumerate().map(|(ix, line)| {
                let line = text[line].trim_end();
                if !(is_cut && ix == last) {
                    return shape(line.to_owned().into());
                }
                let mut end = line.len();
                loop {
                    let cut = shape(format!("{}…", line[..end].trim_end()).into());
                    match line[..end].char_indices().next_back() {
                        Some((before, _)) if cut.width() > room => end = before,
                        _ => return cut,
                    }
                }
            });
            let shown: Vec<_> = shown.collect();
            let width = shown.iter().map(|line| line.width()).fold(px(0.), Pixels::max);
            let whole = size(known.width.unwrap_or(width.ceil()), height * shown.len() as f32);
            *kept.borrow_mut() = (shown, height);
            whole
        });
        (layout, shaped)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut Shaped, _: &mut Window, _: &mut App) {}

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, shaped: &mut Shaped, _: &mut (), window: &mut Window, cx: &mut App) {
        let (lines, height) = &*shaped.borrow();
        for (ix, line) in lines.iter().enumerate() {
            let top = window.pixel_snap(bounds.top() + *height * ix as f32);
            line.paint(point(bounds.left(), top), *height, TextAlign::Left, None, window, cx).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrapped(text: &str, room: usize) -> Vec<&str> {
        lines(text, px(room as f32), |part| px(text[part].chars().count() as f32)).into_iter().map(|line| text[line].trim_end()).collect()
    }

    #[test]
    fn a_line_ends_as_in_a_browser() {
        assert_eq!(wrapped("Apri un file o importa .docx, .rtf, .odt", 14), ["Apri un file o", "importa .docx,", ".rtf, .odt"]);
        assert_eq!(wrapped("sezioni, invito all'azione", 8), ["sezioni,", "invito", "all'azione"], "the space at the end takes no place");
        assert_eq!(wrapped("porta-voce è", 7), ["porta-", "voce è"]);
        assert_eq!((wrapped("", 5), wrapped("è  così", 2)), (vec![""], vec!["è", "così"]));
    }
}
