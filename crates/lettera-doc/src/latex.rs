//! Finds the formulas that lost their dollars. Copying from a page or from a chat often leaves
//! only the LaTeX in the middle of the sentence: `is E = AD \times FE, where`.

use std::ops::Range;

/// Signs that almost never are in a text that is not mathematics.
const SIGNS: &str = "×÷·⋅−±Δ";

fn is_math(c: char) -> bool {
    c.is_ascii_alphanumeric() || "=+-*/\\^_{}().,".contains(c) || SIGNS.contains(c)
}

fn is_operator(c: char) -> bool {
    "=+-*/().,".contains(c) || SIGNS.contains(c)
}

/// Is there something that only a formula has?
fn is_formula(word: &str) -> bool {
    if !word.chars().all(is_math) {
        return false;
    }
    if word.contains(|c| SIGNS.contains(c)) {
        return true;
    }
    // From here on every character is one byte.
    let bytes = word.as_bytes();
    let at = |i: usize| bytes.get(i).copied().unwrap_or(b' ');
    (0..bytes.len()).any(|i| {
        let before = |back: usize| i.checked_sub(back).map_or(b' ', at);
        let (next, then) = (at(i + 1), at(i + 2));
        match bytes[i] {
            b'\\' => next.is_ascii_alphabetic(),
            b'_' | b'^' if next == b'{' => {
                let inside = &word[i + 2..];
                inside.find(['{', '}']).map(|end| at(i + 2 + end)) == Some(b'}')
            }
            b'^' => before(1).is_ascii_alphanumeric() && next.is_ascii_alphanumeric(),
            // One letter or one digit after a variable: with more of them, or after a word in
            // lower case, it is a name, like `my_file.txt` or `IMG_2023.jpg`.
            b'_' => {
                let variable = match before(1) {
                    b'a'..=b'z' => !before(2).is_ascii_lowercase(),
                    c => c.is_ascii_uppercase() || c.is_ascii_digit(),
                };
                let short = next.is_ascii_alphabetic() && !then.is_ascii_alphanumeric()
                    || next.is_ascii_digit() && !then.is_ascii_digit();
                variable && short
            }
            _ => false,
        }
    })
}

/// Can it be a part of a formula, next to something that surely is? Operators and short names in
/// upper case, not the words of the sentence.
fn goes_on(word: &str) -> bool {
    if !word.chars().all(is_math) {
        return false;
    }
    is_formula(word)
        || word.chars().all(is_operator)
        || !word.bytes().all(|b| b.is_ascii_digit())
            && !word.contains(|c: char| c.is_ascii_lowercase())
            && word.chars().count() <= 4
}

/// The text with the formulas that have their dollars covered.
fn without_dollars(text: &str) -> String {
    let mut masked = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('$') {
        let end = match rest[start..].strip_prefix("$$") {
            Some(inside) if inside.contains("$$") => inside.find("$$").map(|end| end + 4),
            _ => None,
        };
        let end = end.or_else(|| {
            let inside = &rest[start + 1..];
            let end = inside.find(['$', '\n'])?;
            (end > 0 && inside[end..].starts_with('$')).then_some(end + 2)
        });
        let end = start + end.unwrap_or(1);
        masked += &rest[..start];
        if end > start + 1 {
            masked.extend(std::iter::repeat_n('\0', end - start));
        } else {
            masked.push('$');
        }
        rest = &rest[end..];
    }
    masked + rest
}

/// The formulas without dollars that are in a text, in bytes.
pub fn find_bare_latex(text: &str) -> Vec<Range<usize>> {
    let masked = without_dollars(text);
    let mut words: Vec<Range<usize>> = Vec::new();
    let mut start = 0;
    for word in masked.split(crate::typing::is_space) {
        // The colon at the end is of the sentence.
        let own = word.trim_end_matches(':');
        if !own.is_empty() {
            words.push(start..start + own.len());
        }
        start += word.len();
        start += masked[start..].chars().next().map_or(0, char::len_utf8);
    }
    let word = |i: usize| &masked[words[i].clone()];
    let joined = |i: usize| !text[words[i].end..words[i + 1].start].contains('$');
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        let after_last = found.last().is_none_or(|last| last.end <= words[i].start);
        if !after_last || !is_formula(word(i)) {
            i += 1;
            continue;
        }
        let (mut first, mut last) = (i, i);
        while first > 0 && joined(first - 1) && goes_on(word(first - 1)) {
            first -= 1;
        }
        while last + 1 < words.len() && joined(last) && goes_on(word(last + 1)) {
            last += 1;
        }
        found.push(words[first].start..words[last].end);
        i = last + 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::find_bare_latex;

    fn latex(text: &str) -> Vec<&str> {
        let found = find_bare_latex(text).into_iter();
        found.map(|range| &text[range]).collect()
    }

    #[test]
    fn equations_in_a_sentence() {
        for (text, expected) in [
            (
                "attività e il fattore di emissione: E = AD \\times FE",
                &["E = AD \\times FE"][..],
            ),
            (
                "(IPCC Waste Model): DDOC_m = DDOC_m(0) \\cdot e^{-kt} Il 2019 Refinement ha",
                &["DDOC_m = DDOC_m(0) \\cdot e^{-kt}"],
            ),
            (
                "(Metodo Gain-Loss): \\Delta C_B = \\Delta C_G - \\Delta C_L\nDove...",
                &["\\Delta C_B = \\Delta C_G - \\Delta C_L"],
            ),
            (
                "di biomassa (G_{total}, I_v, BCEF_I, R, CF) e",
                &["(G_{total}, I_v, BCEF_I, R, CF)"],
            ),
            ("fattore di emissione: E=AD×FE", &["E=AD×FE"]),
            (
                "Gain-Loss): ΔCB=ΔCG−ΔCL Dove ΔCG (Guadagno) considera",
                &["ΔCB=ΔCG−ΔCL", "ΔCG"],
            ),
            (
                "Model): DDOCm=DDOCm(0)·e−kt Il 2019",
                &["DDOCm=DDOCm(0)·e−kt"],
            ),
            ("in CO2 equivalente (CO_{2}e):", &["(CO_{2}e)"]),
        ] {
            assert_eq!(latex(text), expected, "{text}");
        }
        assert!(latex("suolo (\\Delta C_{CONVERSION}).")[0].contains("\\Delta C_{CONVERSION}"));
    }

    #[test]
    fn what_is_not_a_formula() {
        for text in [
            "National Carbon Intensity (NCI): Basato sull'intensità carbonica (g = E/PIL).",
            "fino all'AR6 del 2021 per un orizzonte temporale di 100 anni",
            "formula: $E/anno = A \\times FE$ (Dato dell'attività)",
            "così è, però la società non cambia - davvero.",
            "vedi nome_file.txt o IMG_2023.jpg o file_1 o MY_CONST",
        ] {
            assert_eq!(latex(text), [""; 0], "{text}");
        }
        for variable in ["a_x", "DDOC_m", "CO_2e", "x_1", "x^2y"] {
            assert_eq!(latex(&format!("vedi {variable} qui")), [variable]);
        }
    }
}
