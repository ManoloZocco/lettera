//! `JSON.parse` as JavaScript does it, for the image comments of the editor's Markdown
//! (`merge_image_metadata_comments`): `serde_json` refuses numbers too large for a float and lone
//! surrogates, which JavaScript reads.

use lettera_model::{Attrs, Value};

/// How deep a value can nest. Deeper ones are an error here and work in JavaScript; no editor
/// writes them in an image comment.
const MAX_DEPTH: usize = 256;

/// `JSON.parse(text)`: `None` where it throws. Of two properties with the same name the last wins.
pub(crate) fn parse(text: &str) -> Option<Value> {
    let mut p = Parser { s: text.as_bytes(), i: 0 };
    p.skip_space();
    let v = p.value(0)?;
    p.skip_space();
    (p.i == p.s.len()).then_some(v)
}

struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn skip_space(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn eat(&mut self, word: &str) -> bool {
        if self.s[self.i..].starts_with(word.as_bytes()) {
            self.i += word.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self, depth: usize) -> Option<Value> {
        if depth > MAX_DEPTH {
            return None;
        }
        match *self.s.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut members = Attrs::new();
                self.skip_space();
                if self.s.get(self.i) == Some(&b'}') {
                    self.i += 1;
                    return Some(Value::Object(members));
                }
                loop {
                    self.skip_space();
                    let key = self.string()?;
                    self.skip_space();
                    if self.s.get(self.i) != Some(&b':') {
                        return None;
                    }
                    self.i += 1;
                    self.skip_space();
                    let v = self.value(depth + 1)?;
                    members.insert(key, v);
                    self.skip_space();
                    match self.s.get(self.i)? {
                        b',' => self.i += 1,
                        b'}' => {
                            self.i += 1;
                            return Some(Value::Object(members));
                        }
                        _ => return None,
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                self.skip_space();
                if self.s.get(self.i) == Some(&b']') {
                    self.i += 1;
                    return Some(Value::Array(items));
                }
                loop {
                    self.skip_space();
                    items.push(self.value(depth + 1)?);
                    self.skip_space();
                    match self.s.get(self.i)? {
                        b',' => self.i += 1,
                        b']' => {
                            self.i += 1;
                            return Some(Value::Array(items));
                        }
                        _ => return None,
                    }
                }
            }
            b'"' => self.string().map(Value::String),
            b't' => self.eat("true").then_some(Value::Bool(true)),
            b'f' => self.eat("false").then_some(Value::Bool(false)),
            b'n' => self.eat("null").then_some(Value::Null),
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Option<Value> {
        let start = self.i;
        if self.s.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        match self.s.get(self.i)? {
            b'0' => self.i += 1,
            b'1'..=b'9' => self.digits(),
            _ => return None,
        }
        if self.s.get(self.i) == Some(&b'.') {
            self.i += 1;
            if !self.s.get(self.i)?.is_ascii_digit() {
                return None;
            }
            self.digits();
        }
        if matches!(self.s.get(self.i), Some(b'e' | b'E')) {
            self.i += 1;
            if matches!(self.s.get(self.i), Some(b'+' | b'-')) {
                self.i += 1;
            }
            if !self.s.get(self.i)?.is_ascii_digit() {
                return None;
            }
            self.digits();
        }
        let text = std::str::from_utf8(&self.s[start..self.i]).ok()?;
        text.parse::<f64>().ok().map(Value::Number)
    }

    fn digits(&mut self) {
        while self.s.get(self.i).is_some_and(u8::is_ascii_digit) {
            self.i += 1;
        }
    }

    /// A string; a lone surrogate written as `\uXXXX` becomes U+FFFD (the oracle's strings are
    /// made well formed the same way).
    fn string(&mut self) -> Option<String> {
        if self.s.get(self.i) != Some(&b'"') {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        let mut pending_high: Option<u32> = None;
        loop {
            let b = *self.s.get(self.i)?;
            if b == b'"' {
                self.i += 1;
                break;
            }
            if b < 0x20 {
                return None;
            }
            let flush_high = |out: &mut String, pending: &mut Option<u32>| {
                if pending.take().is_some() {
                    out.push('\u{fffd}');
                }
            };
            if b == b'\\' {
                self.i += 1;
                let e = *self.s.get(self.i)?;
                self.i += 1;
                if e == b'u' {
                    let hex = self.s.get(self.i..self.i + 4)?;
                    let code = u32::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?;
                    if !hex.iter().all(u8::is_ascii_hexdigit) {
                        return None;
                    }
                    self.i += 4;
                    match code {
                        0xd800..=0xdbff => {
                            flush_high(&mut out, &mut pending_high);
                            pending_high = Some(code);
                        }
                        0xdc00..=0xdfff => match pending_high.take() {
                            Some(high) => {
                                out.push(char::from_u32(0x10000 + ((high - 0xd800) << 10) + (code - 0xdc00))?);
                            }
                            None => out.push('\u{fffd}'),
                        },
                        _ => {
                            flush_high(&mut out, &mut pending_high);
                            out.push(char::from_u32(code)?);
                        }
                    }
                    continue;
                }
                flush_high(&mut out, &mut pending_high);
                out.push(match e {
                    b'"' => '"',
                    b'\\' => '\\',
                    b'/' => '/',
                    b'b' => '\u{8}',
                    b'f' => '\u{c}',
                    b'n' => '\n',
                    b'r' => '\r',
                    b't' => '\t',
                    _ => return None,
                });
                continue;
            }
            flush_high(&mut out, &mut pending_high);
            // A character of the text, which is valid UTF-8.
            let rest = std::str::from_utf8(&self.s[self.i..]).ok()?;
            let c = rest.chars().next()?;
            out.push(c);
            self.i += c.len_utf8();
        }
        if pending_high.is_some() {
            out.push('\u{fffd}');
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_like_json_parse() {
        let mut object = Attrs::new();
        object.insert("a", Value::Bool(true));
        assert_eq!(parse("  {\"a\": [1, 2.5e1, \"x\"], \"a\": true} "), Some(Value::Object(object)));
        assert_eq!(parse("[1, 2.5e1]"), Some(Value::Array(vec![Value::Number(1.0), Value::Number(25.0)])));
        assert_eq!(parse("1e400"), Some(Value::Number(f64::INFINITY)));
        assert_eq!(parse("01"), None);
        assert_eq!(parse("[1,]"), None);
        assert_eq!(parse("'a'"), None);
        assert_eq!(parse("\"a\nb\""), None);
        assert_eq!(parse("\"\\ud83d\\ude00\""), Some(Value::String("\u{1f600}".to_owned())));
        assert_eq!(parse("\"\\ud83d\""), Some(Value::String("\u{fffd}".to_owned())));
    }
}
