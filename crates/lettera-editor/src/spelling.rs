//! The words that are wrong: who has the dictionary says which, the editor shows them.

use std::ops::Range;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

type Check = dyn Fn(&str) -> Vec<Range<usize>>;

/// Finds the wrong words of a text: their bytes, in order. Its answers never change: when a word is
/// taught, or the language is another one, it takes a new one.
#[derive(Clone)]
pub struct Spelling {
    id: u64,
    check: Rc<Check>,
}

impl Spelling {
    /// Asks this for each paragraph.
    pub fn new(check: impl Fn(&str) -> Vec<Range<usize>> + 'static) -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        let id = LAST.fetch_add(1, Ordering::Relaxed);
        Self {
            id,
            check: Rc::new(check),
        }
    }

    pub(crate) fn id(&self) -> u64 {
        self.id
    }

    pub(crate) fn check(&self, text: &str) -> Vec<Range<usize>> {
        (self.check)(text)
    }
}

impl PartialEq for Spelling {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl std::fmt::Debug for Spelling {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.debug_tuple("Spelling").field(&self.id).finish()
    }
}
