//! From the bytes of the text to characters: code pages, `\uN` with its fallback bytes, and the
//! cleaning of the characters that are not text.

use encoding_rs::Encoding;

/// Takes out the control characters and the invisible ones that only matter to layout: soft hyphens
/// and zero-width spaces go away, and a line break is one space (a CRLF pair is one break). U+200C and U+200D stay: they matter in Arabic, Indic scripts and
/// emoji sequences.
pub(super) fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{ad}' | '\u{200b}' | '\u{feff}' => {}
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(' ');
            }
            '\n' => out.push(' '),
            c if c.is_control() && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

/// Decodes the text bytes: it holds the bytes that wait for a character set, the characters that a
/// `\uN` makes skip, and the first half of a surrogate pair.
pub(super) struct TextDecoder {
    default_encoding: &'static Encoding,
    pending: Vec<u8>,
    skip: u32,
    surrogate: Option<u16>,
}

impl TextDecoder {
    pub(super) fn new(default_encoding: &'static Encoding) -> Self {
        TextDecoder { default_encoding, pending: Vec::new(), skip: 0, surrogate: None }
    }

    /// A byte of text. The `\uN` that came before may want it skipped, because it is the same
    /// character in the code page, for readers that do not know Unicode.
    pub(super) fn byte(&mut self, b: u8) {
        if self.skip > 0 {
            self.skip -= 1;
        } else {
            self.pending.push(b);
        }
    }

    /// True if a `\uN` wants the character that comes now (a symbol like `\~`) skipped.
    pub(super) fn skip_char(&mut self) -> bool {
        if self.skip > 0 {
            self.skip -= 1;
            true
        } else {
            false
        }
    }

    pub(super) fn has_pending(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Decodes and takes the waiting bytes, with the encoding of the font.
    pub(super) fn take_pending(&mut self, encoding: Option<&'static Encoding>) -> Option<String> {
        if self.pending.is_empty() {
            return None;
        }
        let bytes = std::mem::take(&mut self.pending);
        let (text, _, _) = encoding.unwrap_or(self.default_encoding).decode(&bytes);
        Some(text.into_owned())
    }

    /// `\uN`: the character, if it is complete (the first half of a surrogate pair is kept until the
    /// second comes), and the next `uc_skip` characters are skipped.
    pub(super) fn unicode(&mut self, param: Option<i32>, uc_skip: u32) -> Option<char> {
        // A new `\u` ends the skipping of the previous one.
        self.skip = 0;
        let n = param?;
        // The number is a signed 16-bit one: the code units above 32767 are written negative.
        let unit = n.rem_euclid(65536) as u16;
        let out = match (self.surrogate.take(), unit) {
            (None, high @ 0xD800..=0xDBFF) => {
                self.surrogate = Some(high);
                None
            }
            (Some(high), low @ 0xDC00..=0xDFFF) => {
                let code = 0x10000 + ((u32::from(high) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
                char::from_u32(code)
            }
            // `char::from_u32` refuses a lone surrogate: it is lost, as the text cannot hold it.
            (_, unit) => char::from_u32(u32::from(unit)),
        };
        self.skip = uc_skip;
        out
    }
}

/// The encoding of a code page (`\ansicpgN`).
pub(super) fn codepage_encoding(cp: u32) -> &'static Encoding {
    match cp {
        932 => encoding_rs::SHIFT_JIS,
        936 => encoding_rs::GBK,
        949 => encoding_rs::EUC_KR,
        950 => encoding_rs::BIG5,
        874 => encoding_rs::WINDOWS_874,
        1250 => encoding_rs::WINDOWS_1250,
        1251 => encoding_rs::WINDOWS_1251,
        1253 => encoding_rs::WINDOWS_1253,
        1254 => encoding_rs::WINDOWS_1254,
        1255 => encoding_rs::WINDOWS_1255,
        1256 => encoding_rs::WINDOWS_1256,
        1257 => encoding_rs::WINDOWS_1257,
        1258 => encoding_rs::WINDOWS_1258,
        10000 => encoding_rs::MACINTOSH,
        65001 => encoding_rs::UTF_8,
        _ => encoding_rs::WINDOWS_1252,
    }
}

/// The encoding of a font by its character set (`\fcharsetN`); `default` for the Western ones.
pub(super) fn charset_encoding(charset: i32, default: &'static Encoding) -> &'static Encoding {
    match charset {
        77 => encoding_rs::MACINTOSH,
        128 => encoding_rs::SHIFT_JIS,
        129 => encoding_rs::EUC_KR,
        134 => encoding_rs::GBK,
        136 => encoding_rs::BIG5,
        161 => encoding_rs::WINDOWS_1253,
        162 => encoding_rs::WINDOWS_1254,
        163 => encoding_rs::WINDOWS_1258,
        177 => encoding_rs::WINDOWS_1255,
        178..=180 => encoding_rs::WINDOWS_1256,
        186 => encoding_rs::WINDOWS_1257,
        204 => encoding_rs::WINDOWS_1251,
        222 => encoding_rs::WINDOWS_874,
        238 => encoding_rs::WINDOWS_1250,
        _ => default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joiners_are_kept_and_layout_invisibles_go() {
        assert_eq!(clean_text("می\u{200c}خواهم"), "می\u{200c}خواهم");
        assert_eq!(clean_text("👨\u{200d}👩"), "👨\u{200d}👩");
        assert_eq!(clean_text("a\u{ad}b\u{200b}c\u{feff}d\u{a0}e"), "abcd\u{a0}e");
    }

    #[test]
    fn line_breaks_are_one_space_and_tabs_stay() {
        assert_eq!(clean_text("a\r\nb\rc\nd\te\u{1}f"), "a b c d\tef");
    }

    #[test]
    fn unicode_skips_the_fallback_and_pairs_surrogates() {
        let mut d = TextDecoder::new(encoding_rs::WINDOWS_1252);
        assert_eq!(d.unicode(Some(8217), 1), Some('\u{2019}'));
        d.byte(0x92);
        assert!(d.take_pending(None).is_none(), "the fallback byte is skipped");
        // U+1F600 as `\u-10179?\u-8704?`.
        assert_eq!(d.unicode(Some(-10179), 1), None);
        assert_eq!(d.unicode(Some(-8704), 1), Some('\u{1F600}'));
    }

    #[test]
    fn a_lone_surrogate_is_dropped() {
        let mut d = TextDecoder::new(encoding_rs::WINDOWS_1252);
        assert_eq!(d.unicode(Some(0xDC00), 0), None);
        assert_eq!(d.unicode(Some(0xD800), 0), None);
        assert_eq!(d.unicode(Some(65), 0), Some('A'));
    }
}
