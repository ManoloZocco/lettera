//! Which events of the keyboard are a key that goes down, and so have a sound: not the ones that the system repeats
//! while a key is held (`KeyRepeatTracker` in `useAudio.ts`).

use std::collections::HashSet;

use crate::keys::name_of;

/// The keys that never repeat: each of their events is a real one.
const NEVER_REPEAT: [&str; 12] = [
    "CapsLock", "ShiftLeft", "ShiftRight", "ControlLeft", "ControlRight", "AltLeft", "AltRight", "MetaLeft", "MetaRight",
    "Fn", "NumLock", "ScrollLock",
];

/// The keys that are down. The keys have the names that browsers give them (`KeyA`).
#[derive(Debug, Clone, Default)]
pub struct Strikes {
    down: HashSet<String>,
    /// If the capitals were locked at the last event, where that is known.
    caps_lock: Option<bool>,
}

impl Strikes {
    /// A key goes down. Answers if it has a sound. `caps_lock` tells if the capitals are locked now.
    pub fn press(&mut self, code: &str, repeated: bool, caps_lock: bool) -> bool {
        self.caps_lock = Some(caps_lock);
        NEVER_REPEAT.contains(&code) || (self.down.insert(code.to_owned()) && !repeated)
    }

    /// A key comes up. Answers if this is a press too: macOS, when the capitals are unlocked, only says that the key
    /// has come up.
    pub fn release(&mut self, code: &str, caps_lock: bool) -> bool {
        self.down.remove(code);
        // macOS does not say that a key pressed with ⌘ has come up: its next press would seem a repeated one.
        if name_of(code).as_deref() == Some("command") {
            self.down.clear();
        }
        let was_locked = self.caps_lock.replace(caps_lock) != Some(false);
        code == "CapsLock" && was_locked && !caps_lock
    }

    /// The window is no longer the one in use: the keys may come up without a word.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_key_sounds_once() {
        let mut keys = Strikes::default();
        assert!(keys.press("Backspace", false, false));
        assert!(!keys.press("Backspace", true, false));
        // Even if the system does not say that it is repeated.
        assert!(!keys.press("Backspace", false, false));
        assert!(!keys.release("Backspace", false));
        assert!(keys.press("Backspace", false, false));
        keys.forget();
        assert!(keys.press("Backspace", false, false));
        // It was down before this window was in use.
        assert!(!keys.press("KeyA", true, false));
    }

    #[test]
    fn a_shortcut_does_not_leave_its_key_down() {
        let mut keys = Strikes::default();
        assert!(keys.press("MetaLeft", false, false));
        assert!(keys.press("KeyS", false, false));
        keys.release("MetaLeft", false);
        assert!(keys.press("KeyS", false, false));
    }

    #[test]
    fn the_keys_that_never_repeat_always_sound() {
        let mut keys = Strikes::default();
        for code in NEVER_REPEAT {
            assert!(keys.press(code, false, false) && keys.press(code, false, false), "{code}");
        }
    }

    #[test]
    fn unlocking_the_capitals_sounds_on_macos_too() {
        let mut keys = Strikes::default();
        assert!(keys.press("CapsLock", false, true));
        assert!(keys.press("KeyA", false, true));
        assert!(!keys.release("KeyA", true));
        assert!(keys.release("CapsLock", false));
        assert!(!keys.release("CapsLock", false));
        assert!(keys.press("CapsLock", false, true));
        // They were locked before the app started.
        assert!(Strikes::default().release("CapsLock", false));
    }

    #[test]
    fn unlocking_the_capitals_sounds_once_elsewhere() {
        let mut keys = Strikes::default();
        assert!(keys.press("CapsLock", false, false));
        assert!(!keys.release("CapsLock", false));
    }
}
