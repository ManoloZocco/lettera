//! The keys that the user can choose, as `keybindings.json` has them: `"file.save": "Mod+S"`, where `Mod`
//! is ⌘ on macOS and Ctrl elsewhere.

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Keystroke, Modifiers, SharedString};
use lettera_editor::actions as editor;

use crate::environment::SHORTCUTS;
use crate::{Environment, menus};

/// Something that the user can choose the keys of.
pub struct Shortcut {
    /// Its name in the texts: after [`PREFIX`] there is the one of the file.
    pub key: &'static str,
    keys: &'static str,
    action: fn() -> Box<dyn Action>,
}

const PREFIX: &str = "keybindings.action.";

impl Shortcut {
    fn id(&self) -> &'static str {
        self.key.strip_prefix(PREFIX).unwrap_or(self.key)
    }

    /// The group it is shown in: the last word of its name in the texts.
    pub fn group(&self) -> &'static str {
        match self.id().split_once('.').unwrap_or_default() {
            ("format", "h1" | "h2" | "h3") => "headings",
            ("mode", _) => "writingModes",
            (group, _) => group,
        }
    }

    #[cfg(test)]
    pub fn is(&self, action: &dyn Action) -> bool {
        (self.action)().partial_eq(action)
    }

    /// The first keys, as GPUI has them.
    #[cfg(test)]
    pub fn strokes(&self) -> Vec<String> {
        for_gpui(self.keys)
    }

    /// The keys of now, and if it was the user to choose them.
    pub fn now(&self, chosen: &[(String, String)]) -> (String, bool) {
        let mine = chosen.iter().find(|(id, _)| id == self.id());
        (mine.map_or(self.keys, |(_, keys)| keys).to_owned(), mine.is_some())
    }
}

macro_rules! shortcuts {
    ($($id:literal, $keys:expr, $action:expr;)*) => {
        &[$(Shortcut { key: concat!("keybindings.action.", $id), keys: $keys, action: || Box::new($action) }),*]
    };
}

/// On macOS ⌘H hides the app, and ⌥⌘F, that the others have for this, is the focus of today's app.
const REPLACE: &str = if cfg!(target_os = "macos") { "Mod+Alt+R" } else { "Mod+H" };

/// Those of today's app that this one has already. The others stay in the file.
pub const ALL: &[Shortcut] = shortcuts! {
    "file.new", "Mod+N", menus::New;
    "file.save", "Mod+S", menus::Save;
    "file.closeTab", "Mod+W", menus::CloseTab;
    "edit.undo", "Mod+Z", editor::Undo;
    "edit.redo", "Mod+Shift+Z", editor::Redo;
    "edit.find", "Mod+F", menus::Find;
    "edit.findReplace", REPLACE, menus::Replace;
    "edit.duplicateSelection", "Mod+Shift+D", editor::Duplicate;
    "edit.pastePlainText", "Mod+Shift+V", editor::PasteText;
    "edit.thesaurus", "Mod+Shift+T", menus::Synonyms;
    "format.bold", "Mod+B", editor::Bold;
    "format.italic", "Mod+I", editor::Italic;
    "format.underline", "Mod+U", editor::Underline;
    "format.strikethrough", "Mod+Shift+X", editor::Strike;
    "format.code", "Mod+E", editor::Code;
    "format.highlight", "Mod+Shift+H", editor::Highlight;
    "format.h1", "Mod+Alt+1", editor::Heading1;
    "format.h2", "Mod+Alt+2", editor::Heading2;
    "format.h3", "Mod+Alt+3", editor::Heading3;
    "view.toggleSidebar", "Mod+\\", menus::ToggleSidebar;
    "view.commandPalette", "Mod+K", menus::CommandPalette;
    "view.shortcuts", "Mod+/", menus::ShowShortcuts;
    "view.splitToggle", "Mod+Shift+\\", menus::ToggleSplit;
    "view.splitOrientation", "Mod+Alt+\\", menus::ToggleOrientation;
    "view.swapPanes", "Mod+Alt+S", menus::SwapPanes;
    "view.markdownPreview", "Mod+Alt+P", menus::TogglePreview;
    "mode.typewriter", "Mod+Alt+T", menus::ToggleTypewriter;
    "mode.focus", "Mod+Alt+F", menus::ToggleFocus;
    "mode.distractionFree", "Mod+Alt+Enter", menus::TogglePage;
    "mode.dialogueFocus", "Mod+Alt+D", menus::ToggleDialogue;
};

/// The other command that has the same keys.
pub fn taken(keys: &str, by: &Shortcut, chosen: &[(String, String)]) -> Option<&'static Shortcut> {
    ALL.iter().find(|other| other.key != by.key && other.now(chosen).0 == keys)
}

fn set(chosen: &mut Vec<(String, String)>, shortcut: &Shortcut, keys: String) {
    match chosen.iter_mut().find(|(id, _)| id == shortcut.id()) {
        Some(mine) => mine.1 = keys,
        None => chosen.push((shortcut.id().to_owned(), keys)),
    }
}

/// Gives a command its keys; the one that had them takes the old ones.
pub fn choose(shortcut: &Shortcut, keys: &str, cx: &mut App) {
    change(cx, |chosen| {
        if let Some(other) = taken(keys, shortcut, chosen) {
            let (old, _) = shortcut.now(chosen);
            set(chosen, other, old);
        }
        set(chosen, shortcut, keys.to_owned());
    });
}

fn change(cx: &mut App, change: impl FnOnce(&mut Vec<(String, String)>)) {
    let environment = cx.global_mut::<Environment>();
    change(&mut environment.shortcuts);
    let saved = environment.save_shortcuts();
    menus::bind_keys(cx);
    crate::settings_panel::changed(false, saved.then_some(()).ok_or(SHORTCUTS), cx);
}

/// Back to the first keys, of one command or of all.
pub fn reset(shortcut: Option<&Shortcut>, cx: &mut App) {
    change(cx, |chosen| {
        let Some(mut shortcut) = shortcut else { return chosen.clear() };
        loop {
            chosen.retain(|(id, _)| id != shortcut.id());
            // Whoever took these keys goes back to its own too, or they would be of two commands.
            let Some((other, _)) = chosen.iter().find(|(_, keys)| keys == shortcut.keys) else { return };
            let Some(other) = ALL.iter().find(|shortcut| shortcut.id() == other) else { return };
            shortcut = other;
        }
    });
}

/// The keys that were pressed, as the file has them; `None` if they cannot be of a command. The keys that
/// write are not, or it would not be possible to write with them any more.
pub fn pressed(keystroke: &Keystroke, now: Modifiers) -> Option<String> {
    let modifiers = keystroke.modifiers;
    let secondary = if cfg!(target_os = "macos") { modifiers.platform } else { modifiers.control };
    let key = match keystroke.key.as_str() {
        "shift" | "control" | "alt" | "platform" | "cmd" | "ctrl" | "function" | "" => return None,
        "up" => "ArrowUp".into(),
        "down" => "ArrowDown".into(),
        "left" => "ArrowLeft".into(),
        "right" => "ArrowRight".into(),
        "pageup" => "PageUp".into(),
        "pagedown" => "PageDown".into(),
        key if key.chars().count() == 1 => key.to_uppercase(),
        key => key.chars().take(1).flat_map(char::to_uppercase).chain(key.chars().skip(1)).collect(),
    };
    let is_function = key.len() > 1 && key.strip_prefix('F').is_some_and(|number| number.parse::<u8>().is_ok());
    if !secondary && !modifiers.alt && !is_function {
        return None;
    }
    let mut keys = String::new();
    // macOS says the sign that is on the key, and not the shift that gives it.
    for (is_down, name) in [(secondary, "Mod+"), (modifiers.shift || now.shift, "Shift+"), (modifiers.alt, "Alt+")] {
        if is_down {
            keys.push_str(name);
        }
    }
    Some(keys + &key)
}

/// The same, as they are shown.
pub fn of_stroke(keystroke: &Keystroke) -> SharedString {
    shown(&pressed(keystroke, Modifiers::default()).unwrap_or_default())
}

/// The modifiers and the key.
fn split(keys: &str) -> (Vec<&str>, &str) {
    // The key can be a plus.
    let at = keys.char_indices().rev().skip(1).find(|(_, c)| *c == '+').map(|(at, _)| at);
    match at {
        Some(at) => (keys[..at].split('+').collect(), &keys[at + 1..]),
        None => (Vec::new(), keys),
    }
}

/// The keys of a command as they are shown, if it has any.
pub fn of(id: &str, chosen: &[(String, String)]) -> Option<SharedString> {
    let (keys, _) = ALL.iter().find(|shortcut| shortcut.id() == id)?.now(chosen);
    (!keys.is_empty()).then(|| shown(&keys))
}

/// How the keys are shown.
pub fn shown(keys: &str) -> SharedString {
    if !cfg!(target_os = "macos") {
        return keys.replace("Mod", "Ctrl").into();
    }
    let (modifiers, key) = split(keys);
    let mark = |(name, mark): (&str, &'static str)| if modifiers.contains(&name) { mark } else { "" };
    let mut shown = [("Alt", "⌥"), ("Shift", "⇧"), ("Mod", "⌘")].map(mark).concat();
    shown.push_str(match key {
        "ArrowUp" => "↑",
        "ArrowDown" => "↓",
        "ArrowLeft" => "←",
        "ArrowRight" => "→",
        "Enter" => "↩",
        "Backspace" => "⌫",
        key => key,
    });
    shown.into()
}

/// The keys with the names that are on a keyboard, where they are chosen.
pub(crate) fn written(keys: &str) -> SharedString {
    keys.replace("Mod", if cfg!(target_os = "macos") { "Cmd" } else { "Ctrl" }).into()
}

/// The keys as GPUI wants them. With a sign that is above another one, both ways of saying it.
fn for_gpui(keys: &str) -> Vec<String> {
    let (modifiers, key) = split(keys);
    let key = key.strip_prefix("Arrow").unwrap_or(key).to_lowercase();
    if key.is_empty() || key.contains(' ') {
        return Vec::new();
    }
    let with = |shift: bool| {
        let mut out = String::new();
        for modifier in &modifiers {
            out.push_str(match *modifier {
                "Mod" if cfg!(target_os = "macos") => "cmd-",
                "Mod" => "ctrl-",
                "Alt" => "alt-",
                "Shift" if shift => "shift-",
                _ => "",
            });
        }
        out + &key
    };
    let is_sign = key.chars().count() == 1 && !key.chars().all(char::is_alphanumeric);
    if modifiers.contains(&"Shift") && is_sign { vec![with(true), with(false)] } else { vec![with(true)] }
}

/// Binds the keys of the user, in place of the first ones.
pub fn bind(cx: &mut App) {
    let chosen = cx.global::<Environment>().shortcuts.clone();
    let mine: Vec<_> = ALL.iter().map(|shortcut| ((shortcut.action)(), shortcut.now(&chosen))).filter(|(_, (_, mine))| *mine).collect();
    if !mine.is_empty() {
        let kept: Vec<KeyBinding> = {
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            keymap.bindings().filter(|binding| !mine.iter().any(|(action, _)| binding.action().partial_eq(&**action))).cloned().collect()
        };
        cx.clear_key_bindings();
        cx.bind_keys(kept);
        // The editor has keys of its own, that would come first.
        let editor = KeyBindingContextPredicate::parse("LetteraEditor").ok().map(Rc::new);
        for (action, (keys, _)) in mine {
            for keys in for_gpui(&keys) {
                for context in [None, editor.clone()] {
                    match KeyBinding::load(&keys, action.boxed_clone(), context, false, None, cx) {
                        Ok(binding) => cx.bind_keys([binding]),
                        Err(error) => crate::report::complain!("{keys}: {error}"),
                    }
                }
            }
        }
    }
    menus::in_the_menu_bar(cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_go_to_the_file_and_back() {
        let mod_ = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };
        for (pressed_, keys) in [("shift-s", "Mod+Shift+S"), ("+", "Mod++"), ("alt-up", "Mod+Alt+ArrowUp"), ("f5", "Mod+F5")] {
            let keystroke = Keystroke::parse(String::leak(format!("{mod_}-{pressed_}"))).unwrap_or_default();
            assert_eq!(pressed(&keystroke, Modifiers::default()).as_deref(), Some(keys));
            assert_eq!(for_gpui(keys)[0], format!("{mod_}-{pressed_}"));
        }
        // With shift, a sign can come without it.
        assert_eq!(for_gpui("Mod+Shift+&"), [format!("{mod_}-shift-&"), format!("{mod_}-&")]);
        // What writes, or moves the cursor, is not for a command.
        for keys in ["a", "shift-a", "backspace", "shift-enter", "up"] {
            assert_eq!(pressed(&Keystroke::parse(keys).unwrap_or_default(), Modifiers::default()), None, "{keys}");
        }
        assert_eq!(pressed(&Keystroke::parse("f5").unwrap_or_default(), Modifiers::default()).as_deref(), Some("F5"));
    }
    #[test]
    fn the_keys_are_shown_as_the_system_does() {
        let mac = [("Mod+Shift+S", "⇧⌘S"), ("Mod+Alt+ArrowUp", "⌥⌘↑"), ("Mod++", "⌘+"), ("F5", "F5")];
        let others = [("Mod+Shift+S", "Ctrl+Shift+S"), ("F5", "F5")];
        for (keys, wanted) in if cfg!(target_os = "macos") { &mac[..] } else { &others[..] } {
            assert_eq!(shown(keys).as_ref(), *wanted);
        }
    }
}
