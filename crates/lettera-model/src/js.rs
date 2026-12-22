//! Small functions that reproduce JavaScript behavior where it differs from Rust's, shared by the
//! crates that port the code of today's app.

/// Returns true for the characters that `\s` and `String.prototype.trim` treat as whitespace.
/// They are not those of `char::is_whitespace`: JavaScript has U+FEFF and lacks U+0085.
pub fn is_space(c: char) -> bool {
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

/// `Number(s)` for a string.
pub fn string_to_number(s: &str) -> f64 {
    let t = s.trim_matches(is_space);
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
pub fn signed(s: &str) -> (f64, &str) {
    let t = s.trim_start_matches(is_space);
    match t.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, t.strip_prefix('+').unwrap_or(t)),
    }
}

/// `parseInt(s, 10)`.
pub fn parse_int(s: &str) -> f64 {
    let (sign, digits) = signed(s);
    let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
    sign * digits[..end].parse::<f64>().unwrap_or(f64::NAN)
}

/// `Math.round`: halves go towards positive infinity (`f64::round` goes away from zero).
pub fn math_round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}
