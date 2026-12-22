//! What to do with a configuration file that was read: the decision, without the I/O.
//!
//! The rule is that a file that cannot be read whole is never written over. Today's app replaces
//! `lettera-settings.json` with the defaults when one field has an unexpected type, and loses the path
//! of the vault.

use crate::migrate::{migrate, VERSION};
use crate::{json, Json, Names, Object};

/// A settings file: `lettera-settings.json` or `settings.json`.
#[derive(Debug, Clone, PartialEq)]
pub enum Opened {
    /// There is no file.
    Missing,
    /// `object` is migrated. `backup` is the name under which to copy the file as it was before
    /// writing it again.
    Read { object: Object, backup: Option<String> },
    /// Not JSON, not an object or nested too deeply: not to be written over. To save again, the file
    /// is first moved aside under this name.
    Unreadable { aside: String },
    /// From a newer Lettera: read what is understood, write nothing.
    Newer { version: u64, object: Object },
}

/// `name.json` as `name.kind.json`, or with a number if that is taken.
fn copy_name(file: &str, kind: &str, taken: &mut Names) -> String {
    let stem = file.strip_suffix(".json").unwrap_or(file);
    taken.unique(&format!("{stem}.{kind}.json"))
}

/// `taken` holds the names already in the folder, so that no earlier copy is written over.
pub fn open(file: &str, text: Option<&str>, taken: &mut Names) -> Opened {
    let Some(text) = text else { return Opened::Missing };
    let Ok(Json::Object(object)) = json::parse(text) else {
        return Opened::Unreadable { aside: copy_name(file, "broken", taken) };
    };
    let (object, version) = migrate(object);
    if version > VERSION {
        return Opened::Newer { version, object };
    }
    let backup = (version < VERSION).then(|| copy_name(file, &format!("v{version}"), taken));
    Opened::Read { object, backup }
}

/// A file without a version: `keybindings.json` or `snippets.json`. Today's app would write them
/// without one, so none is added.
#[derive(Debug, Clone, PartialEq)]
pub enum OpenedList<T> {
    Missing,
    /// `skipped` names the entries that cannot be read; then `backup` is the name under which to copy
    /// the file before writing it without them.
    Read { entries: T, skipped: Vec<String>, backup: Option<String> },
    /// As [`Opened::Unreadable`].
    Unreadable { aside: String },
}

pub(crate) fn open_list<T>(
    file: &str,
    text: Option<&str>,
    taken: &mut Names,
    read: impl FnOnce(Json) -> Option<(T, Vec<String>)>,
) -> OpenedList<T> {
    let Some(text) = text else { return OpenedList::Missing };
    match json::parse(text).ok().and_then(read) {
        Some((entries, skipped)) => {
            let backup = (!skipped.is_empty()).then(|| copy_name(file, "broken", taken));
            OpenedList::Read { entries, skipped, backup }
        }
        None => OpenedList::Unreadable { aside: copy_name(file, "broken", taken) },
    }
}

/// `keybindings.json`: action and keys, in the order of the file.
pub fn open_keybindings(text: Option<&str>, taken: &mut Names) -> OpenedList<Vec<(String, String)>> {
    open_list("keybindings.json", text, taken, |value| {
        let Json::Object(object) = value else { return None };
        let mut entries = Vec::new();
        let mut skipped = Vec::new();
        for (action, keys) in object.iter() {
            match (action, crate::plain(Some(keys))) {
                (crate::Text::Utf8(action), Some(keys)) => entries.push((action.clone(), keys.to_owned())),
                _ => skipped.push(action.lossy().into_owned()),
            }
        }
        Some((entries, skipped))
    })
}

/// The text of `keybindings.json`. The actions are all different.
pub fn keybindings_to_json(bindings: &[(String, String)]) -> String {
    let mut out = Object::new();
    for (action, keys) in bindings {
        out.push(action, Json::string(keys));
    }
    Json::Object(out).to_pretty()
}
