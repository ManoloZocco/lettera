//! Random cases for the oracle of the configuration (`bin/oracle_config.rs`): settings files of today
//! and from before, with missing fields, wrong types and unknown keys; mixes, sedi, snippets. With the
//! same seed it gives the same cases.

use serde_json::{json, Map, Value};

use crate::generate_md::{nasty_text, Rng};

/// The operations, one case each in turn; `load` comes up most.
const OPERATIONS: [&str; 10] =
    ["load", "location", "load", "ambient", "load", "import", "load", "stable", "snippets", "load"];

const SOUNDS: &[&str] = &[
    "none", "rain", "forest", "whitenoise", "pinknoise", "brownnoise", "rain-countryside", "rain-courtyard",
    "storm-balcony", "storm-distant", "fireplace-room", "fireplace-crackle", "stream-gentle", "stream-forest",
    "waves-steady", "waves-baltic", "cafe-crowded", "cafe-tokyo", "boh", "Rain", "",
];

const TYPING: &[&str] =
    &["none", "cherrymx", "cherry-mx-brown", "typewriter", "mechanical", "click", "topre", "", "Topre"];

const CHANNELS: &[&str] = &["rain", "storm", "fireplace", "stream", "waves", "cafe", "noise", "thunderdome"];

const NAMES: &[&str] = &[
    "Sera", "sera", " SERA ", "Mix 1", "mix 2", "Mix 3", "", "   ", "\u{a0}Notte\u{feff}", "\u{85}x", "İstanbul",
    "ΟΔΟΣ", "è", "e\u{301}", "🙂🙂", "a very long name that goes on and on and on past forty",
    "123456789012345678901234567890123456789🙂", "123456789012345678901234567890123456789 b",
];

const STRINGS: &[&str] = &[
    "", "it", "en", "/home/m/Scrittura", "/home/m/Scrittura/", "C:\\Users\\m\\Vault", "C:\\Users\\m\\Vault\\",
    "\\\\nas\\scritti", "/", "//", "\\", "/a\\b", "città/e\u{301}", "🙂", "20:00", "07:00", "25:99", "1.2.3",
    "__new__", " ", "\"<&>'", "a\u{2028}b",
];

fn string(r: &mut Rng) -> String {
    if r.one_in(8) {
        nasty_text(r, 3)
    } else {
        r.pick(STRINGS).to_owned()
    }
}

fn some<T>(r: &mut Rng, max: usize, mut make: impl FnMut(&mut Rng) -> T) -> Vec<T> {
    (0..r.up_to(max + 1)).map(|_| make(r)).collect()
}

/// A value of any type.
fn junk(r: &mut Rng) -> Value {
    match r.up_to(13) {
        0 => Value::Null,
        1 => json!(r.one_in(2)),
        2 => json!(0),
        3 => json!(r.up_to(50)),
        4 => json!(""),
        5 => json!(string(r)),
        6 => json!([]),
        7 => json!({}),
        8 => json!([string(r), 1, null]),
        9 => json!(-2.5),
        10 => json!("12"),
        11 => json!(" 0x1 "),
        _ => json!({ "a": { "b": [1, string(r)] } }),
    }
}

fn number(r: &mut Rng) -> Value {
    match r.up_to(8) {
        0 => json!(0),
        1 => json!(-(r.up_to(500) as i64)),
        2 => json!(r.up_to(100) as f64 / 7.0),
        3 => json!(1e21),
        4 => json!(1e-7),
        _ => json!(r.up_to(3000)),
    }
}

/// Some of the fields of an object, and now and then one of the wrong type.
fn record(r: &mut Rng, fields: Vec<(&str, Value)>) -> Value {
    let mut out = Map::new();
    for (key, value) in fields {
        if !r.one_in(8) {
            let value = if r.one_in(12) { junk(r) } else { value };
            out.insert(key.to_owned(), value);
        }
    }
    if r.one_in(10) {
        out.insert("x_nuovo".to_owned(), junk(r));
    }
    Value::Object(out)
}

fn volume(r: &mut Rng) -> Value {
    match r.up_to(8) {
        0 => json!(r.pick(&["0.8", " 1 ", "", "  ", "boh", "0x1", "Infinity", "1e-1", "-0", ".5"])),
        1 => json!(-1),
        2 => json!(3),
        3 => junk(r),
        4 => json!(r.pick(&[0.6, 0.604, 0.605, 0.61, 0.3])),
        _ => json!(r.up_to(101) as f64 / 100.0),
    }
}

fn channel_state(r: &mut Rng) -> Value {
    let fields = vec![("on", json!(r.one_in(2))), ("volume", volume(r)), ("variant", json!(r.pick(SOUNDS)))];
    record(r, fields)
}

/// A channel and one of its takes, mostly.
fn variant_of(r: &mut Rng, channel: &str) -> String {
    let own: &[&str] = match channel {
        "rain" => &["rain-countryside", "rain-courtyard"],
        "storm" => &["storm-balcony", "storm-distant"],
        "fireplace" => &["fireplace-room", "fireplace-crackle"],
        "stream" => &["stream-gentle", "stream-forest"],
        "waves" => &["waves-steady", "waves-baltic"],
        "cafe" => &["cafe-crowded", "cafe-tokyo"],
        _ => &["whitenoise", "pinknoise", "brownnoise"],
    };
    if r.one_in(5) {
        r.pick(SOUNDS).to_owned()
    } else {
        r.pick(own).to_owned()
    }
}

fn mix(r: &mut Rng) -> Value {
    if r.one_in(12) {
        return junk(r);
    }
    let mut out = Map::new();
    for &channel in CHANNELS {
        if r.one_in(2) {
            let mut state = channel_state(r);
            if let (Some(state), false) = (state.as_object_mut(), r.one_in(4)) {
                state.insert("variant".to_owned(), json!(variant_of(r, channel)));
            }
            out.insert(channel.to_owned(), if r.one_in(15) { junk(r) } else { state });
        }
    }
    Value::Object(out)
}

fn saved_mix(r: &mut Rng) -> Value {
    if r.one_in(12) {
        return junk(r);
    }
    let mut channels = Map::new();
    for &channel in CHANNELS {
        if r.one_in(3) {
            let variant = variant_of(r, channel);
            let fields = vec![("volume", volume(r)), ("variant", json!(variant))];
            channels.insert(channel.to_owned(), record(r, fields));
        }
    }
    let id = if r.one_in(8) { String::new() } else { format!("m{}", r.up_to(4)) };
    let fields = vec![("id", json!(id)), ("name", json!(r.pick(NAMES))), ("channels", Value::Object(channels))];
    record(r, fields)
}

fn saved_mixes(r: &mut Rng) -> Value {
    if r.one_in(12) {
        return junk(r);
    }
    let max = if r.one_in(30) { 30 } else { 4 };
    Value::Array(some(r, max, saved_mix))
}

fn recent(r: &mut Rng) -> Value {
    if r.one_in(10) {
        return junk(r);
    }
    let fields = vec![
        ("name", json!(string(r))),
        ("path", json!(string(r))),
        ("folderPath", json!(string(r))),
        ("lastOpened", json!("2026-08-02T00:00:00.000Z")),
    ];
    record(r, fields)
}

fn one_of(r: &mut Rng, choices: &[&str]) -> Value {
    if r.one_in(15) {
        json!(string(r))
    } else {
        json!(r.pick(choices))
    }
}

/// A value of the right type for a field, mostly.
fn field(r: &mut Rng, name: &str) -> Value {
    let spacing = ["compact", "normal", "airy"];
    match name {
        "themeMode" => one_of(
            r,
            &["auto", "light", "dark", "sepia", "paper", "nord", "dracula", "solarized-dark", "high-contrast-light",
              "high-contrast-dark"],
        ),
        "recentFiles" => Value::Array(some(r, 3, recent)),
        "pinnedFiles" => Value::Array(some(r, 3, |r| if r.one_in(10) { junk(r) } else { json!(string(r)) })),
        "fontFamily" => one_of(r, &["Literata", "Inter", "JetBrains Mono", "Special Elite", "system", "os:Garamond",
                                    "os:", "inter"]),
        "lineHeight" | "headingSpacing" | "paragraphSpacing" | "listSpacing" | "listItemSpacing" => {
            one_of(r, &spacing)
        }
        "editorWidth" => one_of(r, &["narrow", "normal", "wide", "full"]),
        "paragraphIndent" => one_of(r, &["none", "first-line"]),
        "accentColor" => one_of(r, &["blue", "purple", "green", "teal", "orange", "rose"]),
        "configLocation" => one_of(r, &["app", "vault"]),
        "exportPdfMargins" => one_of(r, &["narrow", "normal", "wide"]),
        "exportPdfLineSpacing" => one_of(r, &["single", "onePointFive", "double"]),
        "exportDocxStyle" => one_of(r, &["classic", "modern"]),
        "focusModeScope" => one_of(r, &["sentence", "paragraph", "line"]),
        "spellcheckLanguage" => one_of(r, &["disabled", "en", "it", "fr", "es", "de", "pt"]),
        "updateChannel" => one_of(r, &["stable", "beta", "dev"]),
        "typingSound" => one_of(r, TYPING),
        "sidebarFileView" => one_of(r, &["tree", "card"]),
        "distractionFreeBackground" => one_of(
            r,
            &["default", "warm-paper", "cool-night", "deep-ocean", "forest-mist", "sunset-glow", "pure-dark"],
        ),
        "ambientMix" => mix(r),
        "ambientMixes" => saved_mixes(r),
        "themeSchedule" => {
            let fields = vec![
                ("enabled", json!(r.one_in(2))),
                ("darkFrom", json!(string(r))),
                ("darkTo", json!("07:00")),
            ];
            record(r, fields)
        }
        "lastSeenVersion" => {
            if r.one_in(3) {
                Value::Null
            } else {
                json!(string(r))
            }
        }
        "backupFolder" | "vaultFolder" | "syncFolder" | "language" => json!(string(r)),
        "fontSize" | "editorZoom" | "dailyWordGoal" | "autoSaveInterval" | "backupInterval"
        | "exportPdfFontSizePt" | "pomodoroWorkDuration" | "pomodoroShortBreakDuration"
        | "pomodoroLongBreakDuration" | "pomodoroSessionsUntilLongBreak" | "typingVolume" | "ambientVolume"
        | "typewriterPosition" | "focusModeOpacity" | "sidebarWidth" | "distractionFreeFontSize"
        | "distractionFreeWidth" | "recentFilesLimit" => number(r),
        _ => json!(r.one_in(2)),
    }
}

/// The text of a value, sometimes with what `serde_json` cannot hold.
fn written(r: &mut Rng, value: &Value) -> String {
    let mut text = value.to_string();
    if r.one_in(6) {
        let extra = r.pick(&[
            "\"2\":1,\"b\":2,\"1\":3,\"01\":4,",
            "\"x\":\"\\ud800a\\udc00\\ud83d\\ude42\",",
            "\"\\udfff\":{\"\\ud800\":1e400},",
            "\"fontSize\":1e400,",
            "\"vaultFolder\":\"C:\\\\\\ud800\",",
            "\"__proto__\":{\"a\":1},",
            "\"constructor\":[-0,1E+2,1e21,123456789012345678901234567890],",
            "\"recentFiles\":[{\"path\":\"\\ud800\"},{\"path\":\"/ok\",\"9\":1,\"z\":\"\\udc00\"}],",
        ]);
        // A key written twice takes the last value: these go first only if nothing else has them.
        if text.len() > 2 && text.starts_with('{') {
            text.insert_str(1, extra);
        }
    }
    text
}

/// A settings file: a few fields or nearly all, unknown keys, what old versions wrote.
fn settings(r: &mut Rng, fields: &[&str]) -> String {
    let mut out = Map::new();
    let often = r.pick(&[2usize, 6, 20]);
    for &name in fields {
        if r.one_in(often) {
            let value = if r.one_in(14) { junk(r) } else { field(r, name) };
            out.insert(name.to_owned(), value);
        }
    }
    if r.one_in(3) {
        let value = if r.one_in(8) { junk(r) } else { json!(r.pick(SOUNDS)) };
        out.insert("ambientSound".to_owned(), value);
    }
    if r.one_in(4) {
        let value = if r.one_in(8) { junk(r) } else { json!(r.pick(TYPING)) };
        out.insert("typingSound".to_owned(), value);
    }
    if r.one_in(6) {
        out.insert("onboardingSeen".to_owned(), json!(true));
    }
    if r.one_in(8) {
        out.insert("futuro".to_owned(), json!({ "a": [junk(r), { "b": string(r) }] }));
    }
    if r.one_in(30) {
        out.insert(string(r), junk(r));
    }
    if r.one_in(5) {
        let version = r.pick(&["0", "1", "1", "2", "-1", "0.5", "\"1\"", "null"]);
        out.insert("version".to_owned(), serde_json::from_str(version).unwrap_or_default());
    }
    written(r, &Value::Object(out))
}

/// A small value, for the agreement between windows: few keys, so that two are often equal.
fn small(r: &mut Rng, depth: usize) -> String {
    match r.up_to(if depth > 2 { 4 } else { 6 }) {
        0 => r.pick(&["1", "1.0", "0", "-0", "1e400", "null", "true"]).to_owned(),
        1 => r.pick(&["\"a\"", "\"\\ud800\"", "\"\\ud83d\\ude42\"", "\"\\u0001\""]).to_owned(),
        2 | 3 => "2".to_owned(),
        4 => format!("[{}]", some(r, 3, |r| small(r, depth + 1)).join(",")),
        _ => {
            let keys = ["a", "b", "A", "1", "2", "10", "01", "è", "\\ue000", "\\ud83d\\ude42", "\\ud800", "__proto__"];
            let entries = some(r, 4, |r| format!("\"{}\":{}", r.pick(&keys), small(r, depth + 1)));
            format!("{{{}}}", entries.join(","))
        }
    }
}

/// Case `i` of `seed`. `fields` are the names of the settings.
pub fn case(seed: u64, i: u64, fields: &[&str]) -> Value {
    let r = &mut Rng::new(seed.wrapping_mul(0x0100_0000_01b3).wrapping_add(i));
    if i == 0 {
        return json!({ "op": "defaults" });
    }
    match OPERATIONS[(i % OPERATIONS.len() as u64) as usize] {
        "load" => {
            let first = (r.one_in(2)).then(|| settings(r, fields));
            json!({ "op": "load", "first": first, "second": settings(r, fields) })
        }
        "import" => json!({ "op": "import", "first": settings(r, fields), "incoming": settings(r, fields) }),
        "location" => {
            let prefix = r.pick(&[".lettera/", ".lettera-config/", ".lettera", "", "x/.lettera/", ".lettera//"]);
            let file = r.pick(&["settings.json", "keybindings.json", "snippets.json", "writing-stats.json",
                                "history/a.md", "segreti.json", ""]);
            json!({
                "op": "location",
                "from": r.pick(&["app", "vault"]),
                "to": r.pick(&["app", "vault"]),
                "appDir": string(r),
                "vault": if r.one_in(5) { String::new() } else { string(r) },
                "key": format!("{prefix}{file}"),
                "settings": settings(r, fields),
            })
        }
        "ambient" => {
            let mix = mix(r);
            let saved = saved_mixes(r);
            json!({
                "op": "ambient",
                "mix": written(r, &mix),
                "saved": saved.to_string(),
                "legacy": if r.one_in(6) { junk(r) } else { json!(r.pick(SOUNDS)) }.to_string(),
                "name": r.pick(NAMES),
                "base": r.pick(&["Mix", "mix", "Sera", ""]),
                "except": if r.one_in(2) { Value::Null } else { json!(format!("m{}", r.up_to(4))) },
                "pick": r.up_to(4),
            })
        }
        "stable" => {
            let (a, b) = (small(r, 0), small(r, 0));
            let same = r.one_in(3);
            json!({ "op": "stable", "a": a, "b": if same { a.clone() } else { b }, "c": small(r, 0) })
        }
        _ => {
            let triggers = [
                "", "a", "--sig", "a b", "a\u{a0}b", "a\u{85}b", "a\u{feff}", "🙂🙂🙂🙂🙂🙂🙂🙂🙂🙂",
                "🙂🙂🙂🙂🙂🙂🙂🙂🙂🙂a", "12345678901234567890", "123456789012345678901",
            ];
            let list = some(r, 4, |r| {
                let mut o = Map::new();
                if !r.one_in(5) {
                    o.insert("id".to_owned(), json!(format!("s{}", r.up_to(3))));
                }
                o.insert("trigger".to_owned(), json!(r.pick(&triggers)));
                o.insert("content".to_owned(), json!(string(r)));
                Value::Object(o)
            });
            let trigger = if r.one_in(5) { nasty_text(r, 2) } else { r.pick(&triggers).to_owned() };
            let exclude = if r.one_in(2) { Value::Null } else { json!(format!("s{}", r.up_to(3))) };
            json!({ "op": "snippets", "trigger": trigger, "list": Value::Array(list).to_string(), "exclude": exclude })
        }
    }
}
