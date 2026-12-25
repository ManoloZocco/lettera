//! The texts with a format on the clipboard of Windows and Linux, where GPUI has only plain text.
//!
//! The clipboard takes one program at a time: what is copied goes there as HTML with its words, and
//! the piece of the document, that GPUI would have put beside the text, is kept here.

use std::cell::{Cell, RefCell};

use arboard::Clipboard;

use crate::clipboard::Rich;

/// What this program copied last.
struct Copied {
    html: String,
    metadata: String,
}

thread_local! {
    // On Linux who copies has to be there to answer, so it stays open.
    static CLIPBOARD: RefCell<Option<Clipboard>> = const { RefCell::new(None) };
    static COPIED: RefCell<Option<Copied>> = const { RefCell::new(None) };
    static INSTALLED: Cell<bool> = const { Cell::new(false) };
}

/// Turns on the texts with a format on the clipboard. To be called once, on the main thread. Without
/// it, as in the tests, only the clipboard of GPUI is used.
pub fn install() {
    INSTALLED.set(true);
}

fn with_clipboard<R>(f: impl FnOnce(&mut Clipboard) -> Option<R>) -> Option<R> {
    CLIPBOARD.with_borrow_mut(|clipboard| {
        if clipboard.is_none() {
            *clipboard = Clipboard::new().ok();
        }
        f(clipboard.as_mut()?)
    })
}

/// Copies a text with its format, and keeps the piece of the document that it comes from. False if
/// it could not be done, and GPUI has to copy.
pub(crate) fn copy(rich: &Rich, metadata: &str) -> bool {
    // Words alone would be missing for who only takes those.
    let Some(html) = rich.html.as_ref().filter(|_| !rich.text.trim().is_empty()) else {
        return false;
    };
    if !INSTALLED.get() {
        return false;
    }
    let done = with_clipboard(|board| board.set().html(html, Some(&rich.text)).ok());
    COPIED.set(done.map(|()| Copied {
        html: html.clone(),
        metadata: metadata.to_owned(),
    }));
    done.is_some()
}

/// The HTML on the clipboard and, if it is what was copied from here, the piece of the document.
pub(crate) fn paste() -> Option<(String, Option<String>)> {
    if !INSTALLED.get() {
        return None;
    }
    let html = with_clipboard(|board| board.get().html().ok())?;
    if html.trim().is_empty() {
        return None;
    }
    let ours = COPIED.with_borrow(|copied| {
        let copied = copied.as_ref()?;
        (html.trim() == copied.html.trim()).then(|| copied.metadata.clone())
    });
    Some((html, ours))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// On the real clipboard of the system: it wants a session with a screen.
    #[test]
    fn a_text_goes_out_with_its_format_and_comes_back() {
        install();
        let rich = Rich {
            text: "perché no".into(),
            html: Some("<p>perché <strong>no</strong></p>".into()),
            rtf: None,
        };
        assert!(copy(&rich, "un pezzo"));
        // Another program has the words and the format.
        let mut other = Clipboard::new().unwrap();
        assert_eq!(other.get_text().unwrap(), rich.text);
        assert!(other.get().html().unwrap().contains("<strong>no</strong>"));
        assert_eq!(paste().unwrap().1.as_deref(), Some("un pezzo"));
        // The same words from elsewhere are not ours.
        other
            .set()
            .html("<i>perché no</i>", Some("perché no"))
            .unwrap();
        let (html, ours) = paste().unwrap();
        assert!(
            html.contains("<i>perché no</i>") && ours.is_none(),
            "{html}"
        );
        other.set_text("solo parole").unwrap();
        assert_eq!(paste(), None);
    }
}
