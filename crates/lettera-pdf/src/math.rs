//! The formulas, from LaTeX to Typst.

use crate::source::quoted;

/// The commands that only say how big a bracket is: Typst decides it, and the converter would
/// lose the bracket.
const SIZES: [&str; 4] = ["big", "Big", "bigg", "Bigg"];

/// Without the sizes of the brackets, and with the script letters that Typst has.
fn simplified(latex: &str) -> String {
    let mut out = String::with_capacity(latex.len());
    let mut rest = latex;
    while let Some(at) = rest.find('\\') {
        out += &rest[..at];
        let after = &rest[at + 1..];
        let letters = after.bytes().take_while(u8::is_ascii_alphabetic).count();
        let name = &after[..letters];
        let size = name.strip_suffix(['l', 'r', 'm']).unwrap_or(name);
        if name == "mathscr" {
            out += "\\mathcal";
            rest = &after[letters..];
        } else if SIZES.contains(&size) {
            rest = &after[letters..];
        } else {
            // With the character after it: in `\\`, the second bar does not start a command.
            let end = letters.max(after.chars().next().map_or(0, char::len_utf8));
            out.push('\\');
            out += &after[..end];
            rest = &after[end..];
        }
    }
    out + rest
}

/// An expression of Typst for a formula.
pub(crate) fn expression(latex: &str, block: bool) -> String {
    let formula = tylax::latex_to_typst(&simplified(latex));
    // In a string: whatever is in the formula stays in the formula.
    let formula = quoted(formula.trim());
    format!("math.equation(block: {block}, eval({formula}, mode: \"math\"))")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets_stay_without_their_size() {
        assert_eq!(
            simplified(r"\bigl( x \Biggr) \bigcup_i"),
            r"( x ) \bigcup_i"
        );
        assert_eq!(
            simplified(r"\mathscr{L} \\big \% è\"),
            r"\mathcal{L} \\big \% è\"
        );
    }

    #[test]
    fn a_formula_cannot_leave_its_string() {
        let expression = expression("\"); panic(", false);
        assert!(expression.contains("eval(\"\\\""), "{expression}");
    }
}
