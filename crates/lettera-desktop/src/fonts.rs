//! The fonts that come with the app. They are the ones of `public/fonts`, one file for each weight:
//! `scripts/caratteri-nativi.py` makes them.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use gpui::App;
use lettera_editor::{Formula, FormulaDrawing};
use lettera_pdf::{Formulas, Picture};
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
const SPECIAL_ELITE: &[u8] = include_bytes!("../../../public/fonts/special-elite/SpecialElite-Regular.woff2");

/// From the fonts that Typst comes with; its license is next to it.
const FORMULAS: &[u8] = include_bytes!("../fonts/NewCMMath-Regular.otf");

fn decoded() -> Vec<Cow<'static, [u8]>> {
    let files = FONTS.into_iter().chain([SPECIAL_ELITE]);
    files.filter_map(|file| wuff::decompress_woff2(file).ok()).map(Cow::Owned).collect()
}

/// The files of the fonts for the pages of a PDF, with the one of the formulas, and those of a font of
/// the system.
pub fn for_pages(wanted: Option<&str>) -> Vec<Vec<u8>> {
    let ours = ["Literata", "Inter"];
    let system = wanted.filter(|name| !ours.contains(name)).map(of_the_system).unwrap_or_default();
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

/// Draws the formulas for the editors, one at a time.
pub fn draw_formulas(cx: &mut App) {
    static FORMULAS_DRAWER: LazyLock<Mutex<Option<Formulas>>> = LazyLock::new(|| Mutex::new(Formulas::new(FORMULAS.to_vec()).ok()));
    let draw = |formula: &Formula| {
        let mut drawer = FORMULAS_DRAWER.lock().unwrap_or_else(PoisonError::into_inner);
        let drawing = drawer.as_mut()?.draw(&formula.source, formula.block, f64::from(formula.size) / 100., formula.color).ok()?;
        let Picture { width, height, pixels } = drawing.picture;
        Some(FormulaDrawing { width, height, baseline: drawing.baseline, pixels })
    };
    lettera_editor::draw_formulas(Arc::new(draw), cx);
}

pub fn load(cx: &App) {
    if let Err(error) = cx.text_system().add_fonts(decoded()) {
        eprintln!("the fonts of the app are not there: {error}");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_font_can_be_decoded() {
        assert_eq!(super::decoded().len(), 19);
    }
}
