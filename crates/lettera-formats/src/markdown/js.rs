//! Piccole funzioni che riproducono il comportamento di JavaScript dove differisce da quello di
//! Rust: gli spazi di `\s` e di `trim()`, la conversione dei valori in stringa, le terminazioni di
//! riga delle espressioni regolari.

use lettera_model::{numero_js, Valore};

/// I caratteri che `\s` e `String.prototype.trim` considerano spazio. Non sono quelli di
/// `char::is_whitespace`: JavaScript ha U+FEFF e non ha U+0085.
pub(crate) fn spazio(c: char) -> bool {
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

/// Gli spazi ASCII che turndown e collapse-whitespace conoscono: `[ \t\r\n]`.
pub(crate) fn spazio_ascii(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\r' | '\n')
}

/// Le terminazioni di riga di JavaScript: quelle dopo cui `^` (con il flag `m`) comincia una riga
/// e che il punto non attraversa.
pub(crate) fn fine_riga(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

/// `String.prototype.trim`.
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(spazio)
}

/// Quanti caratteri ha la stringa per JavaScript (`.length`): unità UTF-16.
pub(crate) fn lunghezza(s: &str) -> usize {
    s.encode_utf16().count()
}

/// La verità di un valore, come `if (valore)`.
pub(crate) fn vero(v: &Valore) -> bool {
    match v {
        Valore::Null => false,
        Valore::Bool(b) => *b,
        Valore::Numero(n) => *n != 0.0 && !n.is_nan(),
        Valore::Testo(t) => !t.is_empty(),
        Valore::Lista(_) | Valore::Oggetto(_) => true,
    }
}

/// Un numero come `String(x)`.
pub(crate) fn numero_a_stringa(x: f64) -> String {
    if x.is_nan() {
        "NaN".to_owned()
    } else if x == f64::INFINITY {
        "Infinity".to_owned()
    } else if x == f64::NEG_INFINITY {
        "-Infinity".to_owned()
    } else {
        numero_js(x)
    }
}

/// Un valore come la conversione in stringa di JavaScript (`String(v)`, o un modello di
/// stringa). Gli oggetti e le liste non compaiono negli attributi che il Markdown legge:
/// per loro è una stima.
pub(crate) fn a_stringa(v: &Valore) -> String {
    match v {
        Valore::Null => "null".to_owned(),
        Valore::Bool(b) => b.to_string(),
        Valore::Numero(n) => numero_a_stringa(*n),
        Valore::Testo(t) => t.clone(),
        Valore::Lista(voci) => voci
            .iter()
            .map(|v| {
                if matches!(v, Valore::Null) {
                    String::new()
                } else {
                    a_stringa(v)
                }
            })
            .collect::<Vec<_>>()
            .join(","),
        Valore::Oggetto(_) => "[object Object]".to_owned(),
    }
}

/// Il valore di un attributo HTML: `None` se l'attributo non si scrive (`null`).
/// ProseMirror scrive un attributo quando il valore non è `null` né `undefined`.
pub(crate) fn attributo(v: &Valore) -> Option<String> {
    match v {
        Valore::Null => None,
        altro => Some(a_stringa(altro)),
    }
}

/// `Number(s)` per una stringa: il valore di un attributo `start` riletto dal DOM.
pub(crate) fn stringa_a_numero(s: &str) -> f64 {
    let t = trim(s);
    if t.is_empty() {
        return 0.0;
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    for (prefisso, base) in [
        ("0x", 16),
        ("0X", 16),
        ("0b", 2),
        ("0B", 2),
        ("0o", 8),
        ("0O", 8),
    ] {
        if let Some(resto) = t.strip_prefix(prefisso) {
            return u64::from_str_radix(resto, base).map_or(f64::NAN, |n| n as f64);
        }
    }
    // Rust accetta anche `inf`, `nan` e simili, che JavaScript no: solo cifre, segno, punto, esponente.
    if !t
        .chars()
        .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E'))
    {
        return f64::NAN;
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// Il testo come lo dà il parser HTML: `\r\n` e `\r` diventano `\n`, e U+0000 sparisce.
pub(crate) fn testo_html(s: &str) -> String {
    if !s.contains(['\r', '\0']) {
        return s.to_owned();
    }
    let mut fuori = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\0' => {}
            '\r' => {
                if it.peek() == Some(&'\n') {
                    it.next();
                }
                fuori.push('\n');
            }
            c => fuori.push(c),
        }
    }
    fuori
}

/// Il valore di un attributo come lo dà il parser HTML: come il testo, ma U+0000 diventa U+FFFD.
pub(crate) fn valore_attributo_html(s: &str) -> String {
    if !s.contains(['\r', '\0']) {
        return s.to_owned();
    }
    testo_html(&s.replace('\0', "\u{fffd}"))
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn gli_spazi_di_js_non_sono_quelli_di_rust() {
        assert!(spazio('\u{feff}') && !spazio('\u{85}'));
        assert_eq!(trim("\u{85} a \u{feff}"), "\u{85} a");
    }

    #[test]
    fn numero_da_stringa() {
        assert_eq!(stringa_a_numero("5"), 5.0);
        assert_eq!(stringa_a_numero(" 0x10 "), 16.0);
        assert!(stringa_a_numero("abc").is_nan());
        assert!(stringa_a_numero("inf").is_nan());
        assert_eq!(numero_a_stringa(1e21), "1e+21");
        assert_eq!(numero_a_stringa(2.5), "2.5");
    }

    #[test]
    fn testo_html_normalizza_gli_a_capo() {
        assert_eq!(testo_html("a\r\nb\rc\0d"), "a\nb\ncd");
        assert_eq!(valore_attributo_html("a\0b\r"), "a\u{fffd}b\n");
    }
}
