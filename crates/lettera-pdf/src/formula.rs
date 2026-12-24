//! A formula by itself, as a picture: for who shows a document on the screen.

use typst_layout::PagedDocument;

use crate::math::expression;
use crate::world::Pages;
use crate::{Error, Picture, Resources};

/// Around the formula, for what goes out of its box: in pixels.
const EDGE: f64 = 2.;

/// How high the box is that finds how far a formula goes below its line.
const PROBE: f64 = 10_000.;

/// Draws formulas, each one by itself. It keeps the fonts, so it is made once.
pub struct Formulas(Pages);

/// A formula that was drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    /// How it looks, with nothing behind.
    pub picture: Picture,
    /// Where the line of the text is, in pixels from the top.
    pub baseline: f32,
}

impl Formulas {
    /// `font` is the file of New Computer Modern Math.
    pub fn new(font: Vec<u8>) -> Result<Self, Error> {
        let resources = Resources {
            fonts: vec![font],
            ..Resources::default()
        };
        Pages::new(&resources).map(Formulas)
    }

    /// Draws a formula of LaTeX, in a line of text or in a block of its own, with letters as large as
    /// `size` pixels. An error if Typst does not take it.
    pub fn draw(
        &mut self,
        latex: &str,
        block: bool,
        size: f64,
        [red, green, blue]: [u8; 3],
    ) -> Result<Drawing, Error> {
        let formula = expression(latex, block);
        self.0.set_source(format!(
            "#set page(width: auto, height: auto, margin: {EDGE}pt, fill: none)\n\
             #set text(font: \"New Computer Modern Math\", size: {size}pt, fill: rgb({red}, {green}, {blue}), \
             top-edge: \"bounds\", bottom-edge: \"bounds\")\n\
             #let formula = {formula}\n\
             #formula\n\
             #pagebreak()\n\
             #context block(width: 1pt, height: calc.max(0pt, \
             measure([#formula#box(height: {PROBE}pt)]).height - {PROBE}pt))"
        ));
        let pages = typst::compile::<PagedDocument>(&self.0)
            .output
            .map_err(Error::new);
        // A few formulas are drawn again and again while one is being written.
        typst::comemo::evict(8);
        let pages = crate::Pages(pages?);
        let height = |page: usize| {
            let page = pages.0.pages().get(page);
            page.map_or(0., |page| page.frame.height().to_pt())
        };
        let width = pages.0.pages().first().map(|page| page.frame.width());
        let picture = width
            .and_then(|width| pages.picture(0, width.to_pt().ceil() as u32))
            .ok_or_else(|| Error("there is nothing to draw".into()))?;
        // The second page is as high as what is below the line.
        let baseline = height(0) - if block { 0. } else { height(1) - EDGE };
        Ok(Drawing {
            picture,
            baseline: baseline as f32,
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn formulas() -> Formulas {
        let fonts = typst_assets::fonts();
        let math = fonts.max_by_key(|data| {
            let font = typst::text::Font::iter(typst::foundations::Bytes::new(*data)).next();
            font.is_some_and(|font| font.info().family.as_str() == "New Computer Modern Math")
        });
        Formulas::new(math.unwrap().to_vec()).unwrap()
    }

    #[test]
    fn a_formula_stands_on_the_line() {
        let mut formulas = formulas();
        let mut draw = |latex| formulas.draw(latex, false, 40., [0, 0, 0]).unwrap();
        let below = |drawing: &Drawing| drawing.picture.height as f32 - drawing.baseline;
        let (x, y, fraction) = (draw("x"), draw("y"), draw(r"\frac{a}{b}"));
        assert!(below(&x) < 5., "{}", below(&x));
        assert!(below(&y) > 8., "{}", below(&y));
        assert!(fraction.baseline > 20. && below(&fraction) > 14.);
        assert!(x.picture.width < 40 && x.picture.height < 40);
    }

    #[test]
    fn it_has_the_colour_it_is_told_and_nothing_behind() {
        let red = formulas().draw("E = mc^2", true, 30., [200, 0, 0]).unwrap();
        let pixels = red.picture.pixels.as_chunks::<4>().0;
        let inked: Vec<_> = pixels.iter().filter(|pixel| pixel[3] > 128).collect();
        let is_red = |pixel: &&[u8; 4]| pixel[0].abs_diff(200) < 3 && pixel[1..3] == [0, 0];
        assert!(!inked.is_empty() && inked.iter().all(is_red));
        assert_eq!(pixels.first().map(|pixel| pixel[3]), Some(0));
    }

    #[test]
    fn what_is_not_a_formula_is_an_error() {
        assert!(formulas().draw(r"\frac{", false, 20., [0; 3]).is_err());
    }

    #[test]
    fn many_lines() {
        let mut formulas = formulas();
        let mut draw = |latex| formulas.draw(latex, true, 20., [0; 3]).unwrap().picture;
        let one = draw("a &= b");
        let two = draw(r"\begin{aligned} a &= b \\ c &= d \end{aligned}");
        assert!(two.height > one.height * 3 / 2);
    }
}
