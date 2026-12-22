//! Snippets: a trigger that expands into a text. The port of `src/lib/snippets.ts`, and the reading of
//! `snippets.json`.

use lettera_model::js::is_space;

use crate::file::{open_list, OpenedList};
use crate::{object, optional_text, plain, without, Json, Names, Object};

/// How many the settings let add.
pub const MAX_SNIPPETS: usize = 100;

/// In UTF-16 units.
const MAX_TRIGGER: usize = 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Snippet {
    pub id: Option<String>,
    pub trigger: String,
    /// May hold Markdown.
    pub content: String,
    pub label: Option<String>,
    /// The keys this version does not know.
    pub extra: Object,
}

/// Not empty, no white space, at most 20 characters.
pub fn is_valid_trigger(trigger: &str) -> bool {
    !trigger.is_empty() && trigger.encode_utf16().take(MAX_TRIGGER + 1).count() <= MAX_TRIGGER
        && !trigger.contains(is_space)
}

/// Whether no other snippet has the trigger; `exclude_id` is the one being edited.
pub fn is_trigger_unique(trigger: &str, snippets: &[Snippet], exclude_id: Option<&str>) -> bool {
    !snippets.iter().any(|s| s.trigger == trigger && s.id.as_deref() != exclude_id)
}

const KEYS: [&str; 4] = ["id", "trigger", "content", "label"];

fn snippet(value: &Json) -> Option<Snippet> {
    let Json::Object(o) = value else { return None };
    Some(Snippet {
        id: optional_text(o, "id")?,
        trigger: plain(o.get("trigger"))?.to_owned(),
        content: plain(o.get("content"))?.to_owned(),
        label: optional_text(o, "label")?,
        extra: without(o, |k| KEYS.contains(&k)),
    })
}

/// `snippets.json`; the skipped entries are named by their position. The limit of
/// [`MAX_SNIPPETS`] is for adding one: a longer file is kept whole, as today.
pub fn open(text: Option<&str>, taken: &mut Names) -> OpenedList<Vec<Snippet>> {
    open_list("snippets.json", text, taken, |value| {
        let Json::Array(items) = value else { return None };
        let mut entries = Vec::new();
        let mut skipped = Vec::new();
        for (i, item) in items.iter().enumerate() {
            match snippet(item) {
                Some(s) => entries.push(s),
                None => skipped.push(format!("{i}")),
            }
        }
        Some((entries, skipped))
    })
}

/// The text of `snippets.json`.
pub fn to_json(snippets: &[Snippet]) -> String {
    let one = |s: &Snippet| {
        let values = [s.id.as_deref(), Some(&s.trigger), Some(&s.content), s.label.as_deref()];
        let mut out = object(KEYS.into_iter().zip(values).filter_map(|(k, v)| Some((k, Json::string(v?)))));
        out.append(&s.extra);
        Json::Object(out)
    };
    Json::Array(snippets.iter().map(one).collect()).to_pretty()
}
