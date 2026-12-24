//! Which links the editor accepts (`@tiptap/extension-link` with its default protocols): the same
//! test guards a link that is read from HTML and one that is written.

/// `/[\u0000-\u0020\u00A0\u1680\u180E\u2000-\u2029\u205F\u3000]/`: what DOMPurify and TipTap take out of an
/// address before they look at its scheme, because browsers ignore some of it.
pub(crate) fn is_ignored_space(c: char) -> bool {
    matches!(c, '\u{0}'..='\u{20}' | '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'..='\u{2029}' | '\u{205f}' | '\u{3000}')
}

/// If an address can be that of a link: `javascript:` cannot. It is `isAllowedUri` of TipTap: an empty address, or one that matches
/// `/^(?:(?:http|https|ftp|ftps|mailto|tel|callto|sms|cid|xmpp):|[^a-z]|[a-z0-9+.\-]+(?:[^a-z+.\-:]|$))/i`.
/// DOMPurify has a test of its own (`html/purify.rs`), with other protocols and no digits.
pub fn is_allowed_uri(uri: &str) -> bool {
    const PROTOCOLS: [&str; 10] = ["http", "https", "ftp", "ftps", "mailto", "tel", "callto", "sms", "cid", "xmpp"];
    if uri.is_empty() {
        return true;
    }
    let address: String = uri.chars().filter(|&c| !is_ignored_space(c)).map(|c| c.to_ascii_lowercase()).collect();
    if PROTOCOLS.iter().any(|p| address.strip_prefix(p).is_some_and(|rest| rest.starts_with(':'))) {
        return true;
    }
    let Some(first) = address.chars().next() else { return false };
    if !first.is_ascii_lowercase() {
        return true;
    }
    // After one or more characters of `[a-z0-9+.\-]`, one that is not in `[a-z+.\-:]` (a digit is in
    // the first class and not in the second) or the end.
    let next = address[1..].chars().find(|&c| !(c.is_ascii_lowercase() || matches!(c, '+' | '.' | '-')));
    next != Some(':')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allowed_uris() {
        for uri in ["", "https://example.org", "#ancora", "a/b.html", "/relative", "pagina", "a1:b", "MAILTO:x", "è:x"] {
            assert!(is_allowed_uri(uri), "{uri}");
        }
        for uri in ["javascript:alert(1)", "j a v a script:x", "java\u{a0}script:x", " ", "a.b:c", "data:x"] {
            assert!(!is_allowed_uri(uri), "{uri}");
        }
    }
}
