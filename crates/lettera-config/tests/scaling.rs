//! The time of every function that goes through a text or a list, at a size and at four times it: it
//! has to grow like the size. `cargo test --release -p lettera-config --test scaling -- --nocapture`
//! prints the times.

#![allow(clippy::unwrap_used)]

use std::hint::black_box;
use std::time::Instant;

use lettera_config::ambient::{self, Mix, SavedMix};
use lettera_config::json::{self, Json};
use lettera_config::settings::Settings;
use lettera_config::{file, snippets, sync, Names, Object, Text};

/// The shortest of a few runs, in seconds.
fn time(run: &dyn Fn()) -> f64 {
    (0..7)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64()
        })
        .fold(f64::INFINITY, f64::min)
}

/// `make(n)` prepares an input of size `n` and gives what to time on it. A linear function takes
/// about 4 times as long on `4n`, a quadratic one 16 times.
fn linear(name: &str, n: usize, make: impl Fn(usize) -> Box<dyn Fn()>) {
    let (small, large) = (make(n), make(4 * n));
    let mut ratio = f64::INFINITY;
    // Other tests run at the same time: a second try before saying it does not scale.
    for _ in 0..3 {
        let (a, b) = (time(&*small), time(&*large));
        println!("{name:22} n={n:7}  {:9.3} ms  4n {:9.3} ms  x{:.1}", a * 1e3, b * 1e3, b / a);
        ratio = ratio.min(b / a);
        if ratio < 10.0 {
            return;
        }
    }
    panic!("{name}: {ratio:.1} times as long for 4 times the input");
}

fn keys(n: usize) -> Object {
    let body: Vec<String> = (0..n).map(|i| format!("\"k{i}\":\"v\"")).collect();
    match json::parse(&format!("{{{}}}", body.join(","))).unwrap() {
        Json::Object(o) => o,
        _ => unreachable!(),
    }
}

#[test]
fn settings_grow_with_their_keys_and_lists() {
    linear("migrate and apply", 4_000, |n| {
        let patch = keys(n);
        Box::new(move || {
            let mut settings = Settings::default();
            settings.apply(&patch, &mut String::new);
            settings.apply(&patch, &mut String::new);
            black_box(settings.to_json());
        })
    });
    linear("lists", 4_000, |n| {
        let recent = vec![r#"{"path":"/a","name":"a"}"#; n].join(",");
        let pinned = vec!["\"/a\""; n].join(",");
        let mixes = vec![r#"{"name":""}"#; n].join(",");
        let text = format!(r#"{{"recentFiles":[{recent}],"pinnedFiles":[{pinned}],"ambientMixes":[{mixes}]}}"#);
        Box::new(move || {
            let file::Opened::Read { object, .. } = file::open("settings.json", Some(&text), &mut Names::default())
            else {
                unreachable!()
            };
            let mut settings = Settings::default();
            settings.import(&object, &mut String::new);
            black_box(settings.to_json());
        })
    });
    linear("stable json", 4_000, |n| {
        let value = Json::Object(keys(n));
        Box::new(move || {
            black_box(sync::stable_json(&value));
        })
    });
}

#[test]
fn the_mixer_shortcuts_and_snippets_grow_with_their_length() {
    linear("mix names", 4_000, |n| {
        let saved: Vec<SavedMix> = (1..=n)
            .map(|i| SavedMix {
                id: Text::Utf8(i.to_string()),
                name: Text::Utf8(format!("Mix {i}")),
                channels: Default::default(),
            })
            .collect();
        Box::new(move || {
            black_box(ambient::next_name(&saved, "Mix"));
            black_box(ambient::validate_name("x", &saved, None));
            black_box(ambient::find_active(&Mix::default(), &saved));
        })
    });
    linear("shortcuts", 4_000, |n| {
        let text = json::Json::Object(keys(n)).to_pretty();
        Box::new(move || {
            black_box(file::open_keybindings(Some(&text), &mut Names::default()));
        })
    });
    linear("snippets", 4_000, |n| {
        let text = format!("[{}]", vec![r#"{"id":"1","trigger":"a","content":"b"}"#; n].join(","));
        Box::new(move || {
            let opened = snippets::open(Some(&text), &mut Names::default());
            let file::OpenedList::Read { entries, .. } = opened else { unreachable!() };
            black_box(snippets::to_json(&entries));
        })
    });
}
