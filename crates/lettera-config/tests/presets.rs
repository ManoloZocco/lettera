#![allow(clippy::unwrap_used)]

use lettera_config::file::OpenedList;
use lettera_config::{json, presets, Json, Names};

#[test]
fn the_looks_of_the_cards_come_back_as_they_were() {
    let text = r#"[{"id":"a","name":"Notte","settings":{"fontSize":20,"nuovo":true},"altro":1},{"name":3},{"name":"Senza"}]"#;
    let OpenedList::Read { entries, .. } = presets::open(Some(text), &mut Names::default()) else { panic!() };
    assert_eq!(entries.len(), 1);
    let (Json::Array(written), Json::Array(expected)) = (json::parse(&presets::to_json(&entries)).unwrap(), json::parse(text).unwrap()) else {
        panic!()
    };
    assert_eq!(written[0], expected[0]);
}
