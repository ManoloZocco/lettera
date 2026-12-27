//! A formula or a diagram by itself, as a picture: for who shows a document on the screen.

use std::sync::Arc;

use resvg::{tiny_skia, usvg};
use typst_layout::PagedDocument;

use crate::diagram;
use crate::math::expression;
use crate::world::Pages;
use crate::{Error, Picture, Resources};

/// Around the formula, for what goes out of its box: in pixels.
const EDGE: f64 = 2.;

/// How high the box is that finds how far a formula goes below its line.
const PROBE: f64 = 10_000.;

/// The most pixels that a side of a diagram has.
const LARGEST: f32 = 4096.;

/// Draws formulas and diagrams, each one by itself. It keeps the fonts, so it is made once.
pub struct Drawer {
    pages: Pages,
    /// The same fonts, for the diagrams.
    fonts: Arc<usvg::fontdb::Database>,
}

/// What was drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct Drawing {
    /// How it looks, with nothing behind.
    pub picture: Picture,
    /// Where the line of the text is, in pixels from the top.
    pub baseline: f32,
}

impl Drawer {
    /// `fonts` are the files of the fonts: New Computer Modern Math for the formulas, Inter for the
    /// diagrams.
    pub fn new(fonts: Vec<Vec<u8>>) -> Result<Self, Error> {
        let mut database = usvg::fontdb::Database::new();
        for font in &fonts {
            database.load_font_data(font.clone());
        }
        let resources = Resources {
            fonts,
            ..Resources::default()
        };
        Ok(Drawer {
            pages: Pages::new(&resources)?,
            fonts: Arc::new(database),
        })
    }

    /// Draws a diagram of Mermaid, for a light or a dark page, with `scale` pixels for each one of its
    /// own. An error if its source is wrong.
    pub fn diagram(&mut self, source: &str, dark: bool, scale: f64) -> Result<Drawing, Error> {
        let svg = diagram::svg(source, dark, &self.pages)?;
        let options = usvg::Options {
            fontdb: self.fonts.clone(),
            ..usvg::Options::default()
        };
        let tree =
            usvg::Tree::from_str(&svg, &options).map_err(|error| Error(error.to_string()))?;
        let (width, height) = (tree.size().width(), tree.size().height());
        let scale = (scale as f32).min(LARGEST / width.max(height));
        let side = |side: f32| (side * scale).ceil() as u32;
        let picture = tiny_skia::Pixmap::new(side(width), side(height));
        let mut picture = picture.ok_or_else(|| Error("there is nothing to draw".into()))?;
        let scale = tiny_skia::Transform::from_scale(scale, scale);
        resvg::render(&tree, scale, &mut picture.as_mut());
        let baseline = picture.height() as f32;
        let picture = Picture {
            width: picture.width(),
            height: picture.height(),
            pixels: picture.take_demultiplied(),
        };
        Ok(Drawing { picture, baseline })
    }

    fn pages(&self) -> Result<crate::Pages, Error> {
        let pages = typst::compile::<PagedDocument>(&self.pages).output;
        // A few things are drawn again and again while one is being written.
        typst::comemo::evict(8);
        pages.map(crate::Pages).map_err(Error::new)
    }

    /// Draws a formula of LaTeX, in a line of text or in a block of its own, with letters as large as
    /// `size` pixels. An error if Typst does not take it.
    pub fn formula(
        &mut self,
        latex: &str,
        block: bool,
        size: f64,
        [red, green, blue]: [u8; 3],
    ) -> Result<Drawing, Error> {
        let formula = expression(latex, block);
        self.pages.set_source(format!(
            "#set page(width: auto, height: auto, margin: {EDGE}pt, fill: none)\n\
             #set text(font: \"New Computer Modern Math\", size: {size}pt, fill: rgb({red}, {green}, {blue}), \
             top-edge: \"bounds\", bottom-edge: \"bounds\")\n\
             #let formula = {formula}\n\
             #formula\n\
             #pagebreak()\n\
             #context block(width: 1pt, height: calc.max(0pt, \
             measure([#formula#box(height: {PROBE}pt)]).height - {PROBE}pt))"
        ));
        let pages = self.pages()?;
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

    fn formulas() -> Drawer {
        let fonts = typst_assets::fonts();
        let math = fonts.max_by_key(|data| {
            let font = typst::text::Font::iter(typst::foundations::Bytes::new(*data)).next();
            font.is_some_and(|font| font.info().family.as_str() == "New Computer Modern Math")
        });
        Drawer::new(vec![math.unwrap().to_vec()]).unwrap()
    }

    #[test]
    fn a_formula_stands_on_the_line() {
        let mut formulas = formulas();
        let mut draw = |latex| formulas.formula(latex, false, 40., [0, 0, 0]).unwrap();
        let below = |drawing: &Drawing| drawing.picture.height as f32 - drawing.baseline;
        let (x, y, fraction) = (draw("x"), draw("y"), draw(r"\frac{a}{b}"));
        assert!(below(&x) < 5., "{}", below(&x));
        assert!(below(&y) > 8., "{}", below(&y));
        assert!(fraction.baseline > 20. && below(&fraction) > 14.);
        assert!(x.picture.width < 40 && x.picture.height < 40);
    }

    #[test]
    fn it_has_the_colour_it_is_told_and_nothing_behind() {
        let red = formulas()
            .formula("E = mc^2", true, 30., [200, 0, 0])
            .unwrap();
        let pixels = red.picture.pixels.as_chunks::<4>().0;
        let inked: Vec<_> = pixels.iter().filter(|pixel| pixel[3] > 128).collect();
        let is_red = |pixel: &&[u8; 4]| pixel[0].abs_diff(200) < 3 && pixel[1..3] == [0, 0];
        assert!(!inked.is_empty() && inked.iter().all(is_red));
        assert_eq!(pixels.first().map(|pixel| pixel[3]), Some(0));
    }

    #[test]
    fn what_is_not_a_formula_is_an_error() {
        assert!(formulas().formula(r"\frac{", false, 20., [0; 3]).is_err());
    }

    #[test]
    fn many_lines() {
        let mut formulas = formulas();
        let mut draw = |latex| formulas.formula(latex, true, 20., [0; 3]).unwrap().picture;
        let one = draw("a &= b");
        let two = draw(r"\begin{aligned} a &= b \\ c &= d \end{aligned}");
        assert!(two.height > one.height * 3 / 2);
    }

    #[test]
    fn a_diagram_is_drawn_for_a_light_and_a_dark_page() {
        let mut drawer = formulas();
        let source = "flowchart TD\n  A[Città] --> B{Sì?}\n  B --> A";
        let light = drawer.diagram(source, false, 1.).unwrap();
        let dark = drawer.diagram(source, true, 1.).unwrap();
        assert!(light.picture.width > 50 && light.picture.height > 100);
        assert_ne!(light.picture.pixels, dark.picture.pixels);
        let large = drawer.diagram(source, false, 2.).unwrap().picture;
        assert!(large.width.abs_diff(light.picture.width * 2) < 3);
        assert!(
            drawer
                .diagram("flowchart TD\n  A[aperto -->", false, 1.)
                .is_err()
        );
        assert!(drawer.diagram("non è un diagramma", false, 1.).is_err());
    }

    #[test]
    fn no_line_of_a_diagram_is_left_out() {
        let source = "classDiagram\n  Animale <|-- Gatto\n  Animale : +mangia()";
        for scale in [1., 1.3, 2.] {
            let picture = formulas().diagram(source, false, scale).unwrap().picture;
            // Something is in every row, from the first class to the second.
            let empty = |row: &[u8]| row.chunks(4).all(|pixel| pixel[3] < 60);
            let rows = picture.pixels.chunks(picture.width as usize * 4);
            let rows: Vec<bool> = rows.map(empty).collect();
            let first = rows.iter().position(|empty| !empty).unwrap();
            let last = rows.iter().rposition(|empty| !empty).unwrap();
            assert!(rows[first..last].iter().all(|empty| !empty), "{scale}");
        }
    }

    #[test]
    fn every_kind_of_diagram_is_drawn() {
        let diagrams = [
            "sequenceDiagram\n  Autore->>Editor: Invia\n  loop Ogni capitolo\n    Autore->>Editor: Ancora\n  end",
            "classDiagram\n  Animale <|-- Gatto\n  Animale : +mangia()",
            "erDiagram\n  AUTORE ||--o{ LIBRO : scrive",
            "stateDiagram-v2\n  [*] --> Bozza\n  Bozza --> [*]",
            "gantt\n  dateFormat YYYY-MM-DD\n  section Scrittura\n  Stesura :a, 2026-01-01, 30d",
            "pie title Generi\n  \"Romanzo\" : 45\n  \"Saggio\" : 55",
            "mindmap\n  root((Romanzo))\n    Luoghi\n      Siena",
            "flowchart LR\n  subgraph Uno\n    A[Idea] --> B{Buona?}\n  end\n  B -- sì --> C((Testo))\n  B -. no .-> A",
            "flowchart TD\n  A[\"`**Prima** riga\n  seconda`\"] ==> B[(Archivio)]\n  style A fill:#fdd",
            "architecture-beta\n  group api(cloud)[API]\n  service db(database)[Dati] in api\n  service srv(server)[Server] in api\n  db:L -- R:srv",
            "block-beta\n  columns 2\n  a[\"Uno\"] b[\"Due\"]\n  c[\"Tre\"]:2",
            "C4Context\n  title Sistema\n  Person(a, \"Autore\")\n  System(b, \"Editor\")\n  Rel(a, b, \"Scrive\")",
            "gitGraph\n  commit\n  branch bozza\n  commit\n  checkout main\n  merge bozza",
            "journey\n  title Giornata\n  section Mattina\n    Scrivere: 5: Autore",
            "kanban\n  fare[Da fare]\n    t1[Capitolo 1]\n  fatto[Fatto]\n    t2[Indice]",
            "packet-beta\n  0-15: \"Porta\"\n  16-31: \"Meta\"",
            "quadrantChart\n  title Idee\n  x-axis Poco --> Molto\n  y-axis Basso --> Alto\n  Romanzo: [0.3, 0.6]",
            "radar-beta\n  axis a[\"Stile\"], b[\"Trama\"], c[\"Voce\"]\n  curve x[\"Bozza\"]{3, 4, 2}\n  max 5",
            "requirementDiagram\n  requirement r {\n    id: 1\n    text: chiaro\n    risk: high\n    verifymethod: test\n  }\n  element e {\n    type: prova\n  }\n  e - satisfies -> r",
            "sankey-beta\nIdee,Bozze,10\nBozze,Libri,4",
            "timeline\n  title Storia\n  2024 : Inizio\n  2026 : Fine",
            "treemap-beta\n\"Libro\"\n  \"Parte 1\": 10\n  \"Parte 2\": 20",
            "treeView-beta\n  \"libro\"\n    \"capitolo\"",
            "venn-beta\n  set A\n  set B\n  union A,B",
            "wardley-beta\ntitle Mappa\nanchor Lettore [0.9, 0.6]\ncomponent Testo [0.6, 0.5]\nLettore -> Testo",
            "xychart-beta\n  title Parole\n  x-axis [lun, mar]\n  y-axis 0 --> 10\n  bar [5, 8]\n  line [5, 8]",
            "railroad-ebnf-beta\n  cifra = \"0\" | \"1\" ;",
            "ishikawa-beta\n  Ritardo\n    Persone\n      Poche",
            "cynefin-beta\n  title Scelte\n  complex\n    \"Trama\"",
            "eventmodeling\n  tf 01 ui Pagina\n  tf 02 cmd Salva",
        ];
        let mut drawer = formulas();
        for (source, dark) in diagrams
            .into_iter()
            .flat_map(|own| [(own, false), (own, true)])
        {
            let drawn = drawer.diagram(source, dark, 1.);
            assert!(drawn.is_ok(), "{source}: {:?}", drawn.err());
        }
    }
}
