//! Decoding and encoding of source/plain-text files so that opening a file and
//! saving it again without edits reproduces the original bytes: same encoding,
//! same BOM, same line endings, same (absent) trailing newline.

use encoding_rs::WINDOWS_1252;
use serde::{Deserialize, Serialize};

/// How many leading bytes are searched for a NUL to tell binary from text.
const BINARY_SNIFF_LEN: usize = 8192;

const BOM_UTF8: [u8; 3] = [0xEF, 0xBB, 0xBF];
const BOM_UTF16LE: [u8; 2] = [0xFF, 0xFE];
const BOM_UTF16BE: [u8; 2] = [0xFE, 0xFF];

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum TextEncoding {
    #[serde(rename = "utf-8")]
    Utf8,
    #[serde(rename = "utf-16le")]
    Utf16le,
    #[serde(rename = "utf-16be")]
    Utf16be,
    #[serde(rename = "windows-1252")]
    Windows1252,
}

#[derive(Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct DecodedText {
    pub text: String,
    pub encoding: TextEncoding,
    pub bom: bool,
}

fn decode_utf16(bytes: &[u8], encoding: TextEncoding) -> Result<DecodedText, String> {
    // Odd length or a lone surrogate cannot be written back identically, so
    // refuse instead of substituting U+FFFD and silently corrupting on save.
    if bytes.len() % 2 != 0 {
        return Err("INVALID_UTF16".to_string());
    }
    let units = bytes.chunks_exact(2).map(|c| match encoding {
        TextEncoding::Utf16be => u16::from_be_bytes([c[0], c[1]]),
        _ => u16::from_le_bytes([c[0], c[1]]),
    });
    let text = char::decode_utf16(units)
        .collect::<Result<String, _>>()
        .map_err(|_| "INVALID_UTF16".to_string())?;
    Ok(DecodedText { text, encoding, bom: true })
}

pub fn decode_text(bytes: &[u8]) -> Result<DecodedText, String> {
    // UTF-16 legitimately contains NUL bytes, so a BOM is checked before the
    // binary sniff.
    if let Some(rest) = bytes.strip_prefix(&BOM_UTF16LE) {
        return decode_utf16(rest, TextEncoding::Utf16le);
    }
    if let Some(rest) = bytes.strip_prefix(&BOM_UTF16BE) {
        return decode_utf16(rest, TextEncoding::Utf16be);
    }
    if bytes[..bytes.len().min(BINARY_SNIFF_LEN)].contains(&0) {
        return Err("BINARY_FILE".to_string());
    }
    let (body, bom) = match bytes.strip_prefix(&BOM_UTF8) {
        Some(rest) => (rest, true),
        None => (bytes, false),
    };
    match std::str::from_utf8(body) {
        Ok(text) => Ok(DecodedText { text: text.to_string(), encoding: TextEncoding::Utf8, bom }),
        // A BOM promises UTF-8; invalid bytes after it are not Windows-1252.
        Err(_) if bom => Err("INVALID_UTF8".to_string()),
        Err(_) => Ok(DecodedText {
            text: WINDOWS_1252.decode_without_bom_handling(bytes).0.into_owned(),
            encoding: TextEncoding::Windows1252,
            bom: false,
        }),
    }
}

pub fn encode_text(text: &str, encoding: TextEncoding, bom: bool) -> Result<Vec<u8>, String> {
    match encoding {
        TextEncoding::Utf8 => {
            let mut out = Vec::with_capacity(text.len() + BOM_UTF8.len());
            if bom {
                out.extend_from_slice(&BOM_UTF8);
            }
            out.extend_from_slice(text.as_bytes());
            Ok(out)
        }
        TextEncoding::Utf16le | TextEncoding::Utf16be => {
            let little = encoding == TextEncoding::Utf16le;
            let mut out = Vec::with_capacity(text.len() * 2 + 2);
            if bom {
                out.extend_from_slice(if little { &BOM_UTF16LE } else { &BOM_UTF16BE });
            }
            for unit in text.encode_utf16() {
                out.extend_from_slice(&if little { unit.to_le_bytes() } else { unit.to_be_bytes() });
            }
            Ok(out)
        }
        TextEncoding::Windows1252 => {
            let mut encoder = WINDOWS_1252.new_encoder();
            let cap = encoder
                .max_buffer_length_from_utf8_without_replacement(text.len())
                .ok_or_else(|| "FILE_TOO_LARGE".to_string())?;
            let mut out = Vec::with_capacity(cap);
            let (result, _read) =
                encoder.encode_from_utf8_to_vec_without_replacement(text, &mut out, true);
            match result {
                encoding_rs::EncoderResult::InputEmpty => Ok(out),
                encoding_rs::EncoderResult::Unmappable(_) => Err("UNMAPPABLE_CHARACTER".to_string()),
                // `out` was sized for the worst case, so it cannot fill up.
                encoding_rs::EncoderResult::OutputFull => Err("ENCODE_FAILED".to_string()),
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn roundtrip(bytes: &[u8]) -> DecodedText {
        let d = decode_text(bytes).unwrap();
        assert_eq!(encode_text(&d.text, d.encoding, d.bom).unwrap(), bytes);
        d
    }

    #[test]
    fn utf8_plain_roundtrip() {
        let d = roundtrip(b"a = 1\r\nb = 2\r\n");
        assert_eq!(d.encoding, TextEncoding::Utf8);
        assert!(!d.bom);
        assert_eq!(d.text, "a = 1\r\nb = 2\r\n");
    }

    #[test]
    fn utf8_bom_roundtrip() {
        let mut bytes = vec![0xEF, 0xBB, 0xBF];
        bytes.extend_from_slice(b"ciao");
        let d = roundtrip(&bytes);
        assert_eq!(d.encoding, TextEncoding::Utf8);
        assert!(d.bom);
        assert_eq!(d.text, "ciao");
    }

    #[test]
    fn utf16le_bom_roundtrip() {
        let mut bytes = vec![0xFF, 0xFE];
        for u in "è\n".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let d = roundtrip(&bytes);
        assert_eq!(d.encoding, TextEncoding::Utf16le);
        assert!(d.bom);
        assert_eq!(d.text, "è\n");
    }

    #[test]
    fn utf16be_bom_roundtrip() {
        let mut bytes = vec![0xFE, 0xFF];
        for u in "è\n".encode_utf16() {
            bytes.extend_from_slice(&u.to_be_bytes());
        }
        let d = roundtrip(&bytes);
        assert_eq!(d.encoding, TextEncoding::Utf16be);
        assert!(d.bom);
        assert_eq!(d.text, "è\n");
    }

    #[test]
    fn windows1252_fallback() {
        let d = roundtrip(b"caff\xe8 \x80");
        assert_eq!(d.encoding, TextEncoding::Windows1252);
        assert!(!d.bom);
        assert_eq!(d.text, "caffè €");
    }

    #[test]
    fn windows1252_undefined_bytes_roundtrip() {
        // 0x81 has no Windows-1252 character but must still survive a save.
        let d = roundtrip(b"a\x81b\x9d \xe8");
        assert_eq!(d.encoding, TextEncoding::Windows1252);
    }

    #[test]
    fn malformed_utf16_rejected_not_repaired() {
        assert_eq!(decode_text(&[0xFF, 0xFE, 0x00, 0xD8]).unwrap_err(), "INVALID_UTF16");
        assert_eq!(decode_text(&[0xFF, 0xFE, 0x41]).unwrap_err(), "INVALID_UTF16");
    }

    #[test]
    fn binary_rejected() {
        assert_eq!(decode_text(b"PK\x03\x04\x00\x00").unwrap_err(), "BINARY_FILE");
    }

    #[test]
    fn unmappable_in_1252() {
        assert_eq!(
            encode_text("emoji 😀", TextEncoding::Windows1252, false).unwrap_err(),
            "UNMAPPABLE_CHARACTER"
        );
    }

    #[test]
    fn trailing_newline_absent_preserved() {
        let d = roundtrip(b"x");
        assert_eq!(d.text, "x");
    }

    #[test]
    fn serializes_encoding_names() {
        let names: Vec<String> = [
            TextEncoding::Utf8,
            TextEncoding::Utf16le,
            TextEncoding::Utf16be,
            TextEncoding::Windows1252,
        ]
        .iter()
        .map(|e| serde_json::to_string(e).unwrap())
        .collect();
        assert_eq!(
            names,
            ["\"utf-8\"", "\"utf-16le\"", "\"utf-16be\"", "\"windows-1252\""]
        );
    }
}
