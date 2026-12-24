//! The looks of the card mode that the user saved: `card-presets.json`. What is in a look is of the crate
//! of the cards.

use crate::file::{open_list, OpenedList};
use crate::{object, optional_text, plain, without, Json, Names, Object};

#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    pub id: Option<String>,
    pub name: String,
    pub settings: Object,
    /// The keys this version does not know.
    pub extra: Object,
}

const KEYS: [&str; 3] = ["id", "name", "settings"];

fn preset(value: &Json) -> Option<Preset> {
    let Json::Object(o) = value else { return None };
    let Some(Json::Object(settings)) = o.get("settings") else { return None };
    Some(Preset {
        id: optional_text(o, "id")?,
        name: plain(o.get("name"))?.to_owned(),
        settings: settings.clone(),
        extra: without(o, |k| KEYS.contains(&k)),
    })
}

/// `card-presets.json`; the skipped entries are named by their position.
pub fn open(text: Option<&str>, taken: &mut Names) -> OpenedList<Vec<Preset>> {
    open_list("card-presets.json", text, taken, |value| {
        let Json::Array(items) = value else { return None };
        let (mut entries, mut skipped) = (Vec::new(), Vec::new());
        for (i, item) in items.iter().enumerate() {
            match preset(item) {
                Some(preset) => entries.push(preset),
                None => skipped.push(format!("{i}")),
            }
        }
        Some((entries, skipped))
    })
}

/// The text of `card-presets.json`.
pub fn to_json(presets: &[Preset]) -> String {
    let one = |preset: &Preset| {
        let texts = [("id", preset.id.as_deref()), ("name", Some(preset.name.as_str()))];
        let mut out = object(texts.into_iter().filter_map(|(key, text)| Some((key, Json::string(text?)))));
        out.push("settings", Json::Object(preset.settings.clone()));
        out.append(&preset.extra);
        Json::Object(out)
    };
    Json::Array(presets.iter().map(one).collect()).to_pretty()
}
