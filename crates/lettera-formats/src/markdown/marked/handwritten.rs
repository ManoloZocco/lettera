//! Rules rewritten by hand, for speed.
//!
//! `inline.text` looks for its stopping point with a `[\s\S]*?` and a lookahead at every code unit,
//! and it is tried on every piece of text: with `regress` on the novel (953 KB) it was almost half
//! of the time. The other functions find where an extension or a span to mask begins. Each one that
//! replaces a rule has a test that compares it with `regress` on generated text (at the bottom).

use super::js16 as js;

fn is_at(s: &[u16], i: usize, c: u8) -> bool {
    s.get(i) == Some(&u16::from(c))
}

/// The code units of `[a-zA-Z0-9.!#$%&'*+\/=?_`{\|}~-]`, the email address class in the rules.
fn is_email_class(c: u16) -> bool {
    u8::try_from(c).is_ok_and(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?_`{|}~-".contains(&b))
}

/// `(?= {2,}\n)` in `s[i..]`.
fn two_spaces_then_newline(s: &[u16], i: usize) -> bool {
    let mut k = i;
    while is_at(s, k, b' ') {
        k += 1;
    }
    k - i >= 2 && is_at(s, k, b'\n')
}

/// `(?=[class]+@)` in `s[i..]`.
fn email_then_at(s: &[u16], i: usize) -> bool {
    let mut k = i;
    while s.get(k).copied().is_some_and(is_email_class) {
        k += 1;
    }
    k > i && is_at(s, k, b'@')
}

/// The length of the match of `inline.text` (gfm) on `src`, or `None` if it does not match:
///
/// ```text
/// ^([`~]+|[^`~])(?:(?= {2,}\n)|(?=[email]+@)|[\s\S]*?(?:(?=[\\<!\[`*~_]|\b_|[hH][tT][tT][pP][sS]?
///   |[fF][tT][pP]:\/\/|www\.|$)|[^ ](?= {2,}\n)|[^email](?=[email]+@)))
/// ```
///
/// The first group takes the whole run of `` ` `` and `~` (the rest always succeeds, thanks to `$`,
/// so there is no backtracking) or any single code unit. Then the first point that closes is
/// searched for: at every unit `j` the three alternatives, in order.
pub(super) fn inline_text_end(src: &[u16]) -> Option<usize> {
    let first = *src.first()?;
    let mut start = 1;
    if first == 0x60 || first == 0x7e {
        while src.get(start).is_some_and(|&c| c == 0x60 || c == 0x7e) {
            start += 1;
        }
    }
    if two_spaces_then_newline(src, start) || email_then_at(src, start) {
        return Some(start);
    }
    let mut j = start;
    loop {
        // (?=[\\<!\[`*~_]|\b_|http|ftp://|www\.|$): `\b_` is already in the set.
        let Some(&c) = src.get(j) else { return Some(j) };
        match u8::try_from(c) {
            Ok(b'\\' | b'<' | b'!' | b'[' | b'`' | b'*' | b'~' | b'_') => return Some(j),
            Ok(b'h' | b'H') if starts_with_ignore_case(&src[j..], "http") => return Some(j),
            Ok(b'f' | b'F') if starts_with_ignore_case(&src[j..], "ftp://") => return Some(j),
            Ok(b'w') if js::starts_with(&src[j..], "www.") => return Some(j),
            _ => {}
        }
        // [^ ](?= {2,}\n): needs a space right after.
        if c != 0x20 && is_at(src, j + 1, b' ') && two_spaces_then_newline(src, j + 1) {
            return Some(j + 1);
        }
        // [^email](?=[email]+@)
        if !is_email_class(c) && email_then_at(src, j + 1) {
            return Some(j + 1);
        }
        j += 1;
    }
}

/// Whether `s` begins with `needle` (ASCII) ignoring case: `[hH][tT][tT][pP]` etc.
fn starts_with_ignore_case(s: &[u16], needle: &str) -> bool {
    s.len() >= needle.len()
        && needle.bytes().zip(s).all(|(a, &c)| {
            c == u16::from(a) || (a.is_ascii_lowercase() && c == u16::from(a.to_ascii_uppercase()))
        })
}

/// The first index `>= from` where `masked` has a `[`, a `` ` `` or a `<`: the only ones where
/// `inline.blockSkip` can begin.
pub(super) fn block_candidate(masked: &[u16], from: usize) -> Option<usize> {
    masked
        .get(from..)?
        .iter()
        .position(|&c| c == 0x5b || c == 0x60 || c == 0x3c)
        .map(|p| p + from)
}

/// The first index of `\n[ \t]*\n` in `s`: the end of the first paragraph (the extensions'
/// `EMPTY_LINE` rule).
pub(super) fn empty_line(s: &[u16]) -> Option<usize> {
    let mut from = 0;
    while let Some(p) = js::position(js::tail(s, from), 0x0a) {
        let p = from + p;
        let mut k = p + 1;
        while s.get(k).is_some_and(|&c| c == 0x20 || c == 0x09) {
            k += 1;
        }
        if is_at(s, k, b'\n') {
            return Some(p);
        }
        from = p + 1;
    }
    None
}

/// The first index of `\[\^[\w-]+\]:` in `s` (the start of a footnote definition).
pub(super) fn footnote_start(s: &[u16]) -> Option<usize> {
    let mut from = 0;
    while let Some(p) = js::index_of_from(s, &[0x5b, 0x5e], from) {
        let mut k = p + 2;
        while s.get(k).is_some_and(|&c| {
            u8::try_from(c).is_ok_and(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        }) {
            k += 1;
        }
        if k > p + 2 && is_at(s, k, b']') && is_at(s, k + 1, b':') {
            return Some(p);
        }
        from = p + 1;
    }
    None
}

/// `min(indexOf)` of `$`, `==`, `^`, `~`, `[^` and `{{`: the inline start of the extensions.
pub(super) fn inline_extension_start(s: &[u16]) -> Option<usize> {
    (0..s.len()).find(|&i| match u8::try_from(s[i]) {
        Ok(b'$' | b'^' | b'~') => true,
        Ok(b'=') => is_at(s, i + 1, b'='),
        Ok(b'[') => is_at(s, i + 1, b'^'),
        Ok(b'{') => is_at(s, i + 1, b'{'),
        _ => false,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::rules::{lettera, Re};
    use super::super::rules_generated as g;
    use super::js::U;
    use super::*;

    /// A deterministic random number generator (xorshift).
    struct Rng(u64);
    impl Rng {
        fn next_u64(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next_u64() % n as u64) as usize
        }
    }

    fn random_text(c: &mut Rng, alphabet: &[&str], max: usize) -> U {
        let n = c.below(max + 1);
        let mut s = String::new();
        for _ in 0..n {
            s.push_str(alphabet[c.below(alphabet.len())]);
        }
        js::u(&s)
    }

    const TEXT_ALPHABET: &[&str] = &[
        "a", "b", "Z", "9", " ", "  ", "\n", "\t", "`", "~", "\\", "<", "!", "[", "*", "_", "-",
        ".", "@", "h", "H", "http", "HTTPS", "tTp", "ftp://", "FTP:", "www.", "www", "x@y", "é",
        "😀", "\u{2028}", "\u{a0}", "#", "$", "|", "=",
    ];

    #[test]
    fn handwritten_text_matches_regress() {
        let i_text = Re::new("inline.text", g::INLINE_TEXT.source, g::INLINE_TEXT.flags).unwrap();
        let mut c = Rng(0x9e37_79b9_7f4a_7c15);
        for _ in 0..200_000 {
            let s = random_text(&mut c, TEXT_ALPHABET, 14);
            let expected = i_text.search(&s).map(|m| m.whole().len());
            assert_eq!(
                inline_text_end(&s),
                expected,
                "text {:?}",
                js::to_string(&s)
            );
        }
    }

    #[test]
    fn handwritten_extension_searches_match_regress() {
        let empty_line_re = Re::new("empty line", lettera::EMPTY_LINE.source, "").unwrap();
        let footnote_re = Re::new("footnote", lettera::FOOTNOTE_START.source, "").unwrap();
        let alphabet = &[
            "a", "[", "^", "]", ":", "-", "_", "1", "\n", " ", "\t", "{", "}", "=", "$", "~",
            ":::", "[^1]:", "\n\n", "😀",
        ];
        let mut c = Rng(0xdead_beef_cafe_f00d);
        for _ in 0..300_000 {
            let s = random_text(&mut c, alphabet, 12);
            assert_eq!(
                empty_line(&s),
                empty_line_re.search(&s).map(|m| m.start()),
                "empty line on {:?}",
                js::to_string(&s)
            );
            assert_eq!(
                footnote_start(&s),
                footnote_re.search(&s).map(|m| m.start()),
                "footnote on {:?}",
                js::to_string(&s)
            );
            let expected = ["$", "==", "^", "~", "[^", "{{"]
                .iter()
                .filter_map(|a| js::index_of(&s, a))
                .min();
            assert_eq!(
                inline_extension_start(&s),
                expected,
                "inline on {:?}",
                js::to_string(&s)
            );
        }
    }
}
