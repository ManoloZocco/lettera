//! The fonts that come with the app. They are the ones of `public/fonts`, one file for each weight:
//! `scripts/caratteri-nativi.py` makes them.

use std::borrow::Cow;

use gpui::App;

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

/// The files of the fonts for the pages of a PDF, with the one of the formulas.
pub fn for_pages() -> Vec<Vec<u8>> {
    decoded().into_iter().map(Cow::into_owned).chain([FORMULAS.to_vec()]).collect()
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
