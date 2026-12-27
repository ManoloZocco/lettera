//! The fonts that come with the app. They are the ones of `public/fonts`, one file for each weight:
//! `scripts/caratteri-nativi.py` makes them.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use gpui::{App, Global};
use lettera_editor::{Formula, FormulaDrawing, FormulaKind};
use lettera_pdf::{Drawer, Picture};
use resvg::usvg::fontdb;

macro_rules! fonts {
    ($($file:literal),* $(,)?) => { [$(include_bytes!(concat!("../fonts/", $file, ".woff2")).as_slice()),*] };
}

const FONTS: [&[u8]; 18] = fonts![
    "Literata-Regular", "Literata-Italic", "Literata-SemiBold", "Literata-SemiBoldItalic", "Literata-Bold",
    "Literata-BoldItalic", "Inter-Regular", "Inter-Italic", "Inter-Medium", "Inter-MediumItalic",
    "Inter-SemiBold", "Inter-SemiBoldItalic", "Inter-Bold", "Inter-BoldItalic", "JetBrainsMono-Regular",
    "JetBrainsMono-Italic", "JetBrainsMono-Bold", "JetBrainsMono-BoldItalic",
];
/// Their names.
const OURS: [&str; 4] = ["Literata", "Inter", "JetBrains Mono", "Special Elite"];
/// The font of the diagrams.
const INTER: &[&[u8]] = FONTS.split_at(6).1.split_at(8).0;
const SPECIAL_ELITE: &[u8] = include_bytes!("../../../public/fonts/special-elite/SpecialElite-Regular.woff2");

/// From the fonts that Typst comes with; its license is next to it.
const FORMULAS: &[u8] = include_bytes!("../fonts/NewCMMath-Regular.otf");

fn decoded() -> Vec<Cow<'static, [u8]>> {
    decode(FONTS.into_iter().chain([SPECIAL_ELITE]))
}

fn decode(files: impl Iterator<Item = &'static [u8]>) -> Vec<Cow<'static, [u8]>> {
    files.filter_map(|file| wuff::decompress_woff2(file).ok()).map(Cow::Owned).collect()
}

/// The files of the fonts for the pages of a PDF, with the one of the formulas, and those of other fonts
/// of the system.
pub fn for_pages<'a>(wanted: impl IntoIterator<Item = &'a str>) -> Vec<Vec<u8>> {
    let others: BTreeSet<&str> = wanted.into_iter().filter(|name| !OURS.contains(name)).collect();
    let system = others.into_iter().flat_map(of_the_system);
    decoded().into_iter().map(Cow::into_owned).chain([FORMULAS.to_vec()]).chain(system).collect()
}

/// The files of a font of the system, each one once: a file may have more than one weight.
fn of_the_system(family: &str) -> Vec<Vec<u8>> {
    let mut system = fontdb::Database::new();
    system.load_system_fonts();
    let faces = system.faces().filter(|face| face.families.iter().any(|(name, _)| name == family));
    let files: BTreeSet<_> = faces
        .filter_map(|face| match &face.source {
            fontdb::Source::File(path) | fontdb::Source::SharedFile(path, _) => Some(path.clone()),
            fontdb::Source::Binary(_) => None,
        })
        .collect();
    files.into_iter().filter_map(|file| std::fs::read(file).ok()).collect()
}

/// Draws the formulas and the diagrams for the editors, one at a time.
pub fn draw_formulas(cx: &mut App) {
    lettera_editor::draw_formulas(Arc::new(draw), cx);
}

fn draw(formula: &Formula) -> Result<FormulaDrawing, String> {
    static DRAWER: LazyLock<Mutex<Result<Drawer, String>>> = LazyLock::new(|| {
        // The diagrams are written in Inter.
        let inter = decode(INTER.iter().copied()).into_iter().map(Cow::into_owned);
        Mutex::new(Drawer::new(inter.chain([FORMULAS.to_vec()]).collect()).map_err(|error| error.0))
    });
    let mut drawer = DRAWER.lock().unwrap_or_else(PoisonError::into_inner);
    let drawer = drawer.as_mut().map_err(|error| error.clone())?;
    let (source, size, color) = (&formula.source, f64::from(formula.size) / 100., formula.color);
    let drawing = match formula.kind {
        FormulaKind::Diagram => {
            // Light letters are on a dark page.
            let is_dark = color.iter().map(|part| u32::from(*part)).sum::<u32>() > 382;
            drawer.diagram(source, is_dark, size / 16.)
        }
        kind => drawer.formula(source, kind == FormulaKind::Block, size, color),
    };
    let drawing = drawing.map_err(|error| error.0)?;
    let Picture { width, height, pixels } = drawing.picture;
    Ok(FormulaDrawing { width, height, baseline: drawing.baseline, pixels })
}

/// The fonts of the computer, as they were the last time that somebody asked.
#[derive(Default)]
struct Names(RefCell<Option<Vec<String>>>);

impl Global for Names {}

/// The fonts that there are now. A Mac takes some 60 milliseconds to list them.
pub fn names(cx: &App) -> Vec<String> {
    let names = cx.text_system().all_font_names();
    *cx.global::<Names>().0.borrow_mut() = Some(names.clone());
    names
}

/// If there is a font with this name. For those of the app nobody has to be asked.
pub fn is_here(name: &str, cx: &App) -> bool {
    let has = |names: &Vec<String>| names.iter().any(|one| one == name);
    if OURS.contains(&name) {
        return true;
    }
    let known = cx.global::<Names>().0.borrow().as_ref().map(has);
    known.unwrap_or_else(|| has(&names(cx)))
}

pub fn load(cx: &mut App) {
    cx.set_global(Names::default());
    if let Err(error) = cx.text_system().add_fonts(decoded()) {
        crate::report::complain!("the fonts of the app are not there: {error}");
    }
}

#[cfg(test)]
mod tests {
    use resvg::usvg;

    #[test]
    fn every_font_can_be_decoded() {
        assert_eq!(super::decoded().len(), 19);
    }

    #[test]
    fn a_diagram_is_written_in_the_font_of_the_app() {
        let mut fonts = usvg::fontdb::Database::new();
        super::decode(super::INTER.iter().copied()).into_iter().for_each(|font| fonts.load_font_data(font.into_owned()));
        assert_eq!(fonts.len(), 8);
        assert!(fonts.faces().all(|face| face.families.iter().any(|(name, _)| name == "Inter")));
    }
}
