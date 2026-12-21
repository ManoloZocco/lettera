//! The instruction of a Word field (`HYPERLINK "https://..." \l "part"`): only the hyperlink is read.

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Switch(char),
}

/// Splits an instruction into quoted strings (with `\"` and `\\` inside), switches (`\l`), and words.
fn tokenize(instr: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut chars = instr.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '"' {
            chars.next();
            let mut word = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some(escaped @ ('"' | '\\')) => word.push(escaped),
                        Some(other) => {
                            word.push('\\');
                            word.push(other);
                        }
                        None => break,
                    },
                    c => word.push(c),
                }
            }
            out.push(Token::Word(word));
        } else if c == '\\' {
            chars.next();
            if let Some(switch) = chars.next() {
                out.push(Token::Switch(switch.to_ascii_lowercase()));
            }
        } else {
            let mut word = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_whitespace() {
                    break;
                }
                word.push(c);
                chars.next();
            }
            out.push(Token::Word(word));
        }
    }
    out
}

/// The switches of HYPERLINK that take an argument.
fn takes_argument(switch: char) -> bool {
    matches!(switch, 'l' | 'o' | 't')
}

/// The address that a HYPERLINK field points to: the URL, with `#part` after it if the field has a
/// part (`\l`). `None` if the instruction is not a hyperlink, or has only the part: that is a bookmark
/// of the document, which has none here.
pub(crate) fn hyperlink_target(instr: &str) -> Option<String> {
    let mut tokens = tokenize(instr).into_iter().peekable();
    match tokens.next() {
        Some(Token::Word(w)) if w.eq_ignore_ascii_case("HYPERLINK") => {}
        _ => return None,
    }
    let mut url: Option<String> = None;
    let mut part: Option<String> = None;
    while let Some(token) = tokens.next() {
        match token {
            Token::Word(w) => {
                if url.is_none() && !w.trim().is_empty() {
                    url = Some(w.trim().to_owned());
                }
            }
            Token::Switch(s) => {
                // The argument of a switch is the next token only if it is a word: a switch that
                // follows means there was none.
                let arg = if takes_argument(s) && matches!(tokens.peek(), Some(Token::Word(_))) {
                    match tokens.next() {
                        Some(Token::Word(w)) => Some(w),
                        _ => None,
                    }
                } else {
                    None
                };
                if s == 'l' {
                    if let Some(a) = arg.filter(|a| !a.trim().is_empty()) {
                        part = Some(a.trim().to_owned());
                    }
                }
            }
        }
    }
    let url = url?;
    Some(match part {
        Some(part) => format!("{url}#{part}"),
        None => url,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quoted_address() {
        assert_eq!(hyperlink_target(r#" HYPERLINK "https://e.com/a b" "#).as_deref(), Some("https://e.com/a b"));
    }

    #[test]
    fn the_word_is_case_insensitive_and_the_address_may_be_bare() {
        assert_eq!(hyperlink_target("hyperlink https://e.com/x ").as_deref(), Some("https://e.com/x"));
    }

    #[test]
    fn a_part_follows_the_address_and_alone_is_not_a_link() {
        assert_eq!(hyperlink_target(r#"HYPERLINK \l "sec2""#), None);
        assert_eq!(
            hyperlink_target(r#"HYPERLINK "https://e.com/p" \l "frag""#).as_deref(),
            Some("https://e.com/p#frag")
        );
    }

    #[test]
    fn the_argument_of_another_switch_is_not_the_address() {
        assert_eq!(
            hyperlink_target(r#"HYPERLINK \o "tooltip text" "https://e.com""#).as_deref(),
            Some("https://e.com")
        );
        assert_eq!(
            hyperlink_target(r#"HYPERLINK "https://e.com/p" \o \l "frag""#).as_deref(),
            Some("https://e.com/p#frag")
        );
    }

    #[test]
    fn quotes_inside_the_address_are_unescaped() {
        assert_eq!(
            hyperlink_target(r#"HYPERLINK "https://e.com/\"q\"""#).as_deref(),
            Some(r#"https://e.com/"q""#)
        );
    }

    #[test]
    fn other_fields_are_not_links() {
        assert_eq!(hyperlink_target("PAGEREF _Toc123 \\h"), None);
        assert_eq!(hyperlink_target("HYPERLINK"), None);
        assert_eq!(hyperlink_target(""), None);
    }
}
