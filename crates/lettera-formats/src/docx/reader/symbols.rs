//! `w:sym`: a character of a symbol font, given by its place in the font. The reader knows the places of the
//! Symbol font and a few of Wingdings; the other fonts that `w:sym` names have the characters of Unicode.

/// Symbol (the Adobe encoding), from 0x20.
const SYMBOL_LOW: &str =
    " !∀#∃%&∍()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝ\
     ΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
/// Symbol, from 0xA0.
const SYMBOL_HIGH: &str =
    "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈\
     ∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪ 〉∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭";

/// The character at `code` of `font`, `None` if the reader does not know it.
pub(super) fn symbol(font: &str, code: u32) -> Option<char> {
    // The places of a symbol font can be written in the private area, from U+F000.
    let place = if (0xF000..=0xF0FF).contains(&code) { code - 0xF000 } else { code };
    let font = font.trim().to_ascii_lowercase();
    if font == "symbol" {
        let (table, from) = if place >= 0xA0 { (SYMBOL_HIGH, 0xA0) } else { (SYMBOL_LOW, 0x20) };
        let index = usize::try_from(place.checked_sub(from)?).ok()?;
        return table.chars().nth(index).filter(|&c| c != ' ' || place == 0x20);
    }
    if font.starts_with("wingdings") {
        return match (font.as_str(), place) {
            ("wingdings", 0x28) => Some('☎'),
            ("wingdings", 0x2A) => Some('✉'),
            ("wingdings", 0x46) => Some('☞'),
            ("wingdings", 0x4A) => Some('☺'),
            ("wingdings", 0x4C) => Some('☹'),
            ("wingdings", 0x6C) => Some('●'),
            ("wingdings", 0x6E) => Some('■'),
            ("wingdings", 0x6F) => Some('□'),
            ("wingdings", 0x71) => Some('❑'),
            ("wingdings", 0x72) => Some('❒'),
            ("wingdings", 0x75) => Some('◆'),
            ("wingdings", 0x76) => Some('❖'),
            ("wingdings", 0x9F) => Some('•'),
            ("wingdings", 0xA7) => Some('▪'),
            ("wingdings", 0xA8) => Some('☐'),
            ("wingdings", 0xD8) => Some('➢'),
            ("wingdings", 0xDF) => Some('←'),
            ("wingdings", 0xE0) => Some('→'),
            ("wingdings", 0xE1) => Some('↑'),
            ("wingdings", 0xE2) => Some('↓'),
            ("wingdings", 0xF0) => Some('⇨'),
            ("wingdings", 0xFB) => Some('✗'),
            ("wingdings", 0xFC) => Some('✓'),
            ("wingdings", 0xFD) => Some('☒'),
            ("wingdings", 0xFE) => Some('☑'),
            ("wingdings 2", 0x50) => Some('✓'),
            ("wingdings 2", 0x52) => Some('☑'),
            ("wingdings 2", 0xA3) => Some('☐'),
            _ => None,
        };
    }
    if font == "webdings" || (0xF000..=0xF0FF).contains(&code) {
        return None;
    }
    char::from_u32(code)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_of_the_symbol_font() {
        let places = [(0x61, 'α'), (0xF061, 'α'), (0x57, 'Ω'), (0x2D, '−'), (0xB1, '±'), (0xB4, '×'), (0xD6, '√')];
        for (code, expected) in places {
            assert_eq!(symbol("Symbol", code), Some(expected), "{code:#x}");
        }
        assert_eq!(symbol("Symbol", 0x7E), Some('∼'));
        assert_eq!(symbol("Symbol", 0xE5), Some('∑'));
        assert_eq!(symbol("Symbol", 0x10), None);
        assert_eq!(symbol("Wingdings", 0xF0FC), Some('✓'));
        assert_eq!(symbol("Wingdings 2", 0xF0FC), None);
        assert_eq!(symbol("Segoe UI Symbol", 0x2605), Some('★'));
    }
}
