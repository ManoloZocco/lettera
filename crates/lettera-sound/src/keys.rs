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

#[cfg(test)]
mod tests {
    use super::name_of;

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
