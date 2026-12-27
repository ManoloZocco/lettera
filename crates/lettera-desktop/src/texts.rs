//! The words of the interface, from the same files as today's app.

use std::collections::HashMap;

use gpui::SharedString;
use lettera_config::{Json, json};
use lettera_lang::date::Day;
use lettera_project::date::DateTime;

use crate::time;

const ENGLISH: &str = include_str!("../../../src/locales/en.json");
const ITALIAN: &str = include_str!("../../../src/locales/it.json");

const ENGLISH_MONTHS: [&str; 12] =
    ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const ITALIAN_MONTHS_WHOLE: [&str; 12] =
    ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
const ENGLISH_MONTHS_WHOLE: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const ITALIAN_MONTHS: [&str; 12] =
    ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];

/// From Monday.
const ENGLISH_DAYS: [&str; 7] = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"];
const ITALIAN_DAYS: [&str; 7] = ["lun", "mar", "mer", "gio", "ven", "sab", "dom"];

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

    /// The words of a translation that the user has, over those of the app.
    pub fn of_the_community(language: &str, source: &str) -> Self {
        let mut texts = Self::new(language);
        let mut own = HashMap::new();
        add(&mut own, source);
        // A translation that says nothing of one thing alone says it as of many, and not in English.
        texts.texts.retain(|key, _| key.strip_suffix("_one").is_none_or(|many| !own.contains_key(many)));
        texts.texts.extend(own);
        texts
    }

    pub fn is_italian(&self) -> bool {
        self.italian
    }

    /// The text called `key`, or the key itself if there is none.
    pub fn get(&self, key: &str) -> SharedString {
        self.texts.get(key).cloned().unwrap_or_else(|| key.to_owned().into())
    }

    /// The same, with `value` in the place called `name`. One thing alone has its own words, if there are any.
    pub fn with(&self, key: &str, name: &str, value: &str) -> SharedString {
        let one = (name == "count" && value == "1").then(|| self.texts.get(&format!("{key}_one")).cloned()).flatten();
        one.unwrap_or_else(|| self.get(key)).replace(&format!("{{{{{name}}}}}"), value).into()
    }

    /// The day of the week, in three letters.
    pub fn weekday(&self, day: Day) -> &'static str {
        if self.italian { ITALIAN_DAYS[day.weekday()] } else { ENGLISH_DAYS[day.weekday()] }
    }

    /// A day without its year.
    pub fn day(&self, day: Day) -> String {
        let (_, month, day) = day.ymd();
        let index = (month as usize).saturating_sub(1).min(11);
        match self.italian {
            true => format!("{day} {}", ITALIAN_MONTHS[index]),
            false => format!("{} {day}", ENGLISH_MONTHS[index]),
        }
    }

    /// A number with a separator between the thousands.
    pub fn number(&self, value: usize) -> String {
        let digits = value.to_string();
        let mut out = String::new();
        for (ix, digit) in digits.chars().enumerate() {
            // Italian writes 1234, and 12.345.
            if ix > 0 && (digits.len() - ix).is_multiple_of(3) && (!self.italian || digits.len() > 4) {
                out.push(if self.italian { '.' } else { ',' });
            }
            out.push(digit);
        }
        out
    }

    /// A day written as `2026-12-24`, for people.
    pub fn date_of(&self, date: &str) -> SharedString {
        let mut parts = date.split('-').map(|part| part.parse::<usize>().unwrap_or(0));
        let [year, month, day] = [(); 3].map(|()| parts.next().unwrap_or(0));
        let index = month.saturating_sub(1).min(11);
        match self.italian {
            true => format!("{day} {} {year}", ITALIAN_MONTHS[index]),
            false => format!("{} {day}, {year}", ENGLISH_MONTHS[index]),
        }
        .into()
    }

    /// The same, with the whole name of the month.
    pub fn day_of(&self, date: &str) -> SharedString {
        let day = self.date_of(date);
        let index = date.split('-').nth(1).and_then(|month| month.parse::<usize>().ok()).unwrap_or(1).saturating_sub(1).min(11);
        let (short, whole) = if self.italian { (ITALIAN_MONTHS[index], ITALIAN_MONTHS_WHOLE[index]) } else { (ENGLISH_MONTHS[index], ENGLISH_MONTHS_WHOLE[index]) };
        day.replacen(short, whole, 1).into()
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

    /// A moment of the last months, for people.
    pub fn moment(&self, at: &DateTime) -> SharedString {
        let index = (at.month as usize).saturating_sub(1).min(11);
        let time = format!("{:02}:{:02}", at.hour, at.minute);
        match self.italian {
            true => format!("{:02} {}, {time}", at.day, ITALIAN_MONTHS[index]),
            false => format!("{} {:02}, {time}", ENGLISH_MONTHS[index], at.day),
        }
        .into()
    }

    /// The day when a file was changed, in seconds from 1970: the last ones have a name.
    pub fn changed_on(&self, seconds: u64, today: Day) -> SharedString {
        let Some(day) = i64::try_from(seconds).ok().and_then(time::day_of) else { return SharedString::default() };
        let past = (0..7_i64).find(|past| day >= today.plus(-past));
        match past {
            Some(0) => self.get("stats.today"),
            Some(1) => self.get("start.timeAgo.yesterday"),
            Some(past) => self.with("start.timeAgo.daysAgo", "count", &past.to_string()),
            None if day.ymd().0 == today.ymd().0 => self.day(day).into(),
            None => self.date_of(&day.key()),
        }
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
#[allow(clippy::unwrap_used)]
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
    fn days_and_numbers_are_as_the_language_wants() {
        let (it, en) = (Texts::new("it"), Texts::new("en"));
        let day = Day::parse("2026-12-24").unwrap();
        assert_eq!((it.weekday(day), it.day(day)), ("gio", "24 dic".to_owned()));
        assert_eq!((en.weekday(day), en.day(day)), ("Thu", "Dec 24".to_owned()));
        assert_eq!([999, 1234, 12345].map(|n| it.number(n)), ["999", "1234", "12.345"]);
        assert_eq!([1234, 1_234_567].map(|n| en.number(n)), ["1,234", "1,234,567"]);
    }

    #[test]
    fn one_thing_alone_has_its_words() {
        let results = |texts: &Texts, count| texts.with("command.resultsCount", "count", count);
        let it = Texts::new("it");
        assert_eq!([results(&it, "0"), results(&it, "1"), results(&it, "2")], ["0 risultati", "1 risultato", "2 risultati"]);
        assert_eq!(it.with("settings.saving.snapshotFiles", "count", "1"), "1 file");
        let theirs = Texts::of_the_community("fr", r#"{"command.resultsCount": "{{count}} résultat(s)"}"#);
        assert_eq!((results(&theirs, "1"), theirs.with("thesaurus.results", "count", "1")), ("1 résultat(s)".into(), "1 synonym".into()));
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

    #[test]
    fn a_file_is_of_a_day_of_the_calendar() {
        let today = Day::parse("2026-12-26").unwrap();
        let of = |texts: &Texts, (year, month, day, hour): (i64, u32, u32, u32)| {
            let at = DateTime { year, month, day, hour, minute: 0, second: 0 };
            texts.changed_on(u64::try_from(time::epoch(&at).unwrap() / 1000).unwrap(), today).to_string()
        };
        let (italian, english) = (Texts::new("it"), Texts::new("en"));
        let found = [(2026, 12, 26, 1), (2026, 12, 25, 23), (2026, 12, 24, 10), (2026, 12, 19, 10)].map(|at| of(&italian, at));
        assert_eq!(found, ["Oggi", "Ieri", "2 giorni fa", "19 dic"]);
        assert_eq!(of(&english, (2025, 1, 3, 10)), "Jan 3, 2025");
    }
}
