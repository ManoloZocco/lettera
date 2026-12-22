//! JavaScript behaviour where it differs from Rust's, for the values of [`Json`].

use lettera_model::js::string_to_number;
use lettera_model::js_number;

use crate::json::Json;

/// `if (value)`, where `None` is `undefined`.
pub(crate) fn is_truthy(v: Option<&Json>) -> bool {
    match v {
        None | Some(Json::Null) => false,
        Some(Json::Bool(b)) => *b,
        Some(Json::Number(n)) => *n != 0.0 && !n.is_nan(),
        Some(Json::String(s)) => !s.lossy().is_empty(),
        Some(Json::Array(_) | Json::Object(_)) => true,
    }
}

/// `String(value)`, or `${value}`.
pub(crate) fn to_js_string(v: Option<&Json>) -> String {
    match v {
        None => "undefined".to_owned(),
        Some(Json::Null) => "null".to_owned(),
        Some(Json::Bool(b)) => b.to_string(),
        Some(Json::Number(n)) if n.is_finite() => js_number(*n),
        Some(Json::Number(n)) => (if n.is_nan() { "NaN" } else if *n > 0.0 { "Infinity" } else { "-Infinity" }).to_owned(),
        Some(Json::String(s)) => s.lossy().into_owned(),
        Some(Json::Array(items)) => items
            .iter()
            .map(|v| if *v == Json::Null { String::new() } else { to_js_string(Some(v)) })
            .collect::<Vec<_>>()
            .join(","),
        Some(Json::Object(_)) => "[object Object]".to_owned(),
    }
}

/// `Number(value)`.
pub(crate) fn to_number(v: Option<&Json>) -> f64 {
    match v {
        None => f64::NAN,
        Some(Json::Null) => 0.0,
        Some(Json::Bool(b)) => f64::from(u8::from(*b)),
        Some(Json::Number(n)) => *n,
        Some(other) => string_to_number(&to_js_string(Some(other))),
    }
}

/// `escapeHtml` of `src/lib/html-content.ts`.
pub(crate) fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}
