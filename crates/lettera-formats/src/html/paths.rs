//! `resolveImagePaths` and `toLocalFileUrl` of the app (`src/lib/markdown.ts`,
//! `src/lib/local-file-url.ts`): the relative `src` of an image becomes a `localfile://` URL that the
//! web view can load, and the original is kept in `data-relative-src`.
//!
//! The regular expression of the original is `/<img(\s[^>]*?)src="([^"]+)"([^>]*?)>/g`; this is
//! the same search by hand, in time linear in the length of the text.

use crate::js::is_space;

/// `encodeURIComponent`.
pub(crate) fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// `toLocalFileUrl(absolutePath)`.
pub(crate) fn to_local_file_url(absolute_path: &str) -> String {
    let encoded = encode_uri_component(absolute_path).replace("%2F", "/");
    let bytes = absolute_path.as_bytes();
    // `/^[A-Za-z]:\\/`: a Windows path.
    if bytes.len() >= 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\' {
        return format!("http://localfile.localhost/{encoded}");
    }
    let slash = if absolute_path.starts_with('/') { "" } else { "/" };
    format!("localfile://localhost{slash}{encoded}")
}

/// `pathInSrc(src)`: the path of the file in a relative `src`, without the entities of the HTML and the escapes of
/// the address. A `%` that is not an escape leaves them all as they are, like `decodeURIComponent` that throws.
fn path_in_src(src: &str) -> String {
    let path = src
        .replace("&nbsp;", "\u{a0}")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&amp;", "&");
    decode_uri_component(&path).unwrap_or(path)
}

/// `decodeURIComponent`, with `None` where it throws.
fn decode_uri_component(s: &str) -> Option<String> {
    let digit = |b: Option<&u8>| b.and_then(|b| char::from(*b).to_digit(16)).and_then(|d| u8::try_from(d).ok());
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        if b == b'%' {
            out.push(digit(bytes.get(i + 1))? * 16 + digit(bytes.get(i + 2))?);
            i += 3;
        } else {
            out.push(b);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The first of the sorted positions that is at or after `from`.
fn first_from(positions: &[usize], from: usize) -> Option<usize> {
    positions.get(positions.partition_point(|&p| p < from)).copied()
}

/// Resolves the relative `src` of the images against the folder of the document.
pub(crate) fn resolve_image_paths(html: &str, doc_dir: &str) -> String {
    let separator = if doc_dir.contains('/') { "/" } else { "\\" };
    // The places where a match can have its parts. A `src="` with something up to the next quote
    // is the only kind that can match, so only those are listed.
    let gt: Vec<usize> = html.match_indices('>').map(|(i, _)| i).collect();
    let quote: Vec<usize> = html.match_indices('"').map(|(i, _)| i).collect();
    let srcs: Vec<usize> = html
        .match_indices("src=\"")
        .map(|(i, _)| i)
        .filter(|&i| first_from(&quote, i + 5).is_some_and(|q| q > i + 5))
        .collect();

    let mut out = String::with_capacity(html.len());
    let mut copied = 0;
    let mut at = 0;
    while let Some(found) = html[at..].find("<img") {
        let start = at + found;
        at = start + 1;
        let after_name = start + 4;
        if !html[after_name..].chars().next().is_some_and(is_space) {
            continue;
        }
        // The first group starts with the space and goes on up to `src="`, with no `>` in it.
        let limit = first_from(&gt, after_name);
        let Some(p) = first_from(&srcs, after_name) else { break };
        if limit.is_some_and(|g| p >= g) {
            continue;
        }
        let Some(q) = first_from(&quote, p + 5) else { continue };
        // After the closing quote, up to the first `>`.
        let Some(h) = first_from(&gt, q + 1) else { break };
        let before = &html[after_name..p];
        let src = &html[p + 5..q];
        let after = &html[q + 1..h];
        out.push_str(&html[copied..start]);
        if ["https:", "http:", "data:", "blob:", "asset:", "localfile:"].iter().any(|p| src.starts_with(p)) {
            out.push_str(&html[start..=h]);
        } else {
            let mut absolute = String::from(doc_dir);
            for part in path_in_src(src).split('/') {
                absolute.push_str(separator);
                absolute.push_str(part);
            }
            let url = to_local_file_url(&absolute);
            out.push_str(&format!("<img{before}src=\"{url}\" data-relative-src=\"{src}\"{after}>"));
        }
        copied = h + 1;
        at = copied;
    }
    out.push_str(&html[copied..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_relative_image_gets_a_local_url() {
        assert_eq!(
            resolve_image_paths("<p><img src=\"img/a b.png\" alt=\"x\"></p>", "/Users/me/doc"),
            "<p><img src=\"localfile://localhost/Users/me/doc/img/a%20b.png\" data-relative-src=\"img/a b.png\" alt=\"x\"></p>"
        );
        for (src, address) in [
            ("Perch%C3%A9/a%20b.png", "Perch%C3%A9/a%20b.png"),
            ("Perché.png", "Perch%C3%A9.png"),
            ("sale&amp;pepe.png", "sale%26pepe.png"),
            ("100%.png", "100%25.png"),
            ("%C3.png", "%25C3.png"),
        ] {
            let html = resolve_image_paths(&format!("<img src=\"{src}\">"), "/d");
            assert_eq!(html, format!("<img src=\"localfile://localhost/d/{address}\" data-relative-src=\"{src}\">"));
        }
        assert_eq!(resolve_image_paths("<img src=\"https://x/y.png\">", "/d"), "<img src=\"https://x/y.png\">");
        assert_eq!(
            resolve_image_paths("<img src=\"a.png\">", "C:\\Users\\me"),
            "<img src=\"http://localfile.localhost/C%3A%5CUsers%5Cme%5Ca.png\" data-relative-src=\"a.png\">"
        );
    }
}
