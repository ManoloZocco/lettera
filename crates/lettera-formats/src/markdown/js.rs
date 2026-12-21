//! Small functions that reproduce JavaScript behavior where it differs from Rust's: the
//! whitespace of `\s` and `trim()`, the conversion of values to strings, the line terminators of
//! regular expressions.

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
/// Objects and arrays do not appear in the attributes Markdown reads: for them this is an
/// estimate.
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

/// `Number(s)` for a string: the value of a `start` attribute read back from the DOM.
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
    for (prefix, base) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(rest) = t.strip_prefix(prefix) {
            return u64::from_str_radix(rest, base).map_or(f64::NAN, |n| n as f64);
        }
    }
    // Rust also accepts `inf`, `nan` and the like, JavaScript does not: only digits, sign, point,
    // exponent.
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
    {
        return f64::NAN;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// Returns the text as the HTML parser gives it: `\r\n` and `\r` become `\n`, and U+0000
/// disappears.
pub(crate) fn html_text(s: &str) -> String {
    if !s.contains(['\r', '\0']) {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\0' => {}
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                out.push('\n');
            }
            c => out.push(c),
        }
    }
    out
}

/// Returns an attribute value as the HTML parser gives it: like text, but U+0000 becomes U+FFFD.
pub(crate) fn html_attribute_value(s: &str) -> String {
    if !s.contains(['\r', '\0']) {
        return s.to_owned();
    }
    html_text(&s.replace('\0', "\u{fffd}"))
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
        assert_eq!(number_to_string(1e21), "1e+21");
        assert_eq!(number_to_string(2.5), "2.5");
    }

    #[test]
    fn html_text_normalizes_newlines() {
        assert_eq!(html_text("a\r\nb\rc\0d"), "a\nb\ncd");
        assert_eq!(html_attribute_value("a\0b\r"), "a\u{fffd}b\n");
    }
}
