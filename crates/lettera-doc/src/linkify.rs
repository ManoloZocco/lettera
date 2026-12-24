//! Finds the addresses in a text: `https://a.it/b`, `a.it`, `me@a.it`. A port to Rust of linkifyjs.

use std::collections::HashSet;
use std::ops::Range;

use crate::tlds_generated::TLDS;

/// An address in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// Where it is, in bytes.
    pub range: Range<usize>,
    /// Where it leads.
    pub href: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// Letters and digits, that can be a part of a domain.
    Word,
    Digits,
    Tld,
    /// `mailto`, `file`.
    Scheme,
    /// `http` and the like, that want `//`.
    SlashScheme,
    Localhost,
    /// A sign that has a meaning in an address.
    Sign(char),
    /// Any other sign.
    Other,
    /// Spaces, and what never is in an address.
    Space,
}

#[derive(Debug)]
struct Token {
    kind: Kind,
    range: Range<usize>,
}

const BRACKETS: [(char, char); 8] = [
    ('{', '}'),
    ('[', ']'),
    ('(', ')'),
    ('<', '>'),
    ('（', '）'),
    ('「', '」'),
    ('『', '』'),
    ('＜', '＞'),
];

fn is_emoji(c: char) -> bool {
    matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}')
}

fn tokens(text: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, first)) = chars.next() {
        let ascii = first.is_ascii_alphabetic();
        let letter = |c: char| c.is_alphabetic() && !c.is_ascii();
        let kind = if ascii || letter(first) || first.is_ascii_digit() {
            // Latin letters and the others do not stay together.
            let mut latin = ascii.then_some(true).or(letter(first).then_some(false));
            while let Some(&(_, c)) = chars.peek() {
                let same = if c.is_ascii_alphabetic() {
                    *latin.get_or_insert(true)
                } else if letter(c) {
                    !*latin.get_or_insert(false)
                } else {
                    c.is_ascii_digit()
                };
                if !same {
                    break;
                }
                chars.next();
            }
            let end = chars.peek().map_or(text.len(), |&(i, _)| i);
            word_kind(&text[start..end])
        } else if first.is_whitespace() || matches!(first, '\u{fffc}' | '\u{feff}' | '・') {
            Kind::Space
        } else if is_emoji(first) {
            Kind::Word
        } else if is_in_query(first) || ends_query(first) {
            Kind::Sign(first)
        } else {
            Kind::Other
        };
        let end = chars.peek().map_or(text.len(), |&(i, _)| i);
        tokens.push(Token {
            kind,
            range: start..end,
        });
    }
    tokens
}

fn word_kind(word: &str) -> Kind {
    if word.bytes().all(|b| b.is_ascii_digit()) {
        return Kind::Digits;
    }
    let word = word.to_ascii_lowercase();
    match word.as_str() {
        "mailto" | "file" => Kind::Scheme,
        "http" | "https" | "ftp" | "ftps" => Kind::SlashScheme,
        "localhost" => Kind::Localhost,
        word if TLDS.binary_search(&word).is_ok() => Kind::Tld,
        _ => Kind::Word,
    }
}

/// The signs that an address can end with.
fn ends_query(c: char) -> bool {
    matches!(
        c,
        '&' | '*' | '@' | '\\' | '`' | '^' | '$' | '=' | '-' | '|' | '+' | '#' | '/' | '~' | '_'
    )
}

/// The signs that can be in an address, but not at its end.
fn is_in_query(c: char) -> bool {
    matches!(c, '\'' | ':' | ',' | '.' | '!' | '%' | '?' | '"' | ';')
        || BRACKETS
            .iter()
            .any(|&(open, close)| c == open || c == close)
}

/// The signs that can be in the name of an email address.
fn in_name(c: char) -> bool {
    c != '@' && ends_query(c) || matches!(c, '\'' | '{' | '}' | '%' | '?')
}

/// How much of an address there is so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum State {
    Name,
    NameDot,
    NameAt,
    MailDomain,
    MailDot,
    MailHyphen,
    Mail,
    Domain,
    DomainHyphen,
    DomainDot,
    /// `a.it`
    Site,
    SiteColon,
    SitePort,
    Scheme,
    SchemeColon,
    SlashScheme,
    SlashSchemeColon,
    SlashSchemeSlash,
    Prefix,
    /// After the domain, where almost everything is good.
    Path,
    /// After signs that are part of the address only if something follows.
    PathSigns,
    /// After an open bracket, with its index in [`BRACKETS`].
    Open(usize),
    OpenText(usize),
    OpenSigns(usize),
}

impl State {
    fn is_address(self) -> bool {
        matches!(
            self,
            State::Mail | State::Site | State::SitePort | State::Path | State::OpenText(_)
        )
    }

    fn start(kind: Kind) -> Option<State> {
        Some(match kind {
            Kind::Word | Kind::Digits | Kind::Tld => State::Domain,
            Kind::Scheme => State::Scheme,
            Kind::SlashScheme => State::SlashScheme,
            Kind::Localhost => State::Site,
            Kind::Sign('~') => State::Name,
            _ => return None,
        })
    }

    fn next(self, kind: Kind) -> Option<State> {
        let sign = match kind {
            Kind::Space => return None,
            Kind::Sign(c) => Some(c),
            _ => None,
        };
        let word = sign.is_none() && kind != Kind::Other;
        let named = kind == Kind::Other || sign.is_some_and(in_name);
        let ends = word || kind == Kind::Other || sign.is_some_and(ends_query);
        let name = named.then_some(State::Name);
        Some(match (self, sign) {
            (State::Name, Some('@')) => State::NameAt,
            (State::Name, Some('.')) => State::NameDot,
            (State::Name | State::NameDot, _) if word => State::Name,
            (State::Name | State::NameDot, _) => return name,
            (State::NameAt, _) if kind == Kind::Localhost => State::Mail,
            (State::NameAt | State::MailHyphen, _) if word => State::MailDomain,
            (State::MailDot, _) if kind == Kind::Tld => State::Mail,
            (State::MailDot | State::MailDomain | State::Mail, _) if word => State::MailDomain,
            (State::MailDomain | State::Mail, Some('.')) => State::MailDot,
            (State::MailDomain | State::Mail | State::MailHyphen, Some('-')) => State::MailHyphen,

            (State::DomainDot, _) if kind == Kind::Tld => State::Site,
            (
                State::Domain
                | State::DomainHyphen
                | State::DomainDot
                | State::Site
                | State::Scheme
                | State::SlashScheme,
                _,
            ) if word => State::Domain,
            (State::Domain | State::Site | State::Scheme | State::SlashScheme, Some('.')) => {
                State::DomainDot
            }
            (
                State::Domain
                | State::DomainHyphen
                | State::Site
                | State::Scheme
                | State::SlashScheme,
                Some('-'),
            ) => State::DomainHyphen,
            (
                State::Domain
                | State::DomainHyphen
                | State::Site
                | State::Scheme
                | State::SlashScheme,
                Some('@'),
            ) => State::NameAt,
            (State::DomainHyphen, Some('.')) => State::NameDot,
            (State::Site | State::SitePort, Some('/' | '#')) => State::Path,
            (State::Site | State::SitePort, Some('?')) => State::PathSigns,
            (State::Site, Some(':')) => State::SiteColon,
            (State::SiteColon, _) if kind == Kind::Digits => State::SitePort,
            (State::Domain | State::DomainHyphen | State::DomainDot | State::Site, _) => {
                return name;
            }

            (State::Scheme, Some(':')) => State::SchemeColon,
            (State::SchemeColon, _) if word || matches!(sign, Some('/' | '?')) => State::Path,
            (State::SlashScheme, Some(':')) => State::SlashSchemeColon,
            (State::SlashSchemeColon, Some('/')) => State::SlashSchemeSlash,
            (State::SlashSchemeSlash, Some('/')) => State::Prefix,
            (State::Prefix, _) if ends || sign == Some('%') => State::Path,

            (State::Path | State::PathSigns, _) if ends => State::Path,
            (State::Path | State::PathSigns, Some(c)) => {
                let open = BRACKETS.iter().position(|b| b.0 == c);
                open.map_or(State::PathSigns, State::Open)
            }
            (State::Open(b) | State::OpenText(b) | State::OpenSigns(b), Some(c))
                if c == BRACKETS[b].1 =>
            {
                State::Path
            }
            (State::Open(b) | State::OpenText(b) | State::OpenSigns(b), _) => {
                if ends {
                    State::OpenText(b)
                } else {
                    State::OpenSigns(b)
                }
            }
            _ => return None,
        })
    }
}

/// The addresses in a text.
pub fn find_addresses(text: &str) -> Vec<Address> {
    let tokens = tokens(text);
    let mut found = Vec::new();
    // From here no address comes out: without this, a long `a.a.a.a` would take too much time.
    let mut dead = HashSet::new();
    let mut start = 0;
    while start < tokens.len() {
        let mut state = State::start(tokens[start].kind);
        let mut end = start;
        let mut last = None;
        let mut since = Vec::new();
        while let Some(current) = state {
            end += 1;
            if current.is_address() {
                last = Some((current, end));
                since.clear();
            } else {
                if dead.contains(&(current, end)) {
                    break;
                }
                since.push((current, end));
            }
            state = tokens.get(end).and_then(|t| current.next(t.kind));
        }
        dead.extend(since);
        let Some((state, end)) = last else {
            start += 1;
            continue;
        };
        let range = tokens[start].range.start..tokens[end - 1].range.end;
        let address = &text[range.clone()];
        let has_protocol = end - start >= 2
            && tokens[start].kind != Kind::Localhost
            && tokens[start + 1].kind == Kind::Sign(':');
        let href = if state == State::Mail {
            format!("mailto:{address}")
        } else if has_protocol {
            address.to_owned()
        } else {
            format!("http://{address}")
        };
        found.push(Address { range, href });
        start = end;
    }
    found
}

/// The address that a whole word is, also between brackets. Not those that are likely something
/// else: numbers with dots, and names without a dot.
pub(crate) fn address_of_word(word: &str) -> Option<Address> {
    let mut found = find_addresses(word);
    let address = found.pop().filter(|_| found.is_empty())?;
    let around = (&word[..address.range.start], &word[address.range.end..]);
    let whole = matches!(around, ("", "") | ("(", ")") | ("[", "]"));
    (whole && is_likely(&word[address.range.clone()])).then_some(address)
}

/// Is it an address also for who wrote it?
pub(crate) fn is_likely(address: &str) -> bool {
    let scheme = address.split_once(':').filter(|(scheme, _)| {
        let mut chars = scheme.chars();
        chars.next().is_some_and(|c| c.is_ascii_alphabetic())
            && chars.all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    });
    if scheme.is_some_and(|(_, rest)| rest.starts_with("//") || !address.contains('@')) {
        return true;
    }
    let host = address.rsplit('@').next().unwrap_or(address);
    let host = host.split(['/', '?', '#', ':']).next().unwrap_or(host);
    let numbers: Vec<&str> = host.split('.').collect();
    let is_number = |n: &&str| (1..=3).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit());
    let is_ip = numbers.len() == 4 && numbers.iter().all(is_number);
    host.contains('.') && !is_ip
}
