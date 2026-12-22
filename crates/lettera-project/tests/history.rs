//! The cases of `src/lib/history.test.ts`.

#![allow(clippy::unwrap_used)]

use lettera_project::date::DateTime;
use lettera_project::history::{
    changed_chars, history_dir, is_valid_vault_key, parse_version_name, should_write_version, split_frontmatter,
    version_name, versions_to_purge, VersionCheck, CHANGE_THRESHOLD_CHARS, IDLE_BEFORE_VERSION_MS,
};

const HOUR: i64 = 60 * 60 * 1000;
const DAY: i64 = 24 * HOUR;

fn utc(at: &DateTime) -> Option<i64> {
    Some(at.utc_ms())
}

fn moment(hour: u32, minute: u32, second: u32) -> DateTime {
    DateTime { year: 2026, month: 9, day: 5, hour, minute, second }
}

/// What `restoredVersionContent` gives, with the HTML of the Markdown reader.
fn restored(markdown: &str) -> (Option<String>, String) {
    let (frontmatter, body) = split_frontmatter(markdown);
    let html = lettera_formats::markdown::to_unsanitized_html(body).unwrap();
    (frontmatter, html.trim().to_owned())
}

#[test]
fn the_frontmatter_stays_frontmatter() {
    let (frontmatter, html) = restored("---\ntitle: Prova\ntags: [a, b]\n---\n\nTesto\n");
    assert_eq!(frontmatter.as_deref(), Some("---\ntitle: Prova\ntags: [a, b]\n---"));
    assert_eq!(html, "<p>Testo</p>");
}

#[test]
fn a_version_without_frontmatter_does_not_make_one_up() {
    assert_eq!(restored("Testo\n"), (None, "<p>Testo</p>".to_owned()));
}

#[test]
fn the_edges_of_a_frontmatter() {
    assert_eq!(split_frontmatter("---\r\na\r\n---\r\nb"), (Some("---\na\n---".to_owned()), "b"));
    assert_eq!(split_frontmatter("---\n\n---"), (Some("---\n\n---".to_owned()), ""));
    assert_eq!(split_frontmatter("---\n---\n"), (None, "---\n---\n"));
    assert_eq!(split_frontmatter("---\na\n---xyz"), (Some("---\na\n---".to_owned()), "xyz"));
    assert_eq!(split_frontmatter(" ---\na\n---"), (None, " ---\na\n---"));
}

#[test]
fn gives_each_document_its_own_folder_under_the_vault() {
    assert_eq!(history_dir("capitoli/uno.md").as_deref(), Some(".lettera/history/capitoli/uno.md"));
}

#[test]
fn refuses_a_key_that_would_climb_out_of_the_vault() {
    for key in ["../fuori.md", "/etc/passwd", "", "a//b", "a/.", "C:/x", "é:x", "a\\b", "a\0", "a/"] {
        assert_eq!(history_dir(key), None, "{key:?}");
    }
    assert!(is_valid_vault_key(&"é".repeat(1024)));
    assert!(!is_valid_vault_key(&"é".repeat(1025)));
}

#[test]
fn round_trips_a_moment() {
    let at = moment(14, 32, 7);
    assert_eq!(version_name(&at), "2026-09-05_143207.md");
    assert_eq!(parse_version_name(&version_name(&at)), Some(at));
}

#[test]
fn sorts_chronologically_as_plain_strings() {
    let mut names = [version_name(&moment(14, 0, 0)), version_name(&moment(9, 0, 0))];
    names.sort();
    assert_eq!(names, [version_name(&moment(9, 0, 0)), version_name(&moment(14, 0, 0))]);
}

#[test]
fn ignores_anything_that_is_not_a_version() {
    for name in [
        "uno.md",
        "lettera-manifest.json",
        "2026-13-45_999999.md",
        "2026-02-31_000000.md",
        "0050-01-01_000000.md",
        "2026-09-05_143207.",
        "2026-09-05_143207.m2",
        "2026-09-05_143207.md\n",
    ] {
        assert_eq!(parse_version_name(name), None, "{name:?}");
    }
    assert!(parse_version_name("2024-02-29_235959.TXT").is_some());
}

#[test]
fn is_zero_for_an_untouched_text() {
    assert_eq!(changed_chars("Una riga", "Una riga"), 0);
}

#[test]
fn counts_what_was_added_or_removed() {
    assert_eq!(changed_chars("Una riga", "Una riga lunga"), 6);
    assert_eq!(changed_chars("Una riga lunga", "Una riga"), 6);
    // UTF-16 units.
    assert_eq!(changed_chars("", "🙂"), 2);
}

#[test]
fn still_notices_an_edit_that_keeps_the_length() {
    assert_eq!(changed_chars("gatto", "gatti"), 1);
}

const NOW: i64 = 1_800_000_000_000;

fn check(last_version_at: Option<i64>, last_change_at: i64, changed_chars: usize) -> bool {
    should_write_version(VersionCheck { last_version_at, last_change_at, changed_chars, now: NOW })
}

#[test]
fn keeps_a_document_that_has_been_still_for_a_minute() {
    assert!(check(None, NOW - IDLE_BEFORE_VERSION_MS, 12));
}

#[test]
fn does_not_write_while_the_writing_is_still_happening() {
    assert!(!check(None, NOW - 2000, 12));
}

#[test]
fn writes_straight_away_when_the_document_moved_a_lot() {
    assert!(check(Some(NOW - HOUR), NOW - 500, CHANGE_THRESHOLD_CHARS));
}

#[test]
fn has_nothing_to_keep_when_nothing_changed() {
    assert!(!check(Some(NOW - HOUR), NOW - HOUR, 0));
}

#[test]
fn does_not_write_the_same_state_twice() {
    assert!(!check(Some(NOW - 1000), NOW - 5000, 800));
}

/// 2026-09-05 12:00 UTC.
fn noon() -> i64 {
    moment(12, 0, 0).utc_ms()
}

fn name_at(age: i64) -> String {
    version_name(&DateTime::from_utc_ms(noon() - age))
}

fn purge(names: &[String]) -> Vec<String> {
    versions_to_purge(names, noon(), utc)
}

#[test]
fn keeps_everything_from_the_last_day() {
    assert!(purge(&[name_at(5 * 60 * 1000), name_at(30 * 60 * 1000), name_at(2 * HOUR), name_at(20 * HOUR)]).is_empty());
}

#[test]
fn thins_the_first_week_down_to_one_an_hour() {
    let base = 2 * DAY + 5 * 60 * 1000;
    let names = [name_at(base), name_at(base + 10 * 60 * 1000), name_at(base + 20 * 60 * 1000)];
    let purged = purge(&names);
    assert_eq!(purged.len(), 2);
    assert!(!purged.contains(&names[0]));
}

#[test]
fn thins_the_rest_of_the_month_down_to_one_a_day() {
    let base = 10 * DAY + HOUR;
    let names = [name_at(base), name_at(base + 3 * HOUR), name_at(base + 6 * HOUR)];
    let purged = purge(&names);
    assert_eq!(purged.len(), 2);
    assert!(!purged.contains(&names[0]));
}

#[test]
fn drops_everything_older_than_a_month() {
    let old = name_at(31 * DAY);
    assert_eq!(purge(std::slice::from_ref(&old)), [old]);
}

#[test]
fn leaves_files_that_are_not_versions_alone() {
    assert!(purge(&["appunti.md".to_owned(), "lettera-manifest.json".to_owned()]).is_empty());
}

#[test]
fn a_version_at_a_time_that_the_clock_skips_is_never_deleted() {
    let old = name_at(40 * DAY);
    assert!(versions_to_purge(&[old], noon(), |_| None).is_empty());
}
