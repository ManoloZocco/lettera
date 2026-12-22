//! Keeping the settings of several windows in step without echoes: the port of
//! `src/lib/settings-sync.ts`.

use crate::json::{array_index, write_text};
use crate::{Json, Text};

/// `JSON.stringify` with the keys sorted at every depth, so that equal settings compare equal.
pub fn stable_json(value: &Json) -> String {
    let mut out = String::new();
    write(value, &mut out);
    out
}

fn units(key: &Text) -> Vec<u16> {
    match key {
        Text::Utf8(s) => s.encode_utf16().collect(),
        Text::Utf16(u) => u.clone(),
    }
}

/// Recursive: a parsed value is at most [`crate::json::MAX_DEPTH`] deep.
fn write(value: &Json, out: &mut String) {
    match value {
        Json::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write(item, out);
            }
            out.push(']');
        }
        Json::Object(object) => {
            let mut entries: Vec<&(Text, Json)> = object.iter().collect();
            entries.sort_by_cached_key(|(k, _)| match array_index(k) {
                Some(n) => (false, n, Vec::new()),
                None => (true, 0, units(k)),
            });
            out.push('{');
            for (i, (key, value)) in entries.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_text(out, key);
                out.push(':');
                write(value, out);
            }
            out.push('}');
        }
        // Alone, these have no indentation.
        leaf => out.push_str(&leaf.to_pretty()),
    }
}

/// What one window remembers of the settings it received.
#[derive(Debug, Clone, Default)]
pub struct SettingsSync {
    last_received: Option<String>,
}

impl SettingsSync {
    /// Settings broadcast by another window: whether they change anything here. They are remembered,
    /// so that applying them is not sent back.
    pub fn receive(&mut self, incoming: &Json, current: &Json) -> bool {
        let json = stable_json(incoming);
        let changes = json != stable_json(current);
        self.last_received = Some(json);
        changes
    }

    /// Whether settings that changed here must be sent: not a mere echo.
    pub fn should_broadcast(&self, settings: &Json) -> bool {
        self.last_received.as_ref() != Some(&stable_json(settings))
    }
}
