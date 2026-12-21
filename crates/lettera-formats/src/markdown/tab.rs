//! Tabs in Markdown: `src/lib/tab-characters.ts` (`protectTabs`, `restoreTabs`).
//!
//! HTML turns a tab into a space where it collapses whitespace, and turndown does the same.
//! Before turndown the tabs become placeholders it leaves alone; afterwards, they come back as a
//! tab between two words, or as `&#9;` where Markdown would read them as indentation.

use super::js;
use super::tree::{Id, Tag, Tree};

/// A tab in running text. U+FDD0 and U+FDD1 are noncharacters: no document has them.
const TAB_TEXT: char = '\u{FDD0}';
/// A tab inside inline code, where `&#9;` would show as is.
const TAB_CODE: char = '\u{FDD1}';
/// A tab in a list item, where marked turns a tab into spaces.
const TAB_LIST: char = '\u{FDD2}';

/// `protectTabs` (`tab-characters.ts:150`).
pub(super) fn protect(tree: &mut Tree, root: Id) {
    let texts: Vec<Id> = tree
        .descendants(root)
        .into_iter()
        .filter(|&d| tree.is_text(d) && tree.data(d).contains('\t'))
        .collect();
    for t in texts {
        let parent = tree.parent(t);
        // `insidePre`
        if tree.closest(parent, Tag::Pre).is_some() {
            continue;
        }
        let placeholder = if tree.closest(parent, Tag::Code).is_some() {
            TAB_CODE
        } else if tree.closest(parent, Tag::Li).is_some() {
            TAB_LIST
        } else {
            TAB_TEXT
        };
        let new = tree.data(t).replace('\t', &placeholder.to_string());
        tree.set_data(t, new);
    }
}

/// `restoreTabs` (`tab-characters.ts:170`).
pub(super) fn restore(markdown: &str) -> String {
    if !markdown.contains([TAB_TEXT, TAB_CODE, TAB_LIST]) {
        return markdown.to_owned();
    }
    let chars: Vec<char> = markdown.chars().collect();
    let mut out = String::with_capacity(markdown.len());
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            TAB_TEXT => {
                let start = i;
                while i < chars.len() && chars[i] == TAB_TEXT {
                    i += 1;
                }
                let before = start.checked_sub(1).map(|p| chars[p]);
                let after = chars.get(i).copied();
                let between_words = before.is_some_and(|c| !js::is_space(c))
                    && after.is_some_and(|c| !js::is_space(c));
                for _ in start..i {
                    if between_words {
                        out.push('\t');
                    } else {
                        out.push_str("&#9;");
                    }
                }
            }
            TAB_CODE => {
                out.push('\t');
                i += 1;
            }
            TAB_LIST => {
                out.push_str("&#9;");
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_between_two_words_stays_a_tab() {
        assert_eq!(restore("a\u{FDD0}b"), "a\tb");
        assert_eq!(restore("a \u{FDD0}b"), "a &#9;b");
        assert_eq!(restore("\u{FDD0}\u{FDD0}b"), "&#9;&#9;b");
    }
}
