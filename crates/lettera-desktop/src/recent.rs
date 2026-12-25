//! The files opened lately, that the settings keep.

use gpui::SharedString;
use lettera_config::settings::{RecentFile, Settings};
use lettera_project::date::DateTime;
use lettera_workspace::paths::{file_name, folder, is_in, moved};

use crate::texts::Texts;

const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// Now, in milliseconds since 1970.
pub fn now() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as i64)
}

/// As `Date.toISOString` writes it.
pub fn iso(ms: i64) -> String {
    let DateTime { year, month, day, hour, minute, second } = DateTime::from_utc_ms(ms);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{:03}Z", ms.rem_euclid(1000))
}

fn from_iso(text: &str) -> Option<i64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<u32>().ok();
    let at = DateTime {
        year: number(0, 4)?.into(),
        month: number(5, 7)?,
        day: number(8, 10)?,
        hour: number(11, 13)?,
        minute: number(14, 16)?,
        second: number(17, 19)?,
    };
    Some(at.utc_ms())
}

/// Puts a file at the top of the list.
pub fn add(settings: &mut Settings, path: &str, now: i64) {
    let limit = settings.recent_files_limit.max(1.) as usize;
    let recent = &mut settings.recent_files;
    let old = recent.iter().position(|file| file.path == path).map(|at| recent.remove(at));
    recent.insert(0, RecentFile {
        name: Some(file_name(path).into()),
        path: path.into(),
        folder_path: Some(folder(path).into()),
        last_opened: Some(iso(now)),
        extra: old.map(|old| old.extra).unwrap_or_default(),
    });
    recent.truncate(limit);
}

/// Follows a file, or a folder, that has a new path.
pub fn rename(settings: &mut Settings, old: &str, new: &str) {
    for file in &mut settings.recent_files {
        if let Some(path) = moved(&file.path, old, new) {
            file.name = Some(file_name(&path).into());
            file.folder_path = Some(folder(&path).into());
            file.path = path;
        }
    }
    for path in &mut settings.pinned_files {
        if let Some(new) = moved(path, old, new) {
            *path = new;
        }
    }
}

/// Forgets a file, or what was in a folder, that is no more there.
pub fn forget(settings: &mut Settings, path: &str) {
    settings.recent_files.retain(|file| !is_in(&file.path, path));
    settings.pinned_files.retain(|file| !is_in(file, path));
}

/// How long ago a file was opened, in words.
pub fn ago(file: &RecentFile, now: i64, texts: &Texts) -> SharedString {
    let Some(then) = file.last_opened.as_deref().and_then(from_iso) else { return SharedString::default() };
    let past = (now - then).max(0);
    let (key, count) = match past {
        _ if past < MINUTE => ("now", 0),
        _ if past < HOUR => ("minutesAgo", past / MINUTE),
        _ if past < DAY => ("hoursAgo", past / HOUR),
        _ if past < 2 * DAY => ("yesterday", 1),
        _ if past < 7 * DAY => ("daysAgo", past / DAY),
        _ if past < 14 * DAY => ("weeksAgo", 1),
        _ => ("weeksAgoPlural", past / (7 * DAY)),
    };
    texts.with(&format!("start.timeAgo.{key}"), "count", &count.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_opened_is_the_first_and_once() {
        let mut settings = Settings { recent_files_limit: 2., ..Settings::default() };
        for (path, at) in [("/a/uno.md", 0), ("/a/due.md", 1), ("/a/uno.md", 2)] {
            add(&mut settings, path, at);
        }
        let paths = |settings: &Settings| settings.recent_files.iter().map(|f| f.path.clone()).collect::<Vec<_>>();
        assert_eq!(paths(&settings), ["/a/uno.md", "/a/due.md"]);
        add(&mut settings, "/tre.md", 3);
        assert_eq!(paths(&settings), ["/tre.md", "/a/uno.md"]);

        settings.pinned_files = vec!["/a/uno.md".into(), "/altro.md".into()];
        rename(&mut settings, "/a", "/b");
        let file = &settings.recent_files[1];
        assert_eq!((file.path.as_str(), file.folder_path.as_deref()), ("/b/uno.md", Some("/b")));
        assert_eq!(settings.pinned_files, ["/b/uno.md", "/altro.md"]);
    }

    #[test]
    fn dates_are_those_of_todays_app() {
        assert_eq!(iso(1_798_084_628_233), "2026-12-24T03:57:08.233Z");
        assert_eq!(from_iso("2026-12-24T03:57:08.233Z"), Some(1_798_084_628_000));
        assert_eq!(from_iso("ieri"), None);
    }

    #[test]
    fn how_long_ago() {
        let texts = Texts::new("it");
        let now = 1_798_084_628_000;
        let file = |past: i64| RecentFile { last_opened: Some(iso(now - past)), ..RecentFile::default() };
        for (past, words) in [
            (30_000, "Adesso"),
            (5 * MINUTE, "5 min fa"),
            (3 * HOUR, "3 ore fa"),
            (30 * HOUR, "Ieri"),
            (3 * DAY, "3 giorni fa"),
            (8 * DAY, "1 settimana fa"),
            (30 * DAY, "4 settimane fa"),
        ] {
            assert_eq!(ago(&file(past), now, &texts), words);
        }
        assert_eq!(ago(&RecentFile::default(), now, &texts), "");
    }
}
