//! The configuration of Lettera: the settings and their migrations, where the files live, the ambient
//! mixer, shortcuts, snippets and the agreement between windows. It is the port of
//! `src/lib/{config-location,settings-sync,ambient-mix,ambient-sounds,snippets}.ts` and of the
//! settings part of `src/stores/app-store.ts`, with the same results.
//!
//! Two things differ on purpose, because today's app loses data: a file that cannot be read is never
//! rewritten ([`file`]), and a field of an unexpected type or value leaves the one in force, and is
//! reported, instead of throwing away the rest ([`settings`]).
//!
//! The crate is pure: it reads no files and draws no random numbers. New identifiers come in as
//! arguments.

pub mod ambient;
pub mod file;
pub mod limits;
pub mod location;
pub mod migrate;
pub mod presets;
pub mod settings;
pub mod snippets;
pub mod sync;

pub use lettera_project::backup::Names;
pub use lettera_project::json::{self, Json, Object, Text};

/// An object from its entries, whose keys are all different.
fn object<'a>(entries: impl IntoIterator<Item = (&'a str, Json)>) -> Object {
    let mut out = Object::new();
    for (key, value) in entries {
        out.push(key, value);
    }
    out
}

/// A copy of an object without the keys that `drop` picks.
fn without(object: &Object, drop: impl Fn(&str) -> bool) -> Object {
    let mut out = object.clone();
    out.remove(drop);
    out
}

/// A field that may be missing (`Some(None)`) but not of another type (`None`).
fn optional_text(object: &Object, key: &str) -> Option<Option<String>> {
    match object.get(key) {
        None => Some(None),
        value => plain(value).map(|s| Some(s.to_owned())),
    }
}

/// The text of a string that has no lone surrogate.
fn plain(value: Option<&Json>) -> Option<&str> {
    match value {
        Some(Json::String(Text::Utf8(s))) => Some(s),
        _ => None,
    }
}
