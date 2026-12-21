//! JavaScript strings, which are sequences of UTF-16 units: `marked` slices, measures and searches
//! by unit, and a cut can fall inside a surrogate pair (an emoji). To repeat the same results,
//! byte for byte, the port keeps texts as `Vec<u16>` and passes them as `&[u16]`; the functions
//! below are the few `String` operations needed.

use crate::markdown::js::is_space as is_space_char;

/// An owned JavaScript string.
pub(super) type U = Vec<u16>;

/// From `&str` to a JavaScript string.
pub(super) fn u(s: &str) -> U {
    s.encode_utf16().collect()
}

/// From a JavaScript string to `String`, with U+FFFD in place of lone surrogates
/// (`String.prototype.toWellFormed`).
pub(super) fn to_string(s: &[u16]) -> String {
    String::from_utf16_lossy(s)
}

/// Whether the unit is whitespace for JavaScript's `\s` and `trim()`.
pub(super) fn is_space(c: u16) -> bool {
    char::from_u32(u32::from(c)).is_some_and(is_space_char)
}

/// `String.prototype.trim`.
pub(super) fn trim(s: &[u16]) -> &[u16] {
    trim_end(trim_start(s))
}

/// `String.prototype.trimStart`.
pub(super) fn trim_start(s: &[u16]) -> &[u16] {
    let n = s.iter().take_while(|&&c| is_space(c)).count();
    &s[n..]
}

/// `String.prototype.trimEnd`.
pub(super) fn trim_end(s: &[u16]) -> &[u16] {
    let n = s.iter().rev().take_while(|&&c| is_space(c)).count();
    &s[..s.len() - n]
}

/// `s.slice(from, to)` with indices that can be negative (they count from the end).
pub(super) fn slice(s: &[u16], from: isize, to: isize) -> &[u16] {
    let n = s.len() as isize;
    let norm = |i: isize| if i < 0 { (n + i).max(0) } else { i.min(n) } as usize;
    let (from, to) = (norm(from), norm(to));
    if from >= to {
        &[]
    } else {
        &s[from..to]
    }
}

/// `s.slice(from)`.
pub(super) fn tail(s: &[u16], from: usize) -> &[u16] {
    &s[from.min(s.len())..]
}

/// `s.substring(0, n)`.
pub(super) fn head(s: &[u16], n: usize) -> &[u16] {
    &s[..n.min(s.len())]
}

/// `s.indexOf(needle)` for a literal needle.
pub(super) fn index_of(s: &[u16], needle: &str) -> Option<usize> {
    if needle.is_ascii() {
        let b = needle.as_bytes();
        let Some(&first) = b.first() else {
            return Some(0);
        };
        if b.len() > s.len() {
            return None;
        }
        let last_start = s.len() - b.len();
        let mut i = 0;
        while i <= last_start {
            let p = s[i..=last_start]
                .iter()
                .position(|&c| c == u16::from(first))?;
            i += p;
            if b.iter().zip(&s[i..]).all(|(&a, &c)| c == u16::from(a)) {
                return Some(i);
            }
            i += 1;
        }
        return None;
    }
    let needle: Vec<u16> = needle.encode_utf16().collect();
    index_of_from(s, &needle, 0)
}

/// `s.indexOf(needle, from)`.
pub(super) fn index_of_from(s: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from.min(s.len()));
    }
    if from >= s.len() || needle.len() > s.len() - from {
        return None;
    }
    let first = needle[0];
    let last_start = s.len() - needle.len();
    let mut i = from;
    while i <= last_start {
        i += s[i..=last_start].iter().position(|&c| c == first)?;
        if &s[i..i + needle.len()] == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

/// The position of a unit.
pub(super) fn position(s: &[u16], c: u16) -> Option<usize> {
    s.iter().position(|&x| x == c)
}

/// `s.startsWith(needle)`.
pub(super) fn starts_with(s: &[u16], needle: &str) -> bool {
    let mut it = s.iter();
    needle.encode_utf16().all(|c| it.next() == Some(&c))
}

/// `s === "literal"`.
pub(super) fn equals(s: &[u16], other: &str) -> bool {
    s.iter().copied().eq(other.encode_utf16())
}

/// `s.split("\n")`.
pub(super) fn lines(s: &[u16]) -> Vec<&[u16]> {
    s.split(|&c| c == 0x0a).collect()
}

/// `lines.join('\n')`.
pub(super) fn join<'a>(lines: impl Iterator<Item = &'a [u16]>) -> U {
    let mut out = U::new();
    for (i, r) in lines.enumerate() {
        if i > 0 {
            out.push(0x0a);
        }
        out.extend_from_slice(r);
    }
    out
}

/// `s.split("\n", 1)[0]`: up to the first newline, excluded.
pub(super) fn first_line(s: &[u16]) -> &[u16] {
    match position(s, 0x0a) {
        Some(p) => &s[..p],
        None => s,
    }
}

/// marked's `rtrim(s, c)`: removes the trailing `c`s.
pub(super) fn rtrim(s: &[u16], c: u16) -> &[u16] {
    let n = s.iter().rev().take_while(|&&x| x == c).count();
    &s[..s.len() - n]
}

/// `s.replace(/c$/, '')`: removes a single trailing `c`.
pub(super) fn rtrim_once(s: &[u16], c: u16) -> &[u16] {
    match s.split_last() {
        Some((&last, rest)) if last == c => rest,
        _ => s,
    }
}

/// How many code points the string has (`[...s].length`): a surrogate pair counts as one.
pub(super) fn code_point_count(s: &[u16]) -> usize {
    char::decode_utf16(s.iter().copied()).count()
}

/// The units of the first code point (`[...s][0].length`): 2 for a pair, otherwise 1; 0 if the
/// string is empty.
pub(super) fn first_code_point_len(s: &[u16]) -> usize {
    match s {
        [] => 0,
        [0xd800..=0xdbff, 0xdc00..=0xdfff, ..] => 2,
        _ => 1,
    }
}

/// `s.toLowerCase()`: lone surrogates stay as they were.
pub(super) fn to_lowercase(s: &[u16]) -> U {
    let mut out = U::with_capacity(s.len());
    let mut run = String::new();
    let flush = |run: &mut String, out: &mut U| {
        if !run.is_empty() {
            out.extend(run.to_lowercase().encode_utf16());
            run.clear();
        }
    };
    for c in char::decode_utf16(s.iter().copied()) {
        match c {
            Ok(c) => run.push(c),
            Err(e) => {
                flush(&mut run, &mut out);
                out.push(e.unpaired_surrogate());
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// `+digits` for a string of ASCII digits only (at most nine: the number of a list).
pub(super) fn parse_number(digits: &[u16]) -> u64 {
    digits
        .iter()
        .fold(0u64, |a, &c| a * 10 + u64::from(c - 0x30))
}

/// `encodeURI(s)`, or `None` if `s` has a lone surrogate (JavaScript throws `URIError`).
pub(super) fn encode_uri(s: &[u16]) -> Option<U> {
    const UNRESERVED: &[u8] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789;,/?:@&=+$-_.!~*'()#";
    let mut out = U::with_capacity(s.len());
    for c in char::decode_utf16(s.iter().copied()) {
        let c = c.ok()?;
        if c.is_ascii() && UNRESERVED.contains(&(c as u8)) {
            out.push(c as u16);
        } else {
            let mut buf = [0u8; 4];
            for b in c.encode_utf8(&mut buf).bytes() {
                out.extend(format!("%{b:02X}").encode_utf16());
            }
        }
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn slices_like_javascript() {
        let s = u("abcdef");
        assert_eq!(to_string(slice(&s, 1, -1)), "bcde");
        assert_eq!(to_string(slice(&s, -2, 10)), "ef");
        assert_eq!(to_string(slice(&s, 4, 2)), "");
        assert_eq!(to_string(tail(&s, 9)), "");
    }

    #[test]
    fn finds_units() {
        let s = u("a:::b:::");
        assert_eq!(index_of(&s, ":::"), Some(1));
        assert_eq!(index_of_from(&s, &u(":::"), 2), Some(5));
        assert_eq!(index_of(&s, "x"), None);
        assert_eq!(index_of(&s, ""), Some(0));
    }

    #[test]
    fn an_emoji_is_two_units_and_one_code_point() {
        let s = u("😀a");
        assert_eq!(s.len(), 3);
        assert_eq!(code_point_count(&s), 2);
        assert_eq!(first_code_point_len(&s), 2);
        assert_eq!(first_code_point_len(&s[1..]), 1);
    }

    #[test]
    fn encode_uri_like_javascript() {
        assert_eq!(
            to_string(&encode_uri(&u("a b/é?x=1#y")).unwrap()),
            "a%20b/%C3%A9?x=1#y"
        );
        assert!(encode_uri(&[0xd800]).is_none());
        assert_eq!(to_string(&encode_uri(&u("😀")).unwrap()), "%F0%9F%98%80");
        assert_eq!(to_string(&encode_uri(&u("[]%")).unwrap()), "%5B%5D%25");
    }

    #[test]
    fn trim_uses_javascript_whitespace() {
        assert_eq!(to_string(trim(&u("\u{feff} a \u{85}"))), "a \u{85}");
    }

    #[test]
    fn lowercases_around_lone_surrogates() {
        let mut s = u("ÀB");
        s.push(0xd800);
        s.extend(u("C"));
        let m = to_lowercase(&s);
        assert_eq!(m, [u("àb"), vec![0xd800], u("c")].concat());
    }
}
