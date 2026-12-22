//! The cases of `src/lib/settings-sync.test.ts`.

#![allow(clippy::unwrap_used)]

use std::collections::VecDeque;

use lettera_config::json::{parse, Json};
use lettera_config::sync::{stable_json, SettingsSync};

fn json(text: &str) -> Json {
    parse(text).unwrap()
}

#[test]
fn ignores_the_order_of_keys_at_every_depth() {
    assert_eq!(
        stable_json(&json(r#"{"a":1,"b":{"c":2,"d":[1,{"e":3,"f":4}]}}"#)),
        stable_json(&json(r#"{"b":{"d":[1,{"f":4,"e":3}],"c":2},"a":1}"#)),
    );
    assert_ne!(stable_json(&json(r#"{"a":1}"#)), stable_json(&json(r#"{"a":2}"#)));
}

#[test]
fn writes_as_json_stringify_does() {
    let value = json(r#"{"b":[],"a":{},"10":1,"2":1e400,"é":"\ud800","z":-0}"#);
    assert_eq!(stable_json(&value), r#"{"2":null,"10":1,"a":{},"b":[],"z":0,"é":"\ud800"}"#);
}

#[test]
fn ignores_settings_identical_to_the_ones_in_force() {
    let mut sync = SettingsSync::default();
    assert!(!sync.receive(&json(r#"{"theme":"dark","volume":0.5}"#), &json(r#"{"volume":0.5,"theme":"dark"}"#)));
}

#[test]
fn applies_different_settings_and_does_not_send_them_back() {
    let mut sync = SettingsSync::default();
    let incoming = json(r#"{"theme":"dark","volume":0.5}"#);
    assert!(sync.receive(&incoming, &json(r#"{"theme":"light","volume":0.5}"#)));
    assert!(!sync.should_broadcast(&json(r#"{"volume":0.5,"theme":"dark"}"#)));
}

#[test]
fn still_sends_a_real_change_made_here_afterwards() {
    let mut sync = SettingsSync::default();
    sync.receive(&json(r#"{"theme":"dark"}"#), &json(r#"{"theme":"light"}"#));
    assert!(sync.should_broadcast(&json(r#"{"theme":"sepia"}"#)));
}

#[test]
fn two_windows_with_listeners_registered_several_times_settle() {
    const LISTENERS: usize = 3;
    let mut windows = [(json(r#"{"theme":"dark"}"#), SettingsSync::default()), (
        json(r#"{"theme":"light"}"#),
        SettingsSync::default(),
    )];
    let mut queue: VecDeque<(usize, Json)> = VecDeque::new();
    let changed = |from: usize, windows: &[(Json, SettingsSync); 2], queue: &mut VecDeque<(usize, Json)>| {
        for _ in 0..LISTENERS {
            let (settings, sync) = &windows[from];
            if sync.should_broadcast(settings) {
                queue.push_back((1 - from, settings.clone()));
            }
        }
    };
    let mut messages = 0;
    changed(0, &windows, &mut queue);
    while let Some((to, settings)) = queue.pop_front() {
        messages += 1;
        assert!(messages < 10);
        for _ in 0..LISTENERS {
            let (current, sync) = &mut windows[to];
            if sync.receive(&settings, current) {
                *current = settings.clone();
                changed(to, &windows, &mut queue);
            }
        }
    }
    assert_eq!(windows[1].0, json(r#"{"theme":"dark"}"#));
}
