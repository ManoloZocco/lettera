//! The formulas that are drawn. The editor does not know LaTeX: the application gives it who does.

use std::sync::Arc;

use gpui::{App, Global, Hsla, Pixels, RenderImage, Rgba, SharedString, px, size};

use crate::pictures::{Extent, Picture};

/// A formula, and how it has to look.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Formula {
    /// In LaTeX.
    pub source: SharedString,
    /// It is a block of its own, and not in a line of text.
    pub block: bool,
    /// The size of the letters, in hundredths of a pixel of the screen.
    pub size: u32,
    /// Red, green and blue.
    pub color: [u8; 3],
    /// How many pixels of the screen there are in one of the window, in hundredths.
    scale: u32,
}

/// The letters of the formulas are smaller than those of the text, at the same size.
const LARGER: f32 = 1.15;

impl Formula {
    pub(crate) fn new(source: &str, block: bool, size: Pixels, color: Hsla, scale: f32) -> Self {
        let color = Rgba::from(color);
        let byte = |part: f32| (part * 255.).round() as u8;
        Formula {
            source: source.to_owned().into(),
            block,
            size: (f32::from(size) * LARGER * scale * 100.).round() as u32,
            color: [byte(color.r), byte(color.g), byte(color.b)],
            scale: (scale * 100.).round() as u32,
        }
    }

    pub(crate) fn picture(&self, drawing: FormulaDrawing) -> Option<Picture> {
        let scale = self.scale as f32 / 100.;
        let extent = Extent {
            size: size(px(drawing.width as f32), px(drawing.height as f32)) / scale,
            baseline: px(drawing.baseline / scale),
        };
        let mut pixels = drawing.pixels;
        // GPUI has the blue first.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        let pixels = image::RgbaImage::from_raw(drawing.width, drawing.height, pixels)?;
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));
        Some(Picture { image, extent })
    }
}

/// How a formula looks, with nothing behind it.
#[derive(Debug, Clone)]
pub struct FormulaDrawing {
    /// In pixels of the screen.
    pub width: u32,
    /// In pixels of the screen.
    pub height: u32,
    /// Where the line of the text is, from the top.
    pub baseline: f32,
    /// Red, green, blue, and how opaque it is, from the top.
    pub pixels: Vec<u8>,
}

/// Who draws the formulas, away from the thread of the window. `None` for what is not a formula.
pub type DrawFormula = Arc<dyn Fn(&Formula) -> Option<FormulaDrawing> + Send + Sync>;

pub(crate) struct Drawer(pub DrawFormula);

impl Global for Drawer {}

/// The editors that are made from now on draw the formulas. Without it, they show their source.
pub fn draw_formulas(draw: DrawFormula, cx: &mut App) {
    cx.set_global(Drawer(draw));
}
