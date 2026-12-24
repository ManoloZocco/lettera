//! Random cases for the oracle of `lettera-lang` (`bin/oracle_lang.rs`): documents, texts, statistics files and
//! sessions. With the same seed it gives the same cases.
//!
//! Each case is the JSON that both sides get. A statistics file that lacks a required field, or has a value of
//! the wrong type, is marked with `"broken": true`: the Rust side has to refuse it.

use lettera_lang::date::Day;
use lettera_model::{to_json, Node, NodeType};
use serde_json::{json, Map, Value};

use crate::generate_md::{document, Rng};

const PIECES: &[&str] = &[
    "casa", "Gatto", "gatto", "il", "è", "perché", "Però", "the", "and", "dog", "c", "d", "xx", "ab", "stata",
    "l'albero", "dell’amico", "perche\u{301}", "e\u{300}", "\u{301}", "cafe\u{301}", "ÈÉÀ", "naïve", "İstanbul",
    "ΟΔΟΣ", "Σ", "ΣΟΦΟΣ.", "ß", "ﬁne", "日本語", "Привет", "١٢٣", "Ⅻ", "½", "²", "3,14", "2024", "🙂",
    "👨‍👩‍👧", "🇮🇹", "𝔸", "𝔸𝔹", "\u{10d40}\u{10d41}", "\u{105c0}\u{105c1}", "\u{31350}\u{31351}", "\u{1fae9}",
    "\u{e000}\u{e001}", "\u{10ffff}", "«ciao»", "—Ciao—", "“due”", "‘uno’", "a–b", "a-b", "a_b", "don't", "...",
    "!?", "(", ")", "#", "€", "§", "\0", "\u{ad}ab", "ab\u{200d}cd",
];

const SPACES: &[&str] = &[
    " ", " ", " ", " ", " ", "  ", "\t", "\n", "\r\n", "\u{a0}", "\u{2003}", "\u{feff}", "\u{85}", "\u{200b}",
    "\u{180e}", "\u{3000}", "\u{2028}", "\u{2029}", "\u{202f}", "\u{205f}", "\u{1680}", "\u{b}", "\u{c}", "\u{1c}",
    "",
];

fn text(r: &mut Rng, pieces: usize) -> String {
    let mut out = String::new();
    for _ in 0..pieces {
        if r.one_in(20) {
            out.push(char::from_u32(r.up_to(0x11_0000) as u32).unwrap_or('x'));
        } else {
            out.push_str(r.pick(PIECES));
        }
        out.push_str(r.pick(SPACES));
    }
    out
}

/// What a dialogue is made of, and what looks like it.
const SPEECH: &[&str] = &[
    "—", "—", "–", "-", "«", "»", "“", "”", "„", "‘", "’", "‚", "\"", "'", ":", ",", ".", "!", "?", "…", "¿", "\n", " ", " ",
    " ", " ", " ", " ", "\u{a0}", "disse", "rispose", "Disse", "disselo", "said", "replied", "dit-il", "répondit", "dijo",
    "sagte", "rief", "ciao", "Ciao", "dov’è", "l'altro", "don't", "no", "È", "è", "3", "😀", "(", ")", "Ehm",
];

fn speech(r: &mut Rng, pieces: usize) -> String {
    (0..pieces).map(|_| r.pick(SPEECH)).collect()
}

/// A text for a paragraph, never empty: the editor has no text node with nothing in it.
fn one_line(r: &mut Rng) -> String {
    let count = 1 + r.up_to(12);
    let text = if r.one_in(3) { text(r, count) } else { speech(r, count) };
    format!("{text}a")
}

/// Puts hard text in some of the text nodes, and now and then a text node where there is one already.
fn spoil(r: &mut Rng, node: &mut Node) {
    if node.kind == NodeType::Text && r.one_in(2) {
        let count = 1 + r.up_to(8);
        let mut new = text(r, count);
        if r.one_in(2) {
            new.insert_str(0, node.text.as_deref().unwrap_or_default());
        }
        if !new.is_empty() {
            node.text = Some(new);
        }
    }
    for child in &mut node.content {
        spoil(r, child);
    }
}

fn number(r: &mut Rng) -> Value {
    match r.up_to(12) {
        0 => json!(0),
        1 => json!(-(r.up_to(500) as i64)),
        2 => json!(r.up_to(1000) as f64 + 0.5),
        3 => json!(1_000_000_000_000_i64 + r.up_to(1000) as i64),
        4 => json!(r.up_to(3000) as f64 / 7.0),
        _ => json!(r.up_to(3000)),
    }
}

/// Dates that are not what the app writes, or that are at the edges. They leave out the strings that the app,
/// which sorts with `localeCompare`, and the Rust side, which sorts by code units, put in a different order:
/// two that differ only in case, a `+` at the start, letters that are not ASCII against other letters.
const RUINED: &[&str] = &[
    "boh", "ieri", "", "2024-13-01", "2024-02-30", "2023-02-29", "2024-00-10", "2024-01-00",
    "2024-1-5", "2024-01-05T10:00:00Z", "2024-01-05x", "2024/01/05", " 2024-01-05", "20240105",
    "2024-01", "2024", "0000-01-01", "9999-12-31", "2024-02-29", "zzzz-zz-zz", "2024-01-é",
];

fn date(r: &mut Rng, today: Day, ruined: bool) -> String {
    if ruined && r.one_in(5) {
        return r.pick(RUINED).to_owned();
    }
    let back = match r.up_to(10) {
        0..=5 => r.up_to(8) as i64,
        6 => r.up_to(45) as i64,
        7 => 360 + r.up_to(12) as i64,
        8 => r.up_to(2000) as i64,
        _ => -(r.up_to(3) as i64),
    };
    today.plus(-back).key()
}

fn add_unknown(r: &mut Rng, map: &mut Map<String, Value>) {
    if r.one_in(10) {
        map.insert("x_note".to_owned(), json!(text(r, 2)));
    }
    if r.one_in(30) {
        map.insert("x_list".to_owned(), json!([1, null, { "a": 2.5 }]));
    }
}

/// The counts by device, in most cases with a total that holds them; `total` is the key of the words.
fn add_devices(r: &mut Rng, map: &mut Map<String, Value>, total: &str) {
    if r.one_in(3) {
        return;
    }
    let mut devices = Map::new();
    let mut words = 0;
    for id in ["altrove", "qui", "è"] {
        if r.one_in(2) {
            let count = r.up_to(3000);
            words += count;
            devices.insert(id.to_owned(), json!({ "words": count, "seconds": number(r), "pomodoros": r.up_to(5) }));
        }
    }
    if !r.one_in(4) {
        map.insert(total.to_owned(), json!(words + if r.one_in(2) { r.up_to(500) } else { 0 }));
    }
    map.insert("byDevice".to_owned(), Value::Object(devices));
}

fn record(r: &mut Rng, today: Day, ruined: bool) -> Value {
    let files: Vec<String> = (0..r.up_to(4)).map(|_| format!("/v/{}.md", r.pick(&["a", "b", "c", "è"]))).collect();
    let mut map = Map::new();
    map.insert("date".to_owned(), json!(date(r, today, ruined)));
    map.insert("wordsWritten".to_owned(), number(r));
    map.insert("activeSeconds".to_owned(), number(r));
    match r.up_to(8) {
        0 => {}
        1 => {
            map.insert("pomodorosCompleted".to_owned(), Value::Null);
        }
        _ => {
            map.insert("pomodorosCompleted".to_owned(), json!(r.up_to(9)));
        }
    }
    map.insert("filesWorkedOn".to_owned(), json!(files));
    add_devices(r, &mut map, "wordsWritten");
    add_unknown(r, &mut map);
    Value::Object(map)
}

fn month(r: &mut Rng) -> String {
    if r.one_in(8) {
        return r
            .pick(&["boh", "", "2024-13", "2024-00", "99-02", "2024", "2024-2", "0-02", "1900-02", "2000-02", "-5-3"])
            .to_owned();
    }
    format!("{}-{:02}", 2022 + r.up_to(4), 1 + r.up_to(12))
}

fn aggregate(r: &mut Rng) -> Value {
    let mut map = Map::new();
    map.insert("month".to_owned(), json!(month(r)));
    map.insert("totalWords".to_owned(), number(r));
    map.insert("totalActiveSeconds".to_owned(), number(r));
    match r.up_to(6) {
        0 => {}
        1 => {
            map.insert("totalPomodoros".to_owned(), Value::Null);
        }
        _ => {
            map.insert("totalPomodoros".to_owned(), json!(r.up_to(90)));
        }
    }
    let average = if r.one_in(15) { Value::Null } else { number(r) };
    map.insert("averageDailyWords".to_owned(), average);
    map.insert("peakDayWords".to_owned(), number(r));
    add_devices(r, &mut map, "totalWords");
    add_unknown(r, &mut map);
    Value::Object(map)
}

fn stats(r: &mut Rng, today: Day) -> Value {
    let ruined = r.one_in(3);
    let count = if r.one_in(20) { 40 + r.up_to(60) } else { r.up_to(12) };
    let daily: Vec<Value> = (0..count).map(|_| record(r, today, ruined)).collect();
    let months: Vec<Value> = (0..r.up_to(5)).map(|_| aggregate(r)).collect();
    let mut map = Map::new();
    map.insert("daily".to_owned(), json!(daily));
    map.insert("monthly".to_owned(), json!(months));
    map.insert("longestStreak".to_owned(), json!(r.up_to(6)));
    if !r.one_in(4) {
        map.insert("version".to_owned(), json!(2));
    }
    add_unknown(r, &mut map);
    Value::Object(map)
}

/// Removes a required field, or gives it a value of the wrong type.
fn break_stats(r: &mut Rng, stats: &mut Value) {
    let lists = [("daily", &["date", "wordsWritten", "activeSeconds", "filesWorkedOn"][..]), ("monthly", &[
        "month", "totalWords", "totalActiveSeconds", "averageDailyWords", "peakDayWords",
    ])];
    let (list, fields) = lists[r.up_to(2)];
    let target = stats[list].as_array_mut().filter(|items| !items.is_empty());
    let (map, field) = match target {
        Some(items) => {
            let at = r.up_to(items.len());
            (items[at].as_object_mut(), r.pick(fields))
        }
        None => (stats.as_object_mut(), r.pick(&["daily", "monthly", "longestStreak"])),
    };
    if let Some(map) = map {
        if r.one_in(2) {
            map.remove(field);
        } else {
            map.insert(field.to_owned(), json!({ "no": true }));
        }
    }
}

fn session(r: &mut Rng, today: Day) -> (i64, Vec<Value>) {
    // Ten in the morning of `today`, so that the clock of the oracle stays on that day.
    let epoch = Day::parse("1970-01-01").unwrap_or(today);
    let mut days = 0;
    while epoch.plus(days) < today {
        days += 1;
    }
    let start = days * 86_400_000 + 36_000_000;
    let mut now = start;
    let mut words = r.up_to(40);
    let events = (0..1 + r.up_to(25))
        .map(|_| {
            now += match r.up_to(10) {
                0 => 30_000 + r.up_to(120_000) as i64,
                1 => r.pick(&[29_999, 30_000, 30_001, 500, 1500, 2500, 0]),
                2 => -(r.up_to(5000) as i64),
                3 => 1000 + r.up_to(28_000) as i64,
                _ => r.up_to(1000) as i64,
            };
            match r.up_to(8) {
                0 => json!({ "kind": "flush", "now": now,
                    "file": r.pick(&[Some("/v/a.md"), Some("/v/b.md"), Some("new"), Some(""), None]) }),
                1 | 2 => json!({ "kind": "look", "now": now }),
                _ => {
                    let before = if r.one_in(8) { r.up_to(200) } else { words };
                    words = if r.one_in(4) { before.saturating_sub(r.up_to(30)) } else { before + r.up_to(6) };
                    json!({ "kind": "edit", "now": now, "before": before, "after": words, "changed": !r.one_in(10) })
                }
            }
        })
        .collect();
    (start, events)
}

fn goal(r: &mut Rng) -> Value {
    match r.up_to(8) {
        0 => json!(0),
        1 => json!(-5),
        2 => json!(1),
        3 => json!(0.5),
        4 => json!(2000),
        _ => json!(r.up_to(600)),
    }
}

/// The case number `index` of `seed`.
pub fn case(seed: u64, index: u64) -> Value {
    let mut r = Rng::new(seed ^ index.wrapping_mul(0xD6E8_FEB8_6659_FD93));
    r.next_u64();
    let base = Day::parse("2023-01-01").unwrap_or_else(|| panic!("2023-01-01 is a day"));
    let today = base.plus(r.up_to(4 * 365) as i64);
    let key = today.key();
    let mut case = match r.up_to(22) {
        0..=2 => {
            let (mut doc, _) = document(seed, index);
            spoil(&mut r, &mut doc);
            let doc: Value = serde_json::from_str(&to_json(&doc)).unwrap_or(Value::Null);
            json!({ "op": "count", "doc": doc })
        }
        3 | 4 => {
            let count = if r.one_in(20) { 500 } else { r.up_to(40) };
            json!({ "op": "frequency", "text": text(&mut r, count), "minLength": r.pick(&[2, 2, 2, 0, 1, 3, 5]) })
        }
        5 => {
            let stats = stats(&mut r, today);
            let date = stats["daily"][r.up_to(8)]["date"].as_str().map_or_else(|| key.clone(), str::to_owned);
            let files: Vec<&str> = (0..r.up_to(4)).map(|_| r.pick(&["/v/a.md", "/v/b.md", "/v/d.md"])).collect();
            json!({ "op": "upsert", "stats": stats, "date": date, "words": number(&mut r),
                "seconds": number(&mut r), "files": files, "pomodoros": r.up_to(3),
                "device": r.pick(&[Some("qui"), Some("altrove"), None]) })
        }
        6 => json!({ "op": "current", "stats": stats(&mut r, today), "goal": goal(&mut r), "today": key }),
        7 => json!({ "op": "longest", "stats": stats(&mut r, today), "goal": goal(&mut r) }),
        8 => json!({ "op": "retention", "stats": stats(&mut r, today), "today": key }),
        9 => json!({ "op": "lastn", "stats": stats(&mut r, today), "n": r.up_to(40), "today": key }),
        10 => json!({ "op": "alltime", "stats": stats(&mut r, today) }),
        11 => json!({ "op": "merge", "stats": stats(&mut r, today), "cloud": stats(&mut r, today) }),
        12 => {
            let mine = stats(&mut r, today);
            let cloud = if r.one_in(4) { mine.clone() } else { stats(&mut r, today) };
            json!({ "op": "receive", "stats": mine, "cloud": cloud, "today": key })
        }
        16..=18 => {
            let count = r.up_to(24);
            let text = speech(&mut r, count);
            json!({ "op": "dialogue", "text": text, "language": r.pick(&["it", "en", "fr", "es", "de", "pt", "disabled"]) })
        }
        19 => {
            let text = one_line(&mut r);
            let at = r.up_to(text.encode_utf16().count() + 1);
            json!({ "op": "sentence", "text": text, "at": at })
        }
        20 | 21 => {
            let selected = r.one_in(3);
            // The app takes a letter of two UTF-16 units at the edge of a selection for a sign.
            let count = 1 + r.up_to(12);
            let text = if selected { speech(&mut r, count) + "a" } else { one_line(&mut r) };
            let mut edges: Vec<usize> = text.chars().scan(0, |at, c| { *at += c.len_utf16(); Some(*at) }).collect();
            edges.push(0);
            let (a, b) = (r.pick(&edges), r.pick(&edges));
            let (from, to) = if selected { (a.min(b), a.max(b)) } else { (a, a) };
            json!({ "op": "synonym", "text": text, "from": from, "to": to, "language": r.pick(&["it", "en"]) })
        }
        13 => {
            let seconds = match r.up_to(5) {
                0 => json!(r.up_to(120)),
                1 => json!(r.up_to(100_000) as f64 / 8.0),
                2 => json!(-(r.up_to(100) as i64)),
                3 => json!(1e25),
                _ => json!(r.up_to(1_000_000)),
            };
            json!({ "op": "duration", "seconds": seconds })
        }
        _ => {
            let (start, events) = session(&mut r, today);
            json!({ "op": "session", "stats": stats(&mut r, today), "goal": goal(&mut r), "today": key,
                "start": start, "events": events })
        }
    };
    if case.get("stats").is_some() && r.one_in(20) {
        break_stats(&mut r, &mut case["stats"]);
        case["broken"] = json!(true);
    }
    case
}
