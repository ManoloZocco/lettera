//! The decision on a file that was read, the shortcuts and the snippets.

#![allow(clippy::unwrap_used)]

use lettera_config::file::{self, Opened, OpenedList};
use lettera_config::{snippets, Names};

fn open(text: Option<&str>) -> Opened {
    file::open("settings.json", text, &mut Names::default())
}

#[test]
fn a_missing_file_is_missing() {
    assert_eq!(open(None), Opened::Missing);
}

#[test]
fn an_old_file_is_copied_before_being_written_and_never_over_a_copy() {
    let mut taken = Names::default();
    taken.take("Settings.v0.json");
    let Opened::Read { object, backup } = file::open("settings.json", Some("{}"), &mut taken) else {
        panic!("not read")
    };
    assert_eq!(backup.as_deref(), Some("settings.v0_1.json"));
    assert!(object.get("version").is_some());
    let Opened::Read { backup, .. } = open(Some(r#"{"version":1}"#)) else { panic!("not read") };
    assert_eq!(backup, None);
}

#[test]
fn an_unreadable_file_never_gives_anything_to_write() {
    let deep = format!("{{\"a\":{}{}}}", "[".repeat(600), "]".repeat(600));
    for text in ["", "{", "[1]", "null", "\"a\"", "\u{feff}{}", "{\"a\":1,}", deep.as_str()] {
        let aside = "lettera-settings.broken.json".to_owned();
        let opened = file::open("lettera-settings.json", Some(text), &mut Names::default());
        assert_eq!(opened, Opened::Unreadable { aside }, "{text}");
    }
}

#[test]
fn a_newer_file_is_read_and_not_written() {
    let Opened::Newer { version, object } = open(Some(r#"{"version":7,"fontSize":20}"#)) else { panic!("not newer") };
    assert_eq!(version, 7);
    assert!(object.get("fontSize").is_some());
}

#[test]
fn a_wrong_shortcut_is_skipped_and_the_file_is_copied() {
    let text = r#"{"file.save":"Mod+S","file.new":3,"edit.find":"Mod+F"}"#;
    let OpenedList::Read { entries, skipped, backup } =
        file::open_keybindings(Some(text), &mut Names::default())
    else {
        panic!("not read")
    };
    assert_eq!(skipped, ["file.new"]);
    assert_eq!(backup.as_deref(), Some("keybindings.broken.json"));
    assert_eq!(
        file::keybindings_to_json(&entries),
        "{\n  \"file.save\": \"Mod+S\",\n  \"edit.find\": \"Mod+F\"\n}"
    );
    let unreadable = OpenedList::Unreadable { aside: "keybindings.broken.json".into() };
    assert_eq!(file::open_keybindings(Some("[]"), &mut Names::default()), unreadable);
}

#[test]
fn wrong_snippets_are_skipped_and_unknown_keys_kept() {
    let text = r#"[{"id":"1","trigger":"--sig","content":"M.","label":"Firma","nuovo":true},
                   {"trigger":5,"content":"x"},null]"#;
    let OpenedList::Read { entries, skipped, backup } = snippets::open(Some(text), &mut Names::default()) else {
        panic!("not read")
    };
    assert_eq!(skipped, ["1", "2"]);
    assert_eq!(backup.as_deref(), Some("snippets.broken.json"));
    assert!(snippets::to_json(&entries).contains("\"nuovo\": true"));
    let OpenedList::Read { entries: again, backup, .. } =
        snippets::open(Some(&snippets::to_json(&entries)), &mut Names::default())
    else {
        panic!("not read")
    };
    assert_eq!((again, backup), (entries, None));
}

#[test]
fn a_trigger_is_short_without_spaces_and_unique() {
    assert!(snippets::is_valid_trigger("--sig"));
    assert!(snippets::is_valid_trigger(&"🙂".repeat(10)));
    for wrong in ["", "a b", "a\u{a0}b", &"a".repeat(21), &"🙂".repeat(11)] {
        assert!(!snippets::is_valid_trigger(wrong), "{wrong}");
    }
    let OpenedList::Read { entries, .. } =
        snippets::open(Some(r#"[{"id":"1","trigger":"a","content":""}]"#), &mut Names::default())
    else {
        panic!("not read")
    };
    assert!(!snippets::is_trigger_unique("a", &entries, None));
    assert!(snippets::is_trigger_unique("a", &entries, Some("1")));
    assert!(snippets::is_trigger_unique("b", &entries, None));
}
