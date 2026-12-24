//! The cases of `src/lib/backup.test.ts`, and what has no case there.

#![allow(clippy::unwrap_used)]

use lettera_project::backup::{
    incremental_plan, parse_manifest, parse_snapshot_name, snapshot_name, snapshots_to_purge, unique_names, Names, Action,
    Candidate, Manifest, ManifestFile,
};
use lettera_project::date::DateTime;
use lettera_project::Error;

const DAY: i64 = 24 * 60 * 60 * 1000;

fn utc(at: &DateTime) -> Option<i64> {
    Some(at.utc_ms())
}

fn manifest(files: &[(&str, f64, f64)]) -> Manifest {
    Manifest {
        created_at: Some("2026-09-05T12:00:00.000Z".to_owned()),
        files: files
            .iter()
            .map(|&(key, size, modified_at)| ManifestFile {
                name: Some(key.to_owned()),
                original_path: Some(format!("/home/m/Scrittura/{key}")),
                key: Some(key.to_owned()),
                size: Some(size),
                modified_at: Some(modified_at),
                source: Some("vault".to_owned()),
                ..ManifestFile::default()
            })
            .collect(),
        ..Manifest::default()
    }
}

fn plan(files: &[(&str, f64, f64)], previous: Option<&Manifest>) -> Vec<(String, Action)> {
    let files: Vec<Candidate> = files
        .iter()
        .map(|&(key, size, modified_at)| Candidate { key: key.to_owned(), size, modified_at })
        .collect();
    incremental_plan(&files, previous).into_iter().map(|s| (s.key, s.action)).collect()
}

fn step(key: &str, action: Action) -> (String, Action) {
    (key.to_owned(), action)
}

#[test]
fn copies_everything_when_there_is_no_previous_snapshot() {
    let got = plan(&[("uno.md", 100.0, 1000.0), ("capitoli/due.md", 200.0, 2000.0)], None);
    assert_eq!(got, [step("uno.md", Action::Copy), step("capitoli/due.md", Action::Copy)]);
}

#[test]
fn links_what_has_not_moved_and_copies_what_has() {
    let previous = manifest(&[("uno.md", 100.0, 1000.0), ("due.md", 200.0, 2000.0)]);
    let got = plan(&[("uno.md", 100.0, 1000.0), ("due.md", 260.0, 9000.0), ("tre.md", 50.0, 9000.0)], Some(&previous));
    assert_eq!(got, [step("uno.md", Action::Link), step("due.md", Action::Copy), step("tre.md", Action::Copy)]);
}

#[test]
fn copies_a_file_whose_size_is_the_same_but_whose_mtime_moved() {
    let previous = manifest(&[("uno.md", 100.0, 1000.0)]);
    assert_eq!(plan(&[("uno.md", 100.0, 5000.0)], Some(&previous)), [step("uno.md", Action::Copy)]);
}

#[test]
fn copies_everything_against_a_snapshot_from_before_the_manifest_carried_keys() {
    let legacy = parse_manifest(
        r#"{"createdAt":"2026-09-05T12:00:00.000Z","files":[{"name":"uno.md","originalPath":"/home/m/uno.md"}]}"#,
    )
    .unwrap()
    .unwrap();
    assert_eq!(plan(&[("uno.md", 100.0, 1000.0)], Some(&legacy)), [step("uno.md", Action::Copy)]);
}

#[test]
fn says_nothing_about_files_the_previous_snapshot_holds_and_the_vault_no_longer_does() {
    let previous = manifest(&[("uno.md", 100.0, 1000.0), ("cancellato.md", 10.0, 10.0)]);
    assert_eq!(plan(&[("uno.md", 100.0, 1000.0)], Some(&previous)), [step("uno.md", Action::Link)]);
}

#[test]
fn reads_a_snapshot_directory_name() {
    assert_eq!(parse_snapshot_name("2026-09-05_1432").map(|d| d.hour), Some(14));
}

#[test]
fn ignores_anything_else() {
    for name in ["ospiti", "lettera-manifest.json", "2026-09-05_1432 ", "2026-09-05_143", "٢٠٢٦-09-05_1432", ""] {
        assert_eq!(parse_snapshot_name(name), None, "{name}");
    }
}

#[test]
fn a_snapshot_name_goes_and_comes_back() {
    let at = DateTime { year: 2026, month: 9, day: 5, hour: 4, minute: 7, second: 0 };
    assert_eq!(snapshot_name(&at), "2026-09-05_0407");
    assert_eq!(parse_snapshot_name(&snapshot_name(&at)), Some(at));
}

#[test]
fn keeps_two_files_with_the_same_name_apart() {
    assert_eq!(unique_names(&["/a/readme.md", "/b/readme.md", "/c/altro.md"], "", &mut Names::default()), ["readme.md", "readme_1.md", "altro.md"]);
    assert_eq!(unique_names(&["a/.env", "b\\.env", "c/LEGGIMI", "d/LEGGIMI"], "", &mut Names::default()), [".env", ".env_1", "LEGGIMI", "LEGGIMI_1"]);
    // A defect of the app, kept: the name made for the second is that of the third.
    assert_eq!(unique_names(&["x/a.md", "y/a.md", "z/a_1.md"], "", &mut Names::default()), ["a.md", "a_1.md", "a_1_1.md"]);
}

#[test]
fn keeps_recent_snapshots() {
    let now = 1_800_000_000_000;
    let name = snapshot_name(&DateTime::from_utc_ms(now));
    assert!(snapshots_to_purge(&[name], now, utc).is_empty());
}

#[test]
fn drops_one_that_is_both_old_and_beyond_the_newest_fifty() {
    let now = 1_800_000_000_000;
    let names: Vec<String> = (0..60).map(|i| snapshot_name(&DateTime::from_utc_ms(now - (40 + i) * DAY))).collect();
    assert_eq!(snapshots_to_purge(&names, now, utc), names[50..]);
}

#[test]
fn a_time_that_the_clock_skips_is_never_deleted() {
    let now = 1_800_000_000_000;
    let names: Vec<String> = (0..60).map(|i| snapshot_name(&DateTime::from_utc_ms(now - (40 + i) * DAY))).collect();
    let skipped = parse_snapshot_name(&names[55]).unwrap();
    let purged = snapshots_to_purge(&names, now, |at| (*at != skipped).then(|| at.utc_ms()));
    assert!(!purged.contains(&names[55]));
    // Fifty-nine snapshots are left, of which the newest fifty stay.
    assert_eq!(purged.len(), 9);
}

#[test]
fn a_manifest_keeps_what_it_does_not_know() {
    let text = "{\n  \"createdAt\": \"x\",\n  \"files\": [\n    {\n      \"name\": \"a.md\",\n      \
                \"originalPath\": \"/a.md\",\n      \"size\": \"ten\",\n      \"colour\": [\n        1\n      ]\n    }\n  ],\n  \
                \"basedOn\": \"2026-09-05_1432\",\n  \"note\": {}\n}";
    let read = parse_manifest(text).unwrap().unwrap();
    assert_eq!(read.files[0].size, None);
    assert_eq!(read.to_json(), text);
}

#[test]
fn a_manifest_that_is_not_one() {
    assert_eq!(parse_manifest("null"), Ok(None));
    assert_eq!(parse_manifest("5"), Ok(Some(Manifest::default())));
    assert_eq!(parse_manifest("{\"files\":5}"), Err(Error::NotAList("files")));
    assert_eq!(parse_manifest("{\"files\":[null]}"), Err(Error::NotAList("files")));
    assert_eq!(parse_manifest("{\"files\":{}}"), Err(Error::NotAList("files")));
    assert!(parse_manifest("{\"files\":").is_err());
    // Nothing is known of the files that have no size: they are copied again.
    for text in ["{}", "{\"files\":[{\"key\":\"a.md\"}]}"] {
        let manifest = parse_manifest(text).unwrap();
        assert!(manifest.unwrap().files.iter().all(|file| file.size.is_none()), "{text}");
    }
}

#[test]
fn guests_and_unsaved_documents_stay_off_the_files_already_in_the_snapshot() {
    let mut names = Names::default();
    names.take("ospiti/Nota.md");
    names.take("scratch_Untitled.md");
    assert_eq!(unique_names(&["/x/nota.md"], "ospiti/", &mut names), ["ospiti/nota_1.md"]);
    assert_eq!(names.unique("scratch_Untitled.md"), "scratch_Untitled_1.md");
    assert_eq!(names.unique("scratch_Untitled.md"), "scratch_Untitled_2.md");
    assert_eq!(names.unique("SCRATCH_untitled.md"), "SCRATCH_untitled_3.md");
}
