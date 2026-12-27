//! What the keyboard and the menus can ask to an editor.

#![allow(missing_docs)]

use gpui::{Action, App, KeyBinding, actions};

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
        Underline,
        Strike,
        Code,
        Highlight,
        Superscript,
        Subscript,
        ClearFormatting,
        Paragraph,
        Heading1,
        Heading2,
        Heading3,
        BulletList,
        OrderedList,
        TaskList,
        Quote,
        CodeBlock,
        Callout,
        HorizontalRule,
        AlignLeft,
        AlignCenter,
        AlignRight,
        Justify,
        Duplicate,
        MoveBlockUp,
        MoveBlockDown
    ]
);

/// The types of callout, in the order of a menu.
pub const CALLOUT_TYPES: [&str; 8] = [
    "note",
    "info",
    "tip",
    "success",
    "important",
    "warning",
    "caution",
    "error",
];

/// Gives a type to the callout that the cursor is in, or makes one of that type.
#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = lettera_editor, no_json)]
pub struct CalloutOfType(pub &'static str);

/// What shift gives with 7, 8 and 9 on a keyboard, that has the name that XKB gives it.
fn above_7_8_9(layout: &str) -> [&'static str; 3] {
    const AS_AMERICAN: [&str; 3] = ["Brazil", "Canad", "Dvorak"];
    const WITH_A_SLASH: [&str; 14] = [
        "Italian",
        "German",
        "Spanish",
        "Portuguese",
        "Switzerland",
        "Danish",
        "Norwegian",
        "Swedish",
        "Finnish",
        "Icelandic",
        "Turkish",
        "Croatian",
        "Slovenian",
        "Austria",
    ];
    let is_one_of = |names: &[&str]| names.iter().any(|name| layout.contains(name));
    if is_one_of(&AS_AMERICAN) {
        ["&", "*", "("]
    } else if is_one_of(&WITH_A_SLASH) {
        ["/", "(", ")"]
    } else if is_one_of(&["French", "Belgian"]) {
        // There the numbers are above.
        ["7", "8", "9"]
    } else {
        ["&", "*", "("]
    }
}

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
        "cmd-shift-s" => Strike, "cmd-e" => Code, "cmd-shift-h" => Highlight, "cmd-alt-0" => Paragraph, "cmd-alt-1" => Heading1, "cmd-alt-2" => Heading2, "cmd-alt-3" => Heading3, "cmd-shift-7" => OrderedList, "cmd-shift-8" => BulletList, "cmd-shift-9" => TaskList, "cmd-shift-b" => Quote, "cmd-alt-c" => CodeBlock, "cmd-shift-c" => Callout, "cmd-shift-l" => AlignLeft, "cmd-shift-e" => AlignCenter, "cmd-shift-r" => AlignRight, "cmd-shift-j" => Justify, "cmd-shift-d" => Duplicate, "cmd-alt-up" => MoveBlockUp, "cmd-alt-down" => MoveBlockDown,
    }
    #[cfg(not(target_os = "macos"))]
    bind! {
        "ctrl-enter" => LeaveBlock, "ctrl-a" => SelectAll, "ctrl-c" => Copy, "ctrl-x" => Cut, "ctrl-v" => Paste, "ctrl-shift-v" => PasteText, "ctrl-z" => Undo, "ctrl-shift-z" => Redo, "ctrl-b" => Bold, "ctrl-i" => Italic, "ctrl-u" => Underline,
        "ctrl-shift-s" => Strike, "ctrl-e" => Code, "ctrl-shift-h" => Highlight, "ctrl-alt-0" => Paragraph, "ctrl-alt-1" => Heading1, "ctrl-alt-2" => Heading2, "ctrl-alt-3" => Heading3, "ctrl-shift-7" => OrderedList, "ctrl-shift-8" => BulletList, "ctrl-shift-9" => TaskList, "ctrl-shift-b" => Quote, "ctrl-alt-c" => CodeBlock, "ctrl-shift-c" => Callout, "ctrl-shift-l" => AlignLeft, "ctrl-shift-e" => AlignCenter, "ctrl-shift-r" => AlignRight, "ctrl-shift-j" => Justify, "ctrl-shift-d" => Duplicate, "ctrl-alt-up" => MoveBlockUp, "ctrl-alt-down" => MoveBlockDown,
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
    // With shift, a system gives the sign that is on the key: where it is depends on the keyboard.
    // GPUI finds the same key on macOS and on Windows; on Linux the signs are those of the keyboard.
    {
        let context = gpui::KeyBindingContextPredicate::parse("LetteraEditor").ok();
        let context = context.map(std::rc::Rc::new);
        let layout = cfg!(target_os = "linux").then(|| cx.keyboard_layout().name().to_owned());
        let actions: [Box<dyn gpui::Action>; 3] = [
            Box::new(OrderedList),
            Box::new(BulletList),
            Box::new(TaskList),
        ];
        let bindings: Vec<_> = above_7_8_9(layout.as_deref().unwrap_or_default())
            .into_iter()
            .zip(actions)
            .filter_map(|(sign, action)| {
                let keys = format!("secondary-{sign}");
                KeyBinding::load(&keys, action, context.clone(), true, None, cx).ok()
            })
            .collect();
        cx.bind_keys(bindings);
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

#[cfg(test)]
mod tests {
    use super::above_7_8_9;

    #[test]
    fn the_signs_above_the_numbers_are_those_of_the_keyboard() {
        assert_eq!(above_7_8_9("English (US)"), ["&", "*", "("]);
        assert_eq!(above_7_8_9("Italian"), ["/", "(", ")"]);
        assert_eq!(above_7_8_9("Spanish (Latin American)"), ["/", "(", ")"]);
        assert_eq!(above_7_8_9("Portuguese (Brazil)"), ["&", "*", "("]);
        assert_eq!(above_7_8_9("French (Switzerland)"), ["/", "(", ")"]);
        assert_eq!(above_7_8_9("French (AZERTY)"), ["7", "8", "9"]);
        assert_eq!(above_7_8_9(""), ["&", "*", "("]);
    }
}
