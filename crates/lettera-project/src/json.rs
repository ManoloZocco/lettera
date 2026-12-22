//! JSON as `JSON.parse` reads it and `JSON.stringify(value, null, 2)` writes it.
//!
//! The files of a project are rewritten whole, so everything in them has to survive: the order of
//! the keys, the fields this version does not know, the last of two equal keys, lone surrogates,
//! numbers too big for `f64`. `serde_json` refuses some of these, and keeping the order with it
//! would turn `preserve_order` on for the whole workspace.

use std::borrow::Cow;
use std::collections::HashMap;

use lettera_model::{js_number, json_string};

use crate::Error;

/// How deep arrays and objects may be nested. The parser does not recurse, but whoever walks the
/// value does: this keeps every walk well inside a small stack. The app never writes more than a
/// few tens of levels.
pub const MAX_DEPTH: usize = 512;

/// A JavaScript string: UTF-8 unless it has a lone surrogate.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Text {
    Utf8(String),
    Utf16(Vec<u16>),
}

impl Text {
    fn from_units(units: Vec<u16>) -> Self {
        String::from_utf16(&units).map_or_else(|_| Text::Utf16(units), Text::Utf8)
    }

    /// The text, with U+FFFD in place of lone surrogates (what reaches a file written by the app).
    pub fn lossy(&self) -> Cow<'_, str> {
        match self {
            Text::Utf8(s) => Cow::Borrowed(s),
            Text::Utf16(u) => Cow::Owned(String::from_utf16_lossy(u)),
        }
    }
}

/// A value. Objects keep their keys as JavaScript orders them.
#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(Text),
    Array(Vec<Json>),
    Object(Object),
}

/// The entries of an object, in order, without repeated keys.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Object(Vec<(Text, Json)>);

impl Object {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<&Json> {
        self.0.iter().find(|(k, _)| matches!(k, Text::Utf8(k) if k == key)).map(|(_, v)| v)
    }

    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut Json> {
        self.0.iter_mut().find(|(k, _)| matches!(k, Text::Utf8(k) if k == key)).map(|(_, v)| v)
    }

    /// Adds a key that is not there yet.
    pub fn push(&mut self, key: &str, value: Json) {
        self.0.push((Text::Utf8(key.to_owned()), value));
    }

    /// Adds an entry at the end; the caller sees that the key is not there yet.
    pub fn push_entry(&mut self, key: Text, value: Json) {
        self.0.push((key, value));
    }

    /// Adds the entries of `other`, whose keys are not there yet.
    pub fn append(&mut self, other: &Object) {
        self.0.extend_from_slice(&other.0);
    }

    /// `object[key] = value`: in its place if the key is there, at the end if not.
    pub fn set(&mut self, key: &str, value: Json) {
        match self.get_mut(key) {
            Some(old) => *old = value,
            None => self.push(key, value),
        }
    }

    /// Takes away the keys that `drop` picks.
    pub fn remove(&mut self, drop: impl Fn(&str) -> bool) {
        self.0.retain(|(k, _)| !matches!(k, Text::Utf8(k) if drop(k)));
    }

    pub fn iter(&self) -> std::slice::Iter<'_, (Text, Json)> {
        self.0.iter()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Json {
    pub fn string(s: &str) -> Self {
        Json::String(Text::Utf8(s.to_owned()))
    }

    /// The field of an object; `None` for anything else, like a missing property.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(o) => o.get(key),
            _ => None,
        }
    }

    /// The text, if this is a string.
    pub fn as_str(&self) -> Option<Cow<'_, str>> {
        match self {
            Json::String(s) => Some(s.lossy()),
            _ => None,
        }
    }

    /// `JSON.stringify(self, null, 2)`.
    pub fn to_pretty(&self) -> String {
        let mut out = String::new();
        self.write(&mut out, 0);
        out
    }

    fn write(&self, out: &mut String, level: usize) {
        let line = |out: &mut String, level: usize| {
            out.push('\n');
            out.extend(std::iter::repeat_n("  ", level));
        };
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Json::Number(n) => out.push_str(&js_number(*n)),
            Json::String(s) => write_text(out, s),
            Json::Array(items) if items.is_empty() => out.push_str("[]"),
            Json::Object(o) if o.is_empty() => out.push_str("{}"),
            Json::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    out.push(if i == 0 { '[' } else { ',' });
                    line(out, level + 1);
                    item.write(out, level + 1);
                }
                line(out, level);
                out.push(']');
            }
            Json::Object(o) => {
                for (i, (key, value)) in o.0.iter().enumerate() {
                    out.push(if i == 0 { '{' } else { ',' });
                    line(out, level + 1);
                    write_text(out, key);
                    out.push_str(": ");
                    value.write(out, level + 1);
                }
                line(out, level);
                out.push('}');
            }
        }
    }
}

/// A string as `JSON.stringify` quotes it.
pub fn write_text(out: &mut String, text: &Text) {
    match text {
        Text::Utf8(s) => out.push_str(&json_string(s)),
        Text::Utf16(units) => {
            out.push('"');
            let mut run = String::new();
            let flush = |out: &mut String, run: &mut String| {
                let quoted = json_string(run);
                out.push_str(&quoted[1..quoted.len() - 1]);
                run.clear();
            };
            for c in char::decode_utf16(units.iter().copied()) {
                match c {
                    Ok(c) => run.push(c),
                    Err(e) => {
                        flush(out, &mut run);
                        out.push_str(&format!("\\u{:04x}", e.unpaired_surrogate()));
                    }
                }
            }
            flush(out, &mut run);
            out.push('"');
        }
    }
}

/// An array or object that is still open.
enum Open {
    Array(Vec<Json>),
    Object { entries: Vec<(Text, Json)>, at: HashMap<Text, usize>, key: Text },
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    fn fail<T>(&self) -> Result<T, Error> {
        Err(Error::Syntax(self.at))
    }

    /// The only white space of JSON; a byte order mark is an error.
    fn space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), Error> {
        if self.peek() != Some(byte) {
            return self.fail();
        }
        self.at += 1;
        Ok(())
    }

    fn string(&mut self) -> Result<Text, Error> {
        self.expect(b'"')?;
        let mut plain = String::new();
        // Only used from the first `\u` escape of a surrogate on.
        let mut units: Vec<u16> = Vec::new();
        loop {
            let start = self.at;
            while matches!(self.peek(), Some(c) if c != b'"' && c != b'\\' && c >= 0x20) {
                self.at += 1;
            }
            let run = &self.text[start..self.at];
            if units.is_empty() {
                plain.push_str(run);
            } else {
                units.extend(run.encode_utf16());
            }
            match self.peek() {
                Some(b'"') => break,
                Some(b'\\') => self.at += 1,
                _ => return self.fail(),
            }
            let unit = match self.peek() {
                Some(b'"') => u16::from(b'"'),
                Some(b'\\') => u16::from(b'\\'),
                Some(b'/') => u16::from(b'/'),
                Some(b'b') => 8,
                Some(b'f') => 12,
                Some(b'n') => 10,
                Some(b'r') => 13,
                Some(b't') => 9,
                Some(b'u') => {
                    let hex = self.text.get(self.at + 1..self.at + 5);
                    let hex = hex.filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()));
                    let Some(unit) = hex.and_then(|h| u16::from_str_radix(h, 16).ok()) else {
                        return self.fail();
                    };
                    self.at += 4;
                    unit
                }
                _ => return self.fail(),
            };
            self.at += 1;
            match char::from_u32(u32::from(unit)) {
                Some(c) if units.is_empty() => plain.push(c),
                _ => {
                    if units.is_empty() {
                        units.extend(plain.encode_utf16());
                    }
                    units.push(unit);
                }
            }
        }
        self.at += 1;
        Ok(if units.is_empty() { Text::Utf8(plain) } else { Text::from_units(units) })
    }

    fn number(&mut self) -> Result<f64, Error> {
        let start = self.at;
        let digits = |p: &mut Self| {
            let from = p.at;
            while matches!(p.peek(), Some(b'0'..=b'9')) {
                p.at += 1;
            }
            if p.at == from {
                p.fail()
            } else {
                Ok(())
            }
        };
        if self.peek() == Some(b'-') {
            self.at += 1;
        }
        if self.peek() == Some(b'0') {
            self.at += 1;
        } else {
            digits(self)?;
        }
        if self.peek() == Some(b'.') {
            self.at += 1;
            digits(self)?;
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.at += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.at += 1;
            }
            digits(self)?;
        }
        // Rust reads a too big number as infinity and rounds like JavaScript.
        self.text[start..self.at].parse().map_err(|_| Error::Syntax(start))
    }

    fn word(&mut self, word: &str, value: Json) -> Result<Json, Error> {
        if !self.text[self.at..].starts_with(word) {
            return self.fail();
        }
        self.at += word.len();
        Ok(value)
    }

    /// The key of an object and the colon after it.
    fn key(&mut self) -> Result<Text, Error> {
        self.space();
        let key = self.string()?;
        self.space();
        self.expect(b':')?;
        Ok(key)
    }
}

/// The index that a key is for an array, which JavaScript puts before the other keys.
pub fn array_index(key: &Text) -> Option<u32> {
    let Text::Utf8(k) = key else { return None };
    let canonical = k == "0" || (!k.starts_with('0') && k.bytes().all(|b| b.is_ascii_digit()));
    k.parse::<u32>().ok().filter(|&n| canonical && n != u32::MAX)
}

fn close_object(mut entries: Vec<(Text, Json)>) -> Json {
    if entries.iter().any(|(k, _)| array_index(k).is_some()) {
        // Stable: the other keys, all equal here, keep their order.
        entries.sort_by_key(|(k, _)| array_index(k).map_or((1, 0), |n| (0, n)));
    }
    Json::Object(Object(entries))
}

/// `JSON.parse`.
pub fn parse(text: &str) -> Result<Json, Error> {
    let mut p = Parser { text, at: 0 };
    let mut stack: Vec<Open> = Vec::new();
    loop {
        p.space();
        let mut value = match p.peek() {
            Some(open @ (b'[' | b'{')) => {
                if stack.len() >= MAX_DEPTH {
                    return Err(Error::TooDeep);
                }
                p.at += 1;
                p.space();
                if open == b'[' {
                    if p.peek() != Some(b']') {
                        stack.push(Open::Array(Vec::new()));
                        continue;
                    }
                    p.at += 1;
                    Json::Array(Vec::new())
                } else {
                    if p.peek() != Some(b'}') {
                        let key = p.key()?;
                        stack.push(Open::Object { entries: Vec::new(), at: HashMap::new(), key });
                        continue;
                    }
                    p.at += 1;
                    Json::Object(Object::new())
                }
            }
            Some(b'"') => Json::String(p.string()?),
            Some(b'n') => p.word("null", Json::Null)?,
            Some(b't') => p.word("true", Json::Bool(true))?,
            Some(b'f') => p.word("false", Json::Bool(false))?,
            _ => Json::Number(p.number()?),
        };
        // Puts the value in what is open, closing all that ends here.
        loop {
            p.space();
            match stack.pop() {
                None => return if p.at == text.len() { Ok(value) } else { p.fail() },
                Some(Open::Array(mut items)) => {
                    items.push(value);
                    if p.peek() == Some(b',') {
                        p.at += 1;
                        stack.push(Open::Array(items));
                        break;
                    }
                    p.expect(b']')?;
                    value = Json::Array(items);
                }
                Some(Open::Object { mut entries, mut at, key }) => {
                    // A repeated key keeps its first place and takes the last value.
                    match at.get(&key) {
                        Some(&i) => entries[i].1 = value,
                        None => {
                            at.insert(key.clone(), entries.len());
                            entries.push((key, value));
                        }
                    }
                    if p.peek() == Some(b',') {
                        p.at += 1;
                        let key = p.key()?;
                        stack.push(Open::Object { entries, at, key });
                        break;
                    }
                    p.expect(b'}')?;
                    value = close_object(entries);
                }
            }
        }
    }
}
