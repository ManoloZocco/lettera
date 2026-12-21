//! The RTF lexer. `\binN` takes exactly N raw bytes, so binary data can never be taken for groups
//! or control words. Groups left open or closed twice are for the caller to recover.

/// A token of an RTF file.
pub(super) enum Token<'a> {
    /// `{`.
    Open,
    /// `}`.
    Close,
    /// A control word with its numeric parameter, if it has one.
    Word { name: &'a str, param: Option<i32> },
    /// A control symbol: `\~`, `\*`, `\{`, ...
    Symbol(u8),
    /// `\'xx`: a byte in the code page of the font.
    Hex(u8),
    /// One byte of plain text.
    Byte(u8),
    /// The raw data of a `\binN`.
    Bin(&'a [u8]),
}

/// Reads tokens from a byte string.
pub(super) struct Lexer<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Lexer<'a> {
    pub(super) fn new(bytes: &'a [u8]) -> Self {
        Lexer { bytes, pos: 0 }
    }

    /// The offset of the next byte to read.
    fn position(&self) -> usize {
        self.pos
    }

    pub(super) fn next_token(&mut self) -> Option<Token<'a>> {
        loop {
            let b = *self.bytes.get(self.pos)?;
            self.pos += 1;
            return Some(match b {
                b'{' => Token::Open,
                b'}' => Token::Close,
                b'\\' => self.control()?,
                // Line breaks and NULs in the file are not text.
                b'\r' | b'\n' | b'\0' => continue,
                b => Token::Byte(b),
            });
        }
    }

    fn control(&mut self) -> Option<Token<'a>> {
        let b = *self.bytes.get(self.pos)?;
        if !b.is_ascii_alphabetic() {
            self.pos += 1;
            // A backslash before a line break is a paragraph mark (Cocoa writes it so). The `\n` of a
            // CRLF is skipped later, like any line break.
            if b == b'\r' || b == b'\n' {
                return Some(Token::Word { name: "par", param: None });
            }
            if b == b'\'' {
                let pair = self.bytes.get(self.pos..self.pos + 2).unwrap_or(&[]);
                let digit = |i: usize| pair.get(i).and_then(|b| char::from(*b).to_digit(16));
                return match (digit(0), digit(1)) {
                    (Some(hi), Some(lo)) => {
                        self.pos += 2;
                        Some(Token::Hex((hi * 16 + lo) as u8))
                    }
                    // A cut escape is taken for a plain apostrophe.
                    _ => Some(Token::Byte(b'\'')),
                };
            }
            return Some(Token::Symbol(b));
        }
        let start = self.pos;
        while self.bytes.get(self.pos).is_some_and(u8::is_ascii_alphabetic) {
            self.pos += 1;
        }
        let name = std::str::from_utf8(self.bytes.get(start..self.pos)?).unwrap_or("");
        // A minus sign with no digits belongs to the text that follows.
        let negative = self.bytes.get(self.pos) == Some(&b'-')
            && self.bytes.get(self.pos + 1).is_some_and(u8::is_ascii_digit);
        if negative {
            self.pos += 1;
        }
        let digits_start = self.pos;
        let mut value: i64 = 0;
        while let Some(d) = self.bytes.get(self.pos).filter(|b| b.is_ascii_digit()) {
            // Saturates well beyond the range of an `i32`: only the clamp below matters.
            value = (value * 10 + i64::from(d - b'0')).min(1 << 40);
            self.pos += 1;
        }
        let param = (self.pos > digits_start).then(|| {
            let n = if negative { -value } else { value };
            n.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
        });
        // One space after a control word belongs to it.
        if self.bytes.get(self.pos) == Some(&b' ') {
            self.pos += 1;
        }
        if name == "bin" {
            let n = param.unwrap_or(0).max(0) as usize;
            let end = self.pos.saturating_add(n).min(self.bytes.len());
            let payload = self.bytes.get(self.pos..end)?;
            self.pos = end;
            return Some(Token::Bin(payload));
        }
        Some(Token::Word { name, param })
    }
}

/// The bodies of the groups that are the destination `name` (`{\name ...}` or `{\*\name ...}`), in the
/// order in which they appear. A body starts after the destination word and ends before the closing
/// brace; a group that is not closed has no body.
pub(super) fn destination_groups<'a>(bytes: &'a [u8], name: &str) -> Vec<&'a [u8]> {
    let mut out = Vec::new();
    let mut lexer = Lexer::new(bytes);
    let mut depth = 0usize;
    // The depth of the group whose first word has not been seen yet.
    let mut expecting_word_at: Option<usize> = None;
    // The depth and the first byte of the body of the group being captured.
    let mut capture: Option<(usize, usize)> = None;
    loop {
        let before = lexer.position();
        let Some(token) = lexer.next_token() else { break };
        match token {
            Token::Open => {
                depth += 1;
                expecting_word_at = Some(depth);
            }
            Token::Close => {
                if let Some((d, start)) = capture {
                    if depth == d {
                        if let Some(body) = bytes.get(start..before) {
                            out.push(body);
                        }
                        capture = None;
                    }
                }
                depth = depth.saturating_sub(1);
                expecting_word_at = None;
            }
            Token::Symbol(b'*') if expecting_word_at == Some(depth) => {}
            Token::Word { name: word, .. } => {
                if expecting_word_at == Some(depth) && word == name && capture.is_none() {
                    capture = Some((depth, lexer.position()));
                }
                expecting_word_at = None;
            }
            _ => expecting_word_at = None,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens(src: &[u8]) -> Vec<String> {
        let mut lexer = Lexer::new(src);
        let mut out = Vec::new();
        while let Some(t) = lexer.next_token() {
            out.push(match t {
                Token::Open => "{".to_owned(),
                Token::Close => "}".to_owned(),
                Token::Word { name, param } => match param {
                    Some(p) => format!("\\{name}={p}"),
                    None => format!("\\{name}"),
                },
                Token::Symbol(b) => format!("sym {}", b as char),
                Token::Hex(b) => format!("hex {b:02x}"),
                Token::Byte(b) => format!("byte {}", b as char),
                Token::Bin(p) => format!("bin {}", p.len()),
            });
        }
        out
    }

    #[test]
    fn a_space_after_a_control_word_belongs_to_it_and_a_second_one_is_text() {
        assert_eq!(tokens(br"\b  x"), ["\\b", "byte  ", "byte x"]);
    }

    #[test]
    fn parameters_can_be_negative_and_a_lone_minus_is_text() {
        assert_eq!(tokens(br"\li-360 \b-x"), ["\\li=-360", "\\b", "byte -", "byte x"]);
    }

    #[test]
    fn huge_parameters_are_clamped_not_wrapped() {
        assert_eq!(
            tokens(br"\u99999999999999999999 \u-99999999999999999999"),
            ["\\u=2147483647", "\\u=-2147483648"]
        );
    }

    #[test]
    fn bin_payload_is_taken_raw_even_if_it_looks_like_groups() {
        // The payload is `}}{\\`: five bytes that must not be lexed.
        let src = br"{\rtf1 a\bin5 }}{\\x b}";
        let t = tokens(src);
        assert!(t.contains(&"bin 5".to_owned()), "{t:?}");
        assert_eq!(t.iter().filter(|s| *s == "{").count(), 1);
        assert_eq!(t.iter().filter(|s| *s == "}").count(), 1);
    }

    #[test]
    fn bin_past_the_end_takes_what_is_left() {
        assert_eq!(tokens(br"\bin999 abc"), ["bin 3"]);
    }

    #[test]
    fn a_backslash_before_a_line_break_is_one_paragraph_mark() {
        for src in [b"a\\\nb".as_slice(), b"a\\\r\nb", b"a\\\rb"] {
            assert_eq!(tokens(src), ["byte a", "\\par", "byte b"], "{src:?}");
        }
    }

    #[test]
    fn a_cut_hex_escape_is_an_apostrophe() {
        assert_eq!(tokens(br"\'4"), ["byte '", "byte 4"]);
        assert_eq!(tokens(br"\'zz"), ["byte '", "byte z", "byte z"]);
        assert_eq!(tokens(br"\'"), ["byte '"]);
    }

    #[test]
    fn a_file_that_ends_inside_a_control_word_does_not_loop() {
        assert_eq!(tokens(br"\"), Vec::<String>::new());
        assert_eq!(tokens(br"\fo"), ["\\fo"]);
    }

    #[test]
    fn destination_bodies_are_found_with_and_without_the_star() {
        let src = br"{\rtf1{\*\listtable{\list\listid5}}{\fonttbl{\f0 Arial;}} body}";
        let lists = destination_groups(src, "listtable");
        assert_eq!(lists.len(), 1);
        assert!(lists[0].starts_with(br"{\list"));
        assert_eq!(destination_groups(src, "fonttbl").len(), 1);
        assert!(destination_groups(src, "stylesheet").is_empty());
    }

    #[test]
    fn a_destination_that_is_not_closed_has_no_body() {
        assert!(destination_groups(br"{\rtf1{\fonttbl{\f0 Arial;}", "fonttbl").is_empty());
    }
}
