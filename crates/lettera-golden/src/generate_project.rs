//! Random cases for the oracle of the project logic (`bin/oracle_project.rs`): names of files and
//! snapshots, dates out of range, broken `lettera.json` and `session.json`, folders, chapters. With the
//! same seed it gives the same cases.

use serde_json::{json, Map, Value};

use crate::generate_md::{nasty_text, Rng};

/// The operations, one case each in turn.
pub const OPERATIONS: [&str; 14] = [
    "plan",
    "names",
    "snapshots",
    "versions",
    "history",
    "frontmatter",
    "session",
    "snapshot",
    "manifest",
    "tree",
    "sync",
    "create",
    "roots",
    "compile",
];

const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

/// Names of files: few enough to collide, with decomposed accents, emoji and rare spaces.
const NAMES: &[&str] = &[
    "a.md", "A.md", "a_1.md", "a.md.md", "readme", "readme.md", "nota.txt", "NOTA.TXT", "x.MarkDown", "b.mdx", "c.mkd",
    "d.mdown", "e.text", "md", ".md", ".env", "md.", "foto.jpg", "script.py", "é.md", "e\u{301}.md", "🙂.md",
    "a\u{a0}b.md", "\u{feff}.md", "a\u{2028}.md", "İ.MD", "x.m\u{212a}d", "con spazio .md", "..", ".", "a", "p",
    "parte-1", "x.tar.gz", "\"<&>'.md", "1", "10", "__proto__", "constructor",
];

fn name(r: &mut Rng) -> String {
    if r.one_in(8) {
        nasty_text(r, 3)
    } else {
        r.pick(NAMES).to_owned()
    }
}

fn path(r: &mut Rng) -> String {
    let mut out = String::new();
    if r.one_in(2) {
        out.push_str(r.pick(&["/", "C:\\", "\\\\", "/home/m/", ""]));
    }
    for i in 0..r.up_to(4) {
        if i > 0 {
            out.push_str(r.pick(&["/", "/", "/", "\\", "//"]));
        }
        out.push_str(&name(r));
    }
    if r.one_in(8) {
        out.push_str(r.pick(&["/", "\\"]));
    }
    out
}

fn key(r: &mut Rng) -> String {
    match r.up_to(16) {
        0 => "é".repeat(1022 + r.up_to(5)),
        1 => format!("{}:{}", r.pick(&["C", "é", "🙂", "", "ab"]), name(r)),
        2 => format!("{}\0{}", name(r), name(r)),
        3 => "a".repeat(1022 + r.up_to(5)),
        _ => path(r),
    }
}

fn some<T>(r: &mut Rng, max: usize, mut make: impl FnMut(&mut Rng) -> T) -> Vec<T> {
    (0..r.up_to(max + 1)).map(|_| make(r)).collect()
}

/// Adds the field most of the times.
fn maybe(r: &mut Rng, o: &mut Map<String, Value>, field: &str, value: Value) {
    if !r.one_in(6) {
        o.insert(field.to_owned(), value);
    }
}

/// A value of any type.
fn junk(r: &mut Rng) -> Value {
    match r.up_to(10) {
        0 => Value::Null,
        1 => json!(r.one_in(2)),
        2 => json!(0),
        3 => json!(r.up_to(5)),
        4 => json!(""),
        5 => json!(name(r)),
        6 => json!([]),
        7 => json!({}),
        8 => json!([name(r), 1, null]),
        _ => json!(2.5),
    }
}

/// The text of a value, sometimes damaged or written in ways only a person would.
fn written(r: &mut Rng, value: &Value) -> String {
    let mut text = if r.one_in(2) {
        serde_json::to_string_pretty(value).unwrap_or_default()
    } else {
        value.to_string()
    };
    if r.one_in(4) {
        // What `serde_json` cannot hold: repeated keys, keys that are indexes, lone surrogates, huge
        // numbers. They go inside the first object.
        let extra = r.pick(&[
            "\"title\":\"due\",",
            "\"2\":1,\"b\":2,\"1\":3,\"01\":4,\"4294967295\":5,\"4294967294\":6,",
            "\"x\":\"\\ud800a\\udc00\\ud83d\\ude42\",",
            "\"\\udfff\":1e400,",
            "\"n\":[1e400,-1e400,-0,-0.0,1E+2,1e-7,1e21,123456789012345678901234567890,0.1],",
            "\"__proto__\":{\"a\":1},",
            "\"e\":\"\\u0000\\u001f\\b\\f\\/\\u2028\u{7f}\",",
            "\"panes\":5,",
            "\"tree\":[],",
        ]);
        if let Some(at) = text.find('{') {
            if !text[at + 1..].trim_start().starts_with('}') {
                text.insert_str(at + 1, extra);
            }
        }
    }
    if r.one_in(14) {
        match r.up_to(5) {
            0 => text.insert(0, '\u{feff}'),
            1 => text.push_str(r.pick(&[" x", "\u{a0}", ",", "}"])),
            2 => {
                let mut cut = r.up_to(text.len());
                while !text.is_char_boundary(cut) {
                    cut -= 1;
                }
                text.truncate(cut);
            }
            3 => text = text.replacen(':', r.pick(&[":01", ":+", ":'", ":\t", ":,"]), 1),
            _ => text = r.pick(&["", "null", "5", "\"a\"", "[1]", "false", "0", "{}", "[]", "nul"]).to_owned(),
        }
    }
    text
}

/// A moment around which the names of a case are made: often on a whole minute or second, so that a
/// name falls exactly on the edge of a tier.
fn now(r: &mut Rng) -> i64 {
    let ms = 1_500_000_000_000 + (r.next_u64() % 400_000_000_000) as i64;
    match r.up_to(4) {
        0 => ms,
        1 => ms - ms % 1000,
        _ => ms - ms % MINUTE,
    }
}

fn civil(ms: i64, seconds: bool) -> String {
    let d = lettera_project::date::DateTime::from_utc_ms(ms);
    if seconds {
        lettera_project::history::version_name(&d)
    } else {
        lettera_project::backup::snapshot_name(&d)
    }
}

/// A name of a snapshot or a version: mostly of a moment before `now`, near the edges of the tiers.
fn dated_name(r: &mut Rng, now: i64, seconds: bool) -> String {
    let age = match r.up_to(8) {
        0 => r.pick(&[0, DAY, 7 * DAY, 30 * DAY, 40 * DAY]) + (r.up_to(5) as i64 - 2) * r.pick(&[1000, MINUTE]),
        1 => (r.next_u64() % (2 * DAY as u64)) as i64 - DAY / 4,
        2..=4 => (r.next_u64() % (8 * DAY as u64)) as i64,
        5 => 29 * DAY + (r.next_u64() % (3 * DAY as u64)) as i64,
        _ => (r.next_u64() % (120 * DAY as u64)) as i64,
    };
    match r.up_to(16) {
        0 => {
            let year = r.pick(&["0000", "0050", "0099", "0100", "1969", "2024", "2025", "2026", "9999"]);
            let field = |r: &mut Rng| format!("{:02}", r.pick(&[0, 1, 2, 12, 13, 23, 24, 28, 29, 31, 32, 59, 60, 99]));
            let (month, day, hour, minute) = (field(r), field(r), field(r), field(r));
            let seconds = if seconds { format!("{}.md", field(r)) } else { String::new() };
            format!("{year}-{month}-{day}_{hour}{minute}{seconds}")
        }
        1 => {
            let mut s = civil(now - age, seconds);
            match r.up_to(5) {
                0 => s.push_str(r.pick(&["x", " ", "\n", ".", "1"])),
                1 => {
                    s.pop();
                }
                2 => s = s.replacen('-', r.pick(&["_", "", "/"]), 1),
                3 => s = s.replacen('2', r.pick(&["٢", "２", "+"]), 1),
                _ => s.insert_str(0, r.pick(&[" ", "+", "-"])),
            }
            s
        }
        2 => {
            let s = civil(now - age, seconds);
            s.replace(".md", r.pick(&[".MD", ".txt", ".a", ".m2", ".", "", ".md.md", ".é"]))
        }
        3 => r.pick(&["ospiti", "lettera-manifest.json", "appunti.md", ""]).to_owned(),
        _ => civil(now - age, seconds),
    }
}

fn dated_names(r: &mut Rng, now: i64, seconds: bool) -> Vec<String> {
    let length = if r.one_in(4) { 140 } else { 20 };
    let mut names = some(r, length, |r| dated_name(r, now, seconds));
    if !names.is_empty() && r.one_in(4) {
        let twin = names[r.up_to(names.len())].clone();
        names.push(twin);
    }
    names
}

fn manifest_file(r: &mut Rng) -> Value {
    if r.one_in(30) {
        return junk(r);
    }
    let mut o = Map::new();
    let key = if r.one_in(12) { junk(r) } else { json!(r.pick(NAMES)) };
    let (file_name, original) = (json!(name(r)), json!(path(r)));
    maybe(r, &mut o, "name", file_name);
    maybe(r, &mut o, "originalPath", original);
    maybe(r, &mut o, "key", key);
    let size = if r.one_in(12) { junk(r) } else { json!(r.up_to(3)) };
    maybe(r, &mut o, "size", size);
    let time = if r.one_in(12) { junk(r) } else { json!(r.up_to(3)) };
    maybe(r, &mut o, "modifiedAt", time);
    if r.one_in(4) {
        o.insert("source".to_owned(), json!("vault"));
    }
    Value::Object(o)
}

fn plan(r: &mut Rng) -> Value {
    let files = some(r, 8, |r| json!({ "key": r.pick(NAMES), "size": r.up_to(3), "modifiedAt": r.up_to(3) }));
    let previous = match r.up_to(10) {
        0 => junk(r),
        1 => json!({ "files": junk(r) }),
        _ => json!({ "createdAt": "2026-09-05T12:00:00.000Z", "files": some(r, 10, manifest_file) }),
    };
    json!({ "files": files, "previous": written(r, &previous) })
}

fn text_pair(r: &mut Rng) -> (String, String) {
    let before = nasty_text(r, 12);
    let after = match r.up_to(4) {
        0 => before.clone(),
        1 => nasty_text(r, 12),
        2 => format!("{before}{}", "x".repeat(398 + r.up_to(5))),
        _ => {
            let mut chars: Vec<char> = before.chars().collect();
            if !chars.is_empty() {
                let at = r.up_to(chars.len());
                chars[at] = r.pick(&['a', 'è', '🙂', ' ', '\u{301}']);
            }
            chars.into_iter().collect()
        }
    };
    (before, after)
}

fn history(r: &mut Rng) -> Value {
    let (before, after) = text_pair(r);
    let now = now(r);
    let near = |r: &mut Rng| now - r.pick(&[-1000, 0, 500, 1000, 5000, 59_999, 60_000, 60_001, DAY]);
    let last = if r.one_in(3) { Value::Null } else { json!(near(r)) };
    let check = json!({
        "lastVersionAt": last,
        "lastChangeAt": near(r),
        "changedChars": r.pick(&[0, 1, 399, 400, 401]),
        "now": now,
    });
    json!({ "key": key(r), "before": before, "after": after, "check": check })
}

fn frontmatter(r: &mut Rng) -> Value {
    let pieces = [
        "---", "---", "---", "\n", "\n", "\n", "\r\n", "\r", "a: 1", " ", "-", "--", "----", "title: è 🙂", "\u{2028}", "x",
    ];
    let mut text = if r.one_in(5) { String::new() } else { "---".to_owned() };
    if r.one_in(5) {
        text.insert_str(0, r.pick(&[" ", "\n", "\u{feff}"]));
    }
    for _ in 0..r.up_to(12) {
        text.push_str(r.pick(&pieces));
    }
    json!({ "text": text })
}

fn session(r: &mut Rng) -> Value {
    let pane = |r: &mut Rng| {
        if r.one_in(12) {
            return junk(r);
        }
        let mut paths: Vec<Value> = some(r, 3, |r| json!(path(r)));
        if r.one_in(12) {
            paths.push(junk(r));
        }
        let mut o = Map::new();
        let list = if r.one_in(15) { junk(r) } else { Value::Array(paths.clone()) };
        maybe(r, &mut o, "paths", list);
        let active = if r.one_in(4) { junk(r) } else { paths.first().cloned().unwrap_or(Value::Null) };
        maybe(r, &mut o, "activePath", active);
        Value::Object(o)
    };
    let mut o = Map::new();
    let version = if r.one_in(8) { r.pick(&[0, 2]).into() } else { json!(1) };
    let version = if r.one_in(20) { junk(r) } else { version };
    maybe(r, &mut o, "version", version);
    let folder = if r.one_in(3) { junk(r) } else { json!(path(r)) };
    maybe(r, &mut o, "currentFolder", folder);
    let sidebar = if r.one_in(3) { junk(r) } else { json!(r.one_in(2)) };
    maybe(r, &mut o, "sidebarOpen", sidebar);
    let mode = if r.one_in(5) { junk(r) } else { json!(r.pick(&["none", "horizontal", "vertical"])) };
    maybe(r, &mut o, "splitMode", mode);
    let ratio = if r.one_in(3) { junk(r) } else { json!(r.up_to(100) as f64 / 99.0) };
    maybe(r, &mut o, "splitRatio", ratio);
    let active = if r.one_in(4) { junk(r) } else { json!(r.up_to(2)) };
    maybe(r, &mut o, "activePaneIndex", active);
    let count = if r.one_in(12) { r.up_to(4) } else { 2 };
    let panes: Vec<Value> = (0..count).map(|_| pane(r)).collect();
    maybe(r, &mut o, "panes", Value::Array(panes));
    let value = if r.one_in(30) { junk(r) } else { Value::Object(o) };
    json!({ "text": written(r, &value) })
}

fn snapshot(r: &mut Rng) -> Value {
    let pane = |r: &mut Rng| {
        let tabs = some(r, 5, |r| {
            let tab_path = if r.one_in(3) { "__new__".to_owned() } else { path(r) };
            let mut tab = json!({ "id": format!("t{}", r.up_to(4)), "path": tab_path });
            if r.one_in(4) {
                tab["kind"] = json!(r.pick(&["preview", "code"]));
            }
            tab
        });
        let active = if r.one_in(5) { Value::Null } else { json!(format!("t{}", r.up_to(5))) };
        json!({ "tabs": tabs, "activeTabId": active })
    };
    let folder = if r.one_in(3) { Value::Null } else { json!(path(r)) };
    json!({ "state": {
        "currentFolder": folder,
        "sidebarOpen": r.one_in(2),
        "splitMode": r.pick(&["none", "horizontal", "vertical"]),
        "splitRatio": r.pick(&[0.2, 0.5, 0.8, 0.300_000_000_000_000_04, 2.0 / 3.0, 0.4]),
        "activePaneIndex": r.up_to(2),
        "panes": [pane(r), pane(r)],
    } })
}

fn entry(r: &mut Rng, depth: usize) -> Value {
    let directory = depth < 4 && r.one_in(4);
    let file_name = if r.one_in(40) { String::new() } else { name(r) };
    let mut o = json!({ "name": file_name, "isDirectory": directory });
    if directory {
        o["children"] = Value::Array(some(r, 4, |r| entry(r, depth + 1)));
    }
    o
}

fn entries(r: &mut Rng) -> Vec<Value> {
    some(r, 6, |r| entry(r, 0))
}

/// Identifiers of items: repeated, numbers, missing. Never arrays or objects, which the app compares
/// by reference.
fn item_id(r: &mut Rng) -> Value {
    match r.up_to(10) {
        0 => Value::Null,
        1 => json!(r.up_to(3)),
        2 => json!(r.one_in(2)),
        3 => json!(""),
        _ => json!(format!("i{}", r.up_to(6))),
    }
}

fn item(r: &mut Rng, depth: usize) -> Value {
    if r.one_in(40) {
        return junk(r);
    }
    let folder = depth < 3 && r.one_in(4);
    let mut o = Map::new();
    let id = item_id(r);
    maybe(r, &mut o, "id", id);
    let kind = if r.one_in(15) { junk(r) } else { json!(if folder { "folder" } else { "file" }) };
    maybe(r, &mut o, "type", kind);
    if !folder {
        let file_path = if r.one_in(10) { junk(r) } else { json!(r.pick(NAMES)) };
        maybe(r, &mut o, "path", file_path);
    }
    let title = if r.one_in(10) { junk(r) } else { json!(nasty_text(r, 3)) };
    maybe(r, &mut o, "title", title);
    if folder {
        o.insert("children".to_owned(), Value::Array(some(r, 3, |r| item(r, depth + 1))));
    } else if r.one_in(20) {
        o.insert("children".to_owned(), junk(r));
    }
    if r.one_in(10) {
        o.insert("colour".to_owned(), junk(r));
    }
    Value::Object(o)
}

fn saved_ids(r: &mut Rng) -> Value {
    match r.up_to(10) {
        0 => junk(r),
        1 => json!("i1i2"),
        _ => Value::Array(some(r, 6, item_id)),
    }
}

fn compile_config(r: &mut Rng) -> Value {
    if r.one_in(12) {
        return junk(r);
    }
    let mut o = Map::new();
    let odd = |r: &mut Rng, value: Value| if r.one_in(8) { junk(r) } else { value };
    let value = json!(r.pick(&["pageBreak", "horizontalRule", "extraSpace", "none"]));
    let value = odd(r, value);
    maybe(r, &mut o, "separator", value);
    let value = json!(r.one_in(2));
    let value = odd(r, value);
    maybe(r, &mut o, "autoHeading", value);
    let value = match r.up_to(30) {
        0 => json!("2"),
        1 => json!(-1),
        2 => json!(2.7),
        3 => json!(-0.5),
        4 => json!(20_000),
        5 => json!([3]),
        6 => json!(" 0x2 "),
        7 => json!(1e300),
        _ => json!(1 + r.up_to(3)),
    };
    let value = odd(r, value);
    maybe(r, &mut o, "headingLevel", value);
    let value = json!(r.pick(&["Literata", "Inter", "O'Brien <x>"]));
    let value = odd(r, value);
    maybe(r, &mut o, "fontFamily", value);
    let value = json!(r.pick(&[11.0, 12.0, 10.5, 1e21, 1e-7]));
    let value = odd(r, value);
    maybe(r, &mut o, "fontSizePt", value);
    let value = json!(r.pick(&["single", "onePointFive", "double"]));
    let value = odd(r, value);
    maybe(r, &mut o, "lineSpacing", value);
    let value = json!(r.pick(&["narrow", "normal", "wide"]));
    let value = odd(r, value);
    maybe(r, &mut o, "margins", value);
    let value = saved_ids(r);
    maybe(r, &mut o, "docOrder", value);
    let value = saved_ids(r);
    maybe(r, &mut o, "selectedDocIds", value);
    Value::Object(o)
}

fn manifest(r: &mut Rng) -> Value {
    if r.one_in(20) {
        return junk(r);
    }
    let mut o = Map::new();
    maybe(r, &mut o, "binderVersion", json!("1"));
    let title = json!(nasty_text(r, 3));
    maybe(r, &mut o, "title", title);
    let tree = if r.one_in(15) { junk(r) } else { Value::Array(some(r, 6, |r| item(r, 0))) };
    maybe(r, &mut o, "tree", tree);
    if !r.one_in(4) {
        o.insert("compileConfig".to_owned(), compile_config(r));
    }
    if r.one_in(5) {
        o.insert("unknown".to_owned(), json!({ "z": [junk(r), junk(r)], "a": junk(r) }));
    }
    Value::Object(o)
}

fn compile(r: &mut Rng) -> Value {
    let value = manifest(r);
    // Markdown the app can always read: what counts here is the text and its white space.
    let pieces = ["uno", "due", " ", "\n", "\n\n", "\t", "\u{a0}", "\u{feff}", "\u{2003}", "\u{85}", "e\u{301}", "🙂", "# "];
    let mut files = Map::new();
    for n in NAMES {
        if !r.one_in(4) {
            let text: String = some(r, 8, |r| r.pick(&pieces)).concat();
            files.insert((*n).to_owned(), json!(text));
        }
    }
    let (html, title) = (nasty_text(r, 6), nasty_text(r, 4));
    json!({ "text": written(r, &value), "files": files, "html": html, "title": title })
}

/// The case of this seed and number.
pub fn case(seed: u64, index: u64) -> Value {
    let mut r = Rng::new(seed.wrapping_mul(0x1_0000_0001).wrapping_add(index.wrapping_mul(0x2545_F491_4F6C_DD1D)));
    let r = &mut r;
    let op = OPERATIONS[(index % OPERATIONS.len() as u64) as usize];
    let mut case = match op {
        "plan" => plan(r),
        "names" => {
            let folder = if r.one_in(2) { "ospiti/" } else { "" };
            let base = |p: &String| p.rsplit(['/', '\\']).next().unwrap_or(p).to_owned();
            let taken: Vec<String> = some(r, 4, path).iter().map(|p| format!("{folder}{}", base(p))).collect();
            json!({ "paths": some(r, 10, path), "folder": folder, "taken": taken })
        }
        "snapshots" | "versions" => {
            let now = now(r);
            json!({ "now": now, "names": dated_names(r, now, op == "versions") })
        }
        "history" => history(r),
        "frontmatter" => frontmatter(r),
        "session" => session(r),
        "snapshot" => snapshot(r),
        "manifest" => {
            let value = manifest(r);
            json!({ "text": written(r, &value) })
        }
        "tree" => json!({ "entries": entries(r) }),
        "sync" => {
            let value = manifest(r);
            json!({ "text": written(r, &value), "entries": entries(r) })
        }
        "create" => json!({ "title": nasty_text(r, 4), "entries": entries(r) }),
        "roots" => json!({ "dir": path(r), "depth": r.up_to(6) }),
        _ => compile(r),
    };
    case["op"] = json!(op);
    case
}
