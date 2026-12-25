//! The abbreviations of the user: on macOS, those of "Text Replacements" in the settings of the system, which a system
//! text field expands by itself.

use std::sync::Arc;

type Abbreviations = Arc<[(String, String)]>;

/// Those that can stand in a line of a document.
#[cfg(any(target_os = "macos", test))]
fn usable(found: impl IntoIterator<Item = (String, String)>) -> Abbreviations {
    let one_line = |text: &String| !text.trim().is_empty() && !text.contains(['\n', '\r']);
    found.into_iter().filter(|(short, long)| one_line(short) && one_line(long)).collect()
}

/// In the tests, always the same: they do not depend on who runs them.
#[cfg(test)]
pub fn of_the_system() -> Abbreviations {
    usable([("cmq", "comunque"), ("firma", "Anna\nRossi")].map(|(short, long)| (short.to_owned(), long.to_owned())))
}

#[cfg(all(not(target_os = "macos"), not(test)))]
pub fn of_the_system() -> Abbreviations {
    Arc::default()
}

#[cfg(all(target_os = "macos", not(test)))]
pub fn of_the_system() -> Abbreviations {
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, Bool};
    use objc2::{class, msg_send};
    use objc2_foundation::{NSArray, NSDictionary, NSString, NSUserDefaults};

    // SAFETY: a class method of AppKit, without arguments, that answers a BOOL.
    let wanted: Bool = unsafe { msg_send![class!(NSSpellChecker), isAutomaticTextReplacementEnabled] };
    if !wanted.as_bool() {
        return Arc::default();
    }
    let key = NSString::from_str("NSUserDictionaryReplacementItems");
    let Some(items) = NSUserDefaults::standardUserDefaults().arrayForKey(&key) else {
        return Arc::default();
    };
    let items: Retained<NSArray<AnyObject>> = items;
    usable(items.iter().filter_map(|item| {
        let item = item.downcast::<NSDictionary>().ok()?;
        let get = |key: &str| item.objectForKey(&NSString::from_str(key));
        let text = |key: &str| Some(get(key)?.downcast::<NSString>().ok()?.to_string());
        let is_on = get("on").is_none_or(|on| {
            let on = on.downcast::<objc2_foundation::NSNumber>();
            on.is_ok_and(|on| on.as_bool())
        });
        is_on.then(|| Some((text("replace")?, text("with")?)))?
    }))
}
