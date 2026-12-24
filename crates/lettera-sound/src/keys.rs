//! From the physical keys, with the names that browsers give them, to those of the sound packs.

/// The name in a pack of a key such as `KeyA` or `Enter`.
pub fn name_of(code: &str) -> Option<String> {
    let name = match code {
        "Space" => "space",
        "Enter" | "NumpadEnter" => "enter",
        "Backspace" | "Delete" => "del",
        "Tab" => "tab",
        "Escape" => "esc",
        "CapsLock" => "capsLock",
        "ArrowLeft" => "arrLeft",
        "ArrowRight" => "arrRight",
        "ArrowUp" => "arrUp",
        "ArrowDown" => "arrDown",
        "Home" => "home",
        "End" => "end",
        "PageUp" => "pgUp",
        "PageDown" => "pgDn",
        "ShiftLeft" => "shiftLeft",
        "ShiftRight" => "shiftRight",
        "ControlLeft" | "ControlRight" => "ctrlLeft",
        "AltLeft" => "optionLeft",
        "AltRight" => "optionRight",
        "MetaLeft" | "MetaRight" => "command",
        "Fn" => "fn",
        "Minus" => "-",
        "Equal" => "=",
        "BracketLeft" => "[",
        "BracketRight" => "]",
        "Semicolon" => ";",
        "Quote" => "'",
        "Comma" => ",",
        "Period" => ".",
        "Slash" => "/",
        "Backslash" => "\\",
        "IntlBackslash" => "intlBackslash",
        "Backquote" => "`",
        _ => return letter_or_number(code),
    };
    Some(name.into())
}

fn letter_or_number(code: &str) -> Option<String> {
    let one = |rest: &str, is: fn(&u8) -> bool| rest.len() == 1 && rest.as_bytes().iter().all(is);
    if let Some(letter) = code.strip_prefix("Key").filter(|rest| one(rest, u8::is_ascii_alphabetic)) {
        return Some(letter.to_ascii_lowercase());
    }
    if let Some(digit) = code.strip_prefix("Digit").filter(|rest| one(rest, u8::is_ascii_digit)) {
        return Some(digit.into());
    }
    let number = code.strip_prefix('F')?;
    let is_function = (1..=2).contains(&number.len()) && number.bytes().all(|b| b.is_ascii_digit());
    is_function.then(|| code.to_ascii_lowercase())
}

/// The keys of a Mac by their number (`kVK_…` in `HIToolbox/Events.h`), which is of the place on the keyboard and not of
/// what is written on it.
const OF_MAC: [(u16, &str); 85] = [
    (0x00, "KeyA"), (0x01, "KeyS"), (0x02, "KeyD"), (0x03, "KeyF"), (0x04, "KeyH"), (0x05, "KeyG"), (0x06, "KeyZ"),
    (0x07, "KeyX"), (0x08, "KeyC"), (0x09, "KeyV"), (0x0A, "IntlBackslash"), (0x0B, "KeyB"), (0x0C, "KeyQ"),
    (0x0D, "KeyW"), (0x0E, "KeyE"), (0x0F, "KeyR"), (0x10, "KeyY"), (0x11, "KeyT"), (0x12, "Digit1"), (0x13, "Digit2"),
    (0x14, "Digit3"), (0x15, "Digit4"), (0x16, "Digit6"), (0x17, "Digit5"), (0x18, "Equal"), (0x19, "Digit9"),
    (0x1A, "Digit7"), (0x1B, "Minus"), (0x1C, "Digit8"), (0x1D, "Digit0"), (0x1E, "BracketRight"), (0x1F, "KeyO"),
    (0x20, "KeyU"), (0x21, "BracketLeft"), (0x22, "KeyI"), (0x23, "KeyP"), (0x24, "Enter"), (0x25, "KeyL"),
    (0x26, "KeyJ"), (0x27, "Quote"), (0x28, "KeyK"), (0x29, "Semicolon"), (0x2A, "Backslash"), (0x2B, "Comma"),
    (0x2C, "Slash"), (0x2D, "KeyN"), (0x2E, "KeyM"), (0x2F, "Period"), (0x30, "Tab"), (0x31, "Space"),
    (0x32, "Backquote"), (0x33, "Backspace"), (0x35, "Escape"), (0x36, "MetaRight"), (0x37, "MetaLeft"),
    (0x38, "ShiftLeft"), (0x39, "CapsLock"), (0x3A, "AltLeft"), (0x3B, "ControlLeft"), (0x3C, "ShiftRight"),
    (0x3D, "AltRight"), (0x3E, "ControlRight"), (0x3F, "Fn"), (0x4C, "NumpadEnter"), (0x60, "F5"), (0x61, "F6"),
    (0x62, "F7"), (0x63, "F3"), (0x64, "F8"), (0x65, "F9"), (0x67, "F11"), (0x6D, "F10"), (0x6F, "F12"), (0x73, "Home"),
    (0x74, "PageUp"), (0x75, "Delete"), (0x76, "F4"), (0x77, "End"), (0x78, "F2"), (0x79, "PageDown"), (0x7A, "F1"),
    (0x7B, "ArrowLeft"), (0x7C, "ArrowRight"), (0x7D, "ArrowDown"), (0x7E, "ArrowUp"),
];

/// The key that has a number on a Mac.
pub fn of_mac(number: u16) -> Option<&'static str> {
    OF_MAC.iter().find(|(other, _)| *other == number).map(|(_, code)| *code)
}

/// The key that writes something, where the system does not say which one it is: on a keyboard that is not American some
/// are not in their place, and sound as another one.
pub fn of_char(key: &str) -> Option<String> {
    let code = match key {
        "space" => "Space",
        "enter" => "Enter",
        "backspace" => "Backspace",
        "delete" => "Delete",
        "tab" => "Tab",
        "escape" => "Escape",
        "left" => "ArrowLeft",
        "right" => "ArrowRight",
        "up" => "ArrowUp",
        "down" => "ArrowDown",
        "home" => "Home",
        "end" => "End",
        "pageup" => "PageUp",
        "pagedown" => "PageDown",
        "-" => "Minus",
        "=" => "Equal",
        "[" => "BracketLeft",
        "]" => "BracketRight",
        ";" => "Semicolon",
        "'" => "Quote",
        "," => "Comma",
        "." => "Period",
        "/" => "Slash",
        "\\" => "Backslash",
        "`" => "Backquote",
        _ => {
            let code = match key.as_bytes() {
                [letter] if letter.is_ascii_alphabetic() => format!("Key{}", key.to_ascii_uppercase()),
                [digit] if digit.is_ascii_digit() => format!("Digit{key}"),
                _ => key.to_ascii_uppercase(),
            };
            return name_of(&code).is_some().then_some(code);
        }
    };
    Some(code.into())
}

#[cfg(test)]
mod tests {
    use super::{name_of, of_char, of_mac, OF_MAC};

    #[test]
    fn a_key_of_a_mac_is_the_one_in_its_place() {
        for (number, code) in OF_MAC {
            assert!(name_of(code).is_some(), "{code}");
            assert_eq!(of_mac(number), Some(code), "{number} is there twice");
        }
        assert_eq!((of_mac(0x7E), of_mac(0x34), of_mac(500)), (Some("ArrowUp"), None, None));
    }

    #[test]
    fn a_key_is_found_from_what_it_writes() {
        for (key, code) in [("a", "KeyA"), ("7", "Digit7"), ("space", "Space"), ("\\", "Backslash"), ("f5", "F5"), ("up", "ArrowUp")] {
            assert_eq!(of_char(key).as_deref(), Some(code), "{key}");
        }
        for key in ["è", "", "f99a", "shift"] {
            assert_eq!(of_char(key), None, "{key}");
        }
    }

    #[test]
    fn keys_have_their_names() {
        for (code, name) in [
            ("KeyA", "a"), ("KeyZ", "z"), ("Digit0", "0"), ("Digit9", "9"), ("Space", "space"), ("Enter", "enter"),
            ("NumpadEnter", "enter"), ("Backspace", "del"), ("Delete", "del"), ("Tab", "tab"), ("Escape", "esc"),
            ("CapsLock", "capsLock"), ("ArrowLeft", "arrLeft"), ("ArrowRight", "arrRight"), ("ArrowUp", "arrUp"),
            ("ArrowDown", "arrDown"), ("Minus", "-"), ("Equal", "="), ("BracketLeft", "["), ("BracketRight", "]"),
            ("Semicolon", ";"), ("Quote", "'"), ("Comma", ","), ("Period", "."), ("Slash", "/"), ("Backslash", "\\"),
            ("IntlBackslash", "intlBackslash"), ("Backquote", "`"), ("ShiftLeft", "shiftLeft"),
            ("ShiftRight", "shiftRight"), ("ControlLeft", "ctrlLeft"), ("ControlRight", "ctrlLeft"),
            ("AltLeft", "optionLeft"), ("AltRight", "optionRight"), ("MetaLeft", "command"), ("MetaRight", "command"),
            ("Fn", "fn"), ("F1", "f1"), ("F12", "f12"),
        ] {
            assert_eq!(name_of(code).as_deref(), Some(name), "{code}");
        }
        for code in ["UnknownKey123", "", "F", "F123", "Keyè", "KeyAB"] {
            assert_eq!(name_of(code), None, "{code}");
        }
    }
}
