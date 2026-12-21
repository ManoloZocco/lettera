//! Small functions that reproduce JavaScript behavior where it differs from Rust's: the
//! whitespace of `\s` and `trim()`, the conversion of values to strings and of strings to numbers,
//! the character classes of regular expressions.

use lettera_model::{js_number, Value};

/// Returns true for the characters that `\s` and `String.prototype.trim` treat as whitespace.
/// They are not those of `char::is_whitespace`: JavaScript has U+FEFF and lacks U+0085.
pub(crate) fn is_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}'
            | ' '
            | '\u{a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
            | '\u{feff}'
    )
}

/// `\w` of a regular expression: `[A-Za-z0-9_]`.
pub(crate) fn is_word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The ASCII whitespace that turndown and collapse-whitespace know: `[ \t\r\n]`.
pub(crate) fn is_ascii_space(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// JavaScript's line terminators: those after which `^` (with the `m` flag) starts a line and
/// that the dot does not cross.
pub(crate) fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `String.prototype.trim`.
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// Returns how many characters the string has for JavaScript (`.length`): UTF-16 code units.
pub(crate) fn length(s: &str) -> usize {
    s.encode_utf16().count()
}

/// The truthiness of a value, as in `if (value)`.
pub(crate) fn is_truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => *n != 0.0 && !n.is_nan(),
        Value::String(t) => !t.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

/// Formats a number like `String(x)`.
pub(crate) fn number_to_string(x: f64) -> String {
    if x.is_nan() {
        "NaN".to_owned()
    } else if x == f64::INFINITY {
        "Infinity".to_owned()
    } else if x == f64::NEG_INFINITY {
        "-Infinity".to_owned()
    } else {
        js_number(x)
    }
}

/// Converts a value like JavaScript's string conversion (`String(v)`, or a template literal).
/// For an object it is what `Object.prototype.toString` gives.
pub(crate) fn to_js_string(v: &Value) -> String {
    match v {
        Value::Null => "null".to_owned(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => number_to_string(*n),
        Value::String(t) => t.clone(),
        Value::Array(items) => items
            .iter()
            .map(|v| {
                if matches!(v, Value::Null) {
                    String::new()
                } else {
                    to_js_string(v)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".to_owned(),
    }
}

/// The value of an HTML attribute: `None` if the attribute is not written (`null`).
/// ProseMirror writes an attribute when the value is neither `null` nor `undefined`.
pub(crate) fn attribute(v: &Value) -> Option<String> {
    match v {
        Value::Null => None,
        other => Some(to_js_string(other)),
    }
}

/// `Number(s)` for a string.
pub(crate) fn string_to_number(s: &str) -> f64 {
    let t = trim(s);
    if t.is_empty() {
        return 0.0;
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (prefix, radix) in [("0x", 16), ("0X", 16), ("0b", 2), ("0B", 2), ("0o", 8), ("0O", 8)] {
        if let Some(digits) = t.strip_prefix(prefix).filter(|d| !d.is_empty()) {
            return digits
                .chars()
                .try_fold(0.0, |n, c| Some(n * f64::from(radix) + f64::from(c.to_digit(radix)?)))
                .unwrap_or(f64::NAN);
        }
    }
    // Rust also accepts `inf`, `nan` and the like, JavaScript does not: only digits, sign, point,
    // exponent.
    if !t.chars().all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E')) {
        return f64::NAN;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// The sign at the start of a number and what follows it, for `parseInt` and
/// `parseFloat`: they skip the white space before and do not mind what comes after the number.
fn signed(s: &str) -> (f64, &str) {
    let t = s.trim_start_matches(is_space);
    match t.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, t.strip_prefix('+').unwrap_or(t)),
    }
}

/// `parseInt(s, 10)`.
pub(crate) fn parse_int(s: &str) -> f64 {
    let (sign, digits) = signed(s);
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    sign * digits[..end].parse::<f64>().unwrap_or(f64::NAN)
}

/// `parseFloat(s)`.
pub(crate) fn parse_float(s: &str) -> f64 {
    let (sign, rest) = signed(s);
    if rest.starts_with("Infinity") {
        return sign * f64::INFINITY;
    }
    let bytes = rest.as_bytes();
    let digits = |from: usize| bytes[from..].iter().take_while(|b| b.is_ascii_digit()).count();
    let mut end = digits(0);
    if bytes.get(end) == Some(&b'.') {
        end += 1 + digits(end + 1);
    }
    if matches!(bytes.get(end), Some(b'e' | b'E')) {
        let exponent = end + 1 + usize::from(matches!(bytes.get(end + 1), Some(b'+' | b'-')));
        if digits(exponent) > 0 {
            end = exponent + digits(exponent);
        }
    }
    // No digits at all: Rust does not read `.` or an empty text either.
    sign * rest[..end].parse::<f64>().unwrap_or(f64::NAN)
}

/// `Number(value)`, for an attribute that may be missing (`undefined`).
pub(crate) fn to_number(v: Option<&Value>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Value::Null) => 0.0,
        Some(Value::Bool(b)) => f64::from(u8::from(*b)),
        Some(Value::Number(n)) => *n,
        Some(other) => string_to_number(&to_js_string(other)),
    }
}

/// `Math.round`: halves go towards positive infinity (`f64::round` goes away from zero).
pub(crate) fn math_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// `values.reduce((a, b) => a + b, 0)`: added one at a time, from zero.
pub fn sum(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |a, b| a + b)
}

/// `Math.max` of two numbers: `NaN` wins (`f64::max` ignores it).
pub(crate) fn math_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

/// `Math.min` of two numbers.
pub(crate) fn math_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

/// Every line break as `\n`: `s.replace(/\r\n?/g, "\n")`.
pub(crate) fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// Returns the text as the HTML parser gives it: `\r\n` and `\r` become `\n`, and U+0000
/// disappears.
pub(crate) fn html_text(s: &str) -> String {
    normalize_newlines(s).replace('\0', "")
}

/// Returns an attribute value as the HTML parser gives it: like text, but U+0000 becomes U+FFFD.
pub(crate) fn html_attribute_value(s: &str) -> String {
    normalize_newlines(s).replace('\0', "\u{fffd}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn js_whitespace_differs_from_rust_whitespace() {
        assert!(is_space('\u{feff}') && !is_space('\u{85}'));
        assert_eq!(trim("\u{85} a \u{feff}"), "\u{85} a");
    }

    #[test]
    fn number_from_string() {
        assert_eq!(string_to_number("5"), 5.0);
        assert_eq!(string_to_number(" 0x10 "), 16.0);
        assert!(string_to_number("abc").is_nan());
        assert!(string_to_number("inf").is_nan());
        assert!(string_to_number("1_0").is_nan());
        assert!(string_to_number("0x").is_nan() && string_to_number("0x+1").is_nan());
        assert_eq!(string_to_number("0x1ffffffffffffffffff"), 9_444_732_965_739_290_427_392.0);
        assert_eq!(string_to_number(""), 0.0);
        assert_eq!(parse_int("  -12px"), -12.0);
        assert!(parse_int("px").is_nan());
        assert_eq!(parse_float("1.5em"), 1.5);
        assert_eq!(parse_float(".5"), 0.5);
        assert_eq!(parse_float("-2.x"), -2.0);
        assert_eq!(parse_float("2e3x"), 2000.0);
        assert_eq!(parse_float("2e+"), 2.0);
        assert!(parse_float(".").is_nan() && parse_float(".e1").is_nan());
        assert_eq!(number_to_string(1e21), "1e+21");
        assert_eq!(number_to_string(2.5), "2.5");
    }

    #[test]
    fn rounding_as_javascript_does() {
        assert_eq!(math_round(2.5), 3.0);
        assert_eq!(math_round(-2.5), -2.0);
        assert_eq!(math_round(0.499_999_999_999_999_94), 0.0);
        assert!(math_max(1.0, f64::NAN).is_nan() && math_min(f64::NAN, 1.0).is_nan());
    }

    #[test]
    fn values_become_strings() {
        let list = |items: &[Value]| Value::Array(items.to_vec());
        let numbers = list(&[Value::Number(1.0), Value::Null, list(&[Value::Number(2.0), Value::Number(3.0)])]);
        assert_eq!(to_js_string(&numbers), "1,,2,3");
        assert_eq!(to_js_string(&Value::Object(lettera_model::Attrs::new())), "[object Object]");
        assert_eq!(to_js_string(&Value::Number(f64::INFINITY)), "Infinity");
        assert_eq!(to_js_string(&Value::Number(-0.0)), "0");
        assert!(!is_truthy(&Value::Number(0.0)) && is_truthy(&list(&[])));
    }

    #[test]
    fn html_text_normalizes_newlines() {
        assert_eq!(html_text("a\r\nb\rc\0d\r\0\n\r\r\n"), "a\nb\ncd\n\n\n\n");
        assert_eq!(html_attribute_value("a\0b\r"), "a\u{fffd}b\n");
    }
}
