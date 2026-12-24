//! The words of the interface, from the same files as today's app.

use std::collections::HashMap;

use gpui::SharedString;
use lettera_config::{Json, json};
use lettera_project::date::DateTime;

const ENGLISH: &str = include_str!("../../../src/locales/en.json");
const ITALIAN: &str = include_str!("../../../src/locales/it.json");

const ENGLISH_MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const ITALIAN_MONTHS: [&str; 12] =
    ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];

pub struct Texts {
    texts: HashMap<String, SharedString>,
    /// Between the last two things of a list.
    and: &'static str,
    italian: bool,
}

fn add(texts: &mut HashMap<String, SharedString>, source: &str) {
    if let Ok(Json::Object(object)) = json::parse(source) {
        for (key, value) in object.iter() {
            if let Some(value) = value.as_str() {
                texts.insert(key.lossy().into_owned(), value.into_owned().into());
            }
        }
    }
}

impl Texts {
    /// The words in a language. What has no translation is in English.
    pub fn new(language: &str) -> Self {
        let mut texts = HashMap::new();
        add(&mut texts, ENGLISH);
        let italian = language == "it";
        if italian {
            add(&mut texts, ITALIAN);
        }
        Self { texts, and: if italian { " e " } else { " and " }, italian }
    }

    /// The text called `key`, or the key itself if there is none.
    pub fn get(&self, key: &str) -> SharedString {
        self.texts.get(key).cloned().unwrap_or_else(|| key.to_owned().into())
    }

    /// The same, with `value` in the place called `name`.
    pub fn with(&self, key: &str, name: &str, value: &str) -> SharedString {
        self.get(key).replace(&format!("{{{{{name}}}}}"), value).into()
    }

    /// A moment, for people.
    pub fn date(&self, at: &DateTime) -> SharedString {
        let index = (at.month as usize).saturating_sub(1).min(11);
        let time = format!("{:02}:{:02}", at.hour, at.minute);
        match self.italian {
            true => format!("{} {} {}, {time}", at.day, ITALIAN_MONTHS[index], at.year),
            false => format!("{} {}, {}, {time}", ENGLISH_MONTHS[index], at.day, at.year),
        }
        .into()
    }

    /// The same, with a list of things in the place called `name`.
    pub fn with_list(&self, key: &str, name: &str, values: &[String]) -> SharedString {
        let list = match values {
            [first @ .., before, last] => {
                let first: String = first.iter().map(|v| format!("{v}, ")).collect();
                format!("{first}{before}{}{last}", self.and)
            }
            _ => values.concat(),
        };
        self.get(key).replace(&format!("{{{{{name}, list}}}}"), &list).into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_in_the_language_of_the_user_or_in_english() {
        assert_eq!(Texts::new("it").get("common.save"), "Salva");
        assert_eq!(Texts::new("en").get("common.save"), "Save");
        assert_eq!(Texts::new("fr").get("common.save"), "Save");
        assert_eq!(Texts::new("it").get("no.such.key"), "no.such.key");
    }

    #[test]
    fn names_and_lists_go_in_their_places() {
        let texts = Texts::new("it");
        assert_eq!(texts.with("tabs.closeTab", "title", "Uno"), "Chiudi Uno");
        let names = ["«a»", "«b»", "«c»"].map(str::to_owned);
        let start = |n: usize| texts.with_list("closeGuard.cardModeBlocks", "documents", &names[..n]);
        assert!(start(1).starts_with("Salva o chiudi «a»: "));
        assert!(start(2).starts_with("Salva o chiudi «a» e «b»: "));
        assert!(start(3).starts_with("Salva o chiudi «a», «b» e «c»: "));
    }
}
