//! Small functions that reproduce JavaScript behavior where it differs from Rust's: the
//! whitespace of `\s` and `trim()`, the conversion of values to strings and of strings to numbers,
//! the character classes of regular expressions.

pub(crate) use lettera_model::js::{is_space, math_round, parse_int, string_to_number};
use lettera_model::js::signed;
use lettera_model::{js_number, Value};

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
