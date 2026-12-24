//! What the keyboard and the menus can ask to an editor.

#![allow(missing_docs)]

use gpui::{App, KeyBinding, actions};

actions!(
    lettera_editor,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        DeleteToLineStart,
        Enter,
        LineBreak,
        LeaveBlock,
        Tab,
        BackTab,
        Left,
        Right,
        Up,
        Down,
        WordLeft,
        WordRight,
        LineStart,
        LineEnd,
        DocumentStart,
        DocumentEnd,
        SelectLeft,
        SelectRight,
        SelectUp,
        SelectDown,
        SelectWordLeft,
        SelectWordRight,
        SelectLineStart,
        SelectLineEnd,
        SelectDocumentStart,
        SelectDocumentEnd,
        SelectAll,
        Copy,
        Cut,
        Paste,
        PasteText,
        Undo,
        Redo,
        Bold,
        Italic,
        Underline
    ]
);

/// Binds the usual keys of the system. Whoever wants others can bind the actions as they like.
pub fn bind_keys(cx: &mut App) {
    let context = Some("LetteraEditor");
    macro_rules! bind {
        ($($keys:literal => $action:ident),* $(,)?) => {
            cx.bind_keys([$(KeyBinding::new($keys, $action, context)),*]);
        };
    }
    bind! {
    "backspace" => Backspace, "shift-backspace" => Backspace, "delete" => Delete,
    "enter" => Enter, "shift-enter" => LineBreak, "tab" => Tab, "shift-tab" => BackTab,
    "left" => Left, "right" => Right, "up" => Up, "down" => Down,
    "shift-left" => SelectLeft, "shift-right" => SelectRight,
    "shift-up" => SelectUp, "shift-down" => SelectDown,
    "home" => LineStart, "end" => LineEnd,
    "shift-home" => SelectLineStart, "shift-end" => SelectLineEnd,
    }
    #[cfg(target_os = "macos")]
    bind! {
        "cmd-enter" => LeaveBlock, "cmd-a" => SelectAll, "cmd-c" => Copy, "cmd-x" => Cut, "cmd-v" => Paste, "cmd-shift-v" => PasteText, "cmd-z" => Undo, "cmd-shift-z" => Redo, "cmd-b" => Bold, "cmd-i" => Italic, "cmd-u" => Underline,
    }
    #[cfg(not(target_os = "macos"))]
    bind! {
        "ctrl-enter" => LeaveBlock, "ctrl-a" => SelectAll, "ctrl-c" => Copy, "ctrl-x" => Cut, "ctrl-v" => Paste, "ctrl-shift-v" => PasteText, "ctrl-z" => Undo, "ctrl-shift-z" => Redo, "ctrl-b" => Bold, "ctrl-i" => Italic, "ctrl-u" => Underline,
    }
    #[cfg(target_os = "macos")]
    bind! {
        "alt-backspace" => DeleteWordLeft, "alt-delete" => DeleteWordRight,
        "cmd-backspace" => DeleteToLineStart,
        "alt-left" => WordLeft, "alt-right" => WordRight,
        "alt-shift-left" => SelectWordLeft, "alt-shift-right" => SelectWordRight,
        "cmd-left" => LineStart, "cmd-right" => LineEnd,
        "cmd-shift-left" => SelectLineStart, "cmd-shift-right" => SelectLineEnd,
        "cmd-up" => DocumentStart, "cmd-down" => DocumentEnd,
        "cmd-shift-up" => SelectDocumentStart, "cmd-shift-down" => SelectDocumentEnd,
        // The keys of Emacs, that every text of macOS has.
        "ctrl-a" => LineStart, "ctrl-e" => LineEnd, "ctrl-b" => Left, "ctrl-f" => Right,
        "ctrl-p" => Up, "ctrl-n" => Down, "ctrl-h" => Backspace, "ctrl-d" => Delete,
    }
    #[cfg(not(target_os = "macos"))]
    bind! {
        "ctrl-backspace" => DeleteWordLeft, "ctrl-delete" => DeleteWordRight,
        "ctrl-left" => WordLeft, "ctrl-right" => WordRight,
        "ctrl-shift-left" => SelectWordLeft, "ctrl-shift-right" => SelectWordRight,
        "ctrl-home" => DocumentStart, "ctrl-end" => DocumentEnd,
        "ctrl-shift-home" => SelectDocumentStart, "ctrl-shift-end" => SelectDocumentEnd,
        "ctrl-y" => Redo,
    }
}
