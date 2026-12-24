//! What a window of Lettera works on: the paths and the kinds of files, the vault, the
//! panes with their tabs, the preview beside its source. It is the port of `src/lib/{path-utils,document-formats,code-languages,
//! file-icons,vault,vault-sync,vault-selectors,scroll-sync,main-view,
//! markdown-preview}.ts` and of the panes in `src/stores/app-store.ts`, with the same results.
//!
//! No I/O: whether a file exists, or what is in it, comes from who calls.

pub mod files;
pub mod panes;
pub mod paths;
pub mod scroll;
pub mod vault;

/// What the main area of the window shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainView {
    Editor,
    Start,
    /// The configuration or the last session is still coming: a start screen would only flash.
    Nothing,
}

impl MainView {
    pub fn new(has_document: bool, restoring_session: bool, config_loaded: bool) -> Self {
        if has_document {
            MainView::Editor
        } else if restoring_session || !config_loaded {
            MainView::Nothing
        } else {
            MainView::Start
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_start_screen_waits_for_the_configuration_and_the_session() {
        assert_eq!(MainView::new(true, false, true), MainView::Editor);
        assert_eq!(MainView::new(false, false, true), MainView::Start);
        assert_eq!(MainView::new(false, false, false), MainView::Nothing);
        assert_eq!(MainView::new(false, true, true), MainView::Nothing);
    }
}
