//! `oracle_config`: the oracle of the configuration (task 10d): sede, mixer, migrations and loading of
//! the settings, the agreement between windows and snippets.
//!
//! It generates cases (`generate_config`), has the TypeScript run them in one go
//! (`bun run oracolo:config`, the functions of `src/lib/` and the app's store), runs them with
//! `lettera_config` and compares the results. The differences made on purpose are counted apart, by
//! name (see [`excuse`]); any other one is a failure, as is a field reported as kept that changed.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracle_config -- [--seed N]... [--cases N]
//! ```
//!
//! - `--seed N`: the seed (repeatable); default 1, 2 and 3;
//! - `--cases N`: how many cases per seed; default 20000.
//!
//! Exits with 0 if there are no other differences, 1 if there are, 2 if something went wrong.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use lettera_config::ambient;
use lettera_config::file::{self, Opened, OpenedList};
use lettera_config::json::{self, Json};
use lettera_config::location::{self, ConfigFile, ConfigLocation};
use lettera_config::migrate::{migrate, version_of, VERSION};
use lettera_config::settings::{Rejected, Settings};
use lettera_config::sync::{stable_json, SettingsSync};
use lettera_config::{snippets, Names, Object, Text};
use lettera_golden::generate_config::case;
use lettera_golden::oracle::{ask, in_batches};
use serde_json::Value;

const BATCH: usize = 2000;
const BATCHES_AT_ONCE: usize = 4;

/// The differences met, by name, or what is wrong.
type Outcome = Result<BTreeSet<&'static str>, String>;

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn parse(source: &str) -> Result<Json, String> {
    json::parse(source).map_err(|e| format!("{e}: {source}"))
}

fn object_of(value: Option<&Json>) -> Result<Object, String> {
    match value {
        Some(Json::Object(o)) => Ok(o.clone()),
        other => Err(format!("not an object: {other:?}")),
    }
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id-{n}")
    }
}

fn same(a: Option<&Json>, b: Option<&Json>) -> bool {
    a.map(stable_json) == b.map(stable_json)
}

/// An object from JSON made here.
fn made(value: &Value) -> Result<Json, String> {
    parse(&value.to_string())
}

/// A file read as the shell does it.
struct File {
    /// What to lay over the settings.
    patch: Object,
    /// The object as written.
    raw: Object,
}

fn open(source: &str) -> Result<File, String> {
    let raw = object_of(Some(&parse(source)?))?;
    let patch = match file::open("settings.json", Some(source), &mut Names::default()) {
        Opened::Read { object, backup } => {
            if backup.is_some() != (version_of(&raw) < VERSION) {
                return Err(format!("wrong copy before migrating: {source}"));
            }
            object
        }
        Opened::Newer { object, .. } => object,
        other => return Err(format!("{other:?}: {source}")),
    };
    Ok(File { patch, raw })
}

/// Applies and checks that a field reported as kept did not change.
fn apply(
    settings: &mut Settings,
    patch: &Object,
    new_id: &mut dyn FnMut() -> String,
    rejected: &mut Vec<Rejected>,
) -> Result<(), String> {
    let before = settings.to_object();
    let new = settings.apply(patch, new_id);
    let after = settings.to_object();
    check_kept(&before, &after, &new)?;
    check_refused(patch, &new)?;
    rejected.extend(new);
    Ok(())
}

fn check_kept(before: &Object, after: &Object, rejected: &[Rejected]) -> Result<(), String> {
    for r in rejected.iter().filter(|r| r.kept) {
        let (field, part) = match r.field.split_once('.') {
            Some((field, part)) => (field, Some(part)),
            None => (r.field.as_str(), None),
        };
        let pick = |o: &Object| {
            let value = o.get(field);
            part.map_or(value, |p| value.and_then(|v| v.get(p))).cloned()
        };
        if pick(before) != pick(after) {
            return Err(format!("{} was reported as kept and changed", r.field));
        }
    }
    Ok(())
}

/// Whether the app's types allow this value for a field: written apart from the crate, so that a
/// value wrongly refused is not excused as a wrong one.
fn expected(field: &str, value: &Json) -> bool {
    let text = match value {
        Json::String(Text::Utf8(s)) => Some(s.as_str()),
        _ => None,
    };
    let one_of = |choices: &str| text.is_some_and(|t| choices.split(' ').any(|c| c == t));
    let spacing = "compact normal airy";
    match field {
        "themeMode" => one_of(
            "auto light dark sepia paper nord dracula solarized-dark high-contrast-light high-contrast-dark",
        ),
        "fontFamily" => text.is_some_and(|t| {
            ["Literata", "Inter", "JetBrains Mono", "Special Elite", "system"].contains(&t) || t.starts_with("os:")
        }),
        "lineHeight" | "headingSpacing" | "paragraphSpacing" | "listSpacing" | "listItemSpacing" => one_of(spacing),
        "editorWidth" => one_of("narrow normal wide full"),
        "paragraphIndent" => one_of("none first-line"),
        "accentColor" => one_of("blue purple green teal orange rose"),
        "configLocation" => one_of("app vault"),
        "exportPdfMargins" => one_of("narrow normal wide"),
        "exportPdfLineSpacing" => one_of("single onePointFive double"),
        "exportDocxStyle" => one_of("classic modern"),
        "focusModeScope" => one_of("sentence paragraph line"),
        "spellcheckLanguage" => one_of("disabled en it fr es de pt"),
        "updateChannel" => one_of("stable beta dev"),
        "typingSound" => one_of("none cherrymx cherry-mx-brown"),
        "sidebarFileView" => one_of("tree card"),
        "distractionFreeBackground" => {
            one_of("default warm-paper cool-night deep-ocean forest-mist sunset-glow pure-dark")
        }
        "recentFiles" | "pinnedFiles" | "ambientMixes" => matches!(value, Json::Array(_)),
        "ambientMix" | "themeSchedule" => matches!(value, Json::Object(_)),
        "lastSeenVersion" => text.is_some() || *value == Json::Null,
        "backupFolder" | "vaultFolder" | "syncFolder" | "language" | "themeSchedule.darkFrom"
        | "themeSchedule.darkTo" => text.is_some(),
        "fontSize" | "editorZoom" | "dailyWordGoal" | "autoSaveInterval" | "backupInterval"
        | "exportPdfFontSizePt" | "pomodoroWorkDuration" | "pomodoroShortBreakDuration"
        | "pomodoroLongBreakDuration" | "pomodoroSessionsUntilLongBreak" | "typingVolume" | "ambientVolume"
        | "typewriterPosition" | "focusModeOpacity" | "sidebarWidth" | "distractionFreeFontSize"
        | "distractionFreeWidth" | "recentFilesLimit" => matches!(value, Json::Number(n) if n.is_finite()),
        _ => matches!(value, Json::Bool(_)),
    }
}

/// A field is kept only if the patch gives it something the app's types do not allow.
fn check_refused(patch: &Object, rejected: &[Rejected]) -> Result<(), String> {
    for r in rejected.iter().filter(|r| r.kept) {
        let value = match r.field.split_once('.') {
            Some((field, part)) => patch.get(field).and_then(|v| v.get(part)),
            None => patch.get(&r.field),
        };
        match value {
            Some(v) if !expected(&r.field, v) => {}
            _ => return Err(format!("{} was refused: {:?}", r.field, value.map(stable_json))),
        }
    }
    Ok(())
}

/// The entries of the app's list that this crate can hold.
fn readable(key: &str, list: &Json) -> Option<Json> {
    let Json::Array(items) = list else { return None };
    let is_text = |v: &Json| matches!(v, Json::String(Text::Utf8(_)));
    let keep = |v: &&Json| match key {
        "pinnedFiles" => is_text(v),
        _ => {
            v.get("path").is_some_and(is_text)
                && ["name", "folderPath", "lastOpened"].iter().all(|k| v.get(k).is_none_or(is_text))
        }
    };
    Some(Json::Array(items.iter().filter(keep).cloned().collect()))
}

/// Why `key` may differ between the app and this crate, if it may. `files` are those applied.
fn excuse(
    key: &str,
    ts: Option<&Json>,
    rust: Option<&Json>,
    rejected: &[Rejected],
    files: &[&File],
) -> Option<&'static str> {
    let listed = |field: &str, kept: bool| rejected.iter().any(|r| r.field == field && r.kept == kept);
    // The schedule: a part that is missing or wrong stays.
    if key == "themeSchedule" {
        if let (Some(Json::Object(a)), Some(Json::Object(b))) = (ts, rust) {
            let parts = ["enabled", "darkFrom", "darkTo"];
            let fits = parts.iter().all(|p| {
                a.get(p).is_none() || listed(&format!("themeSchedule.{p}"), true) || same(a.get(p), b.get(p))
            });
            let unknown = |o: &Object| {
                let mut out: Vec<String> = o
                    .iter()
                    .filter(|(k, _)| !parts.contains(&k.lossy().as_ref()))
                    .map(|(k, v)| format!("{k:?}{}", stable_json(v)))
                    .collect();
                out.sort();
                out
            };
            if fits && unknown(a) == unknown(b) {
                return Some("a missing or wrong part of the schedule stays");
            }
        }
    }
    if listed(key, true) {
        return Some("a field of an unexpected type or value stays");
    }
    if listed(key, false) && same(ts.and_then(|l| readable(key, l)).as_ref(), rust) {
        return Some("entries of a list that cannot be read are left out");
    }
    // A file that is not version 0 is not migrated; the app migrates at every load.
    let old = |f: &&&File| version_of(&f.raw) >= VERSION && f.raw.get("ambientSound").is_some();
    if matches!(key, "ambientMix" | "ambientPlaying") && files.iter().any(|f| old(&f)) {
        return Some("an already migrated file is not migrated again");
    }
    None
}

/// Compares the settings the app has with ours.
fn compare(ts: &Object, settings: &Settings, rejected: &[Rejected], files: &[&File]) -> Outcome {
    let rust = settings.to_object();
    let mut seen = std::collections::HashSet::new();
    let keys: Vec<&Text> = ts.iter().chain(rust.iter()).map(|(k, _)| k).filter(|k| seen.insert(*k)).collect();
    let get = |o: &Object, key: &Text| o.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone());
    let mut met = BTreeSet::new();
    for key in keys {
        let name = key.lossy();
        if name == "version" {
            continue;
        }
        let (a, b) = (get(ts, key), get(&rust, key));
        if same(a.as_ref(), b.as_ref()) {
            continue;
        }
        match excuse(&name, a.as_ref(), b.as_ref(), rejected, files) {
            Some(why) => met.insert(why),
            None => {
                let (a, b) = (a.map(|v| stable_json(&v)), b.map(|v| stable_json(&v)));
                return Err(format!("{name}: TS {a:?}, Rust {b:?}"));
            }
        };
    }
    // The order of the keys, as in the object the app writes.
    let order = |o: &Object| {
        o.iter().filter(|(k, _)| json::array_index(k).is_none() && k.lossy() != "version").map(|(k, _)| k.clone()).collect::<Vec<_>>()
    };
    if met.is_empty() && order(ts) != order(&rust) {
        return Err(format!("order of the keys: TS {:?}, Rust {:?}", order(ts), order(&rust)));
    }
    Ok(met)
}

/// What was written is version 1, and reading it again changes nothing.
fn settles(settings: &Settings) -> Result<(), String> {
    let reread = |written: &str| -> Result<String, String> {
        let object = object_of(Some(&parse(written)?))?;
        let (object, from) = migrate(object);
        if from != VERSION {
            return Err(format!("written as version {from}"));
        }
        let mut again = Settings::default();
        let rejected = again.apply(&object, &mut ids());
        if !rejected.is_empty() {
            return Err(format!("its own file is rejected: {rejected:?}"));
        }
        Ok(again.to_json())
    };
    let first = settings.to_json();
    // A saved name cut after a space is trimmed at the next reading, as in the app: once.
    let second = reread(&first)?;
    if second != first && reread(&second)? != second {
        return Err(format!("does not settle: {first}"));
    }
    Ok(())
}

fn run_load(c: &Value, ts: &Json) -> Outcome {
    let first = c["first"].as_str().map(open).transpose()?;
    let mut second = open(text(&c["second"]))?;
    second.patch = location::strip_machine_local(&second.patch);
    let mut settings = Settings::default();
    let (mut new_id, mut rejected) = (ids(), Vec::new());
    let files: Vec<&File> = first.iter().chain([&second]).collect();
    for f in &files {
        apply(&mut settings, &f.patch, &mut new_id, &mut rejected)?;
    }
    let raw = [first.as_ref().map(|f| &f.raw), Some(&object_of(Some(&parse(text(&c["second"]))?))?)];
    if Settings::load(raw[0], raw[1], &mut ids()) != (settings.clone(), rejected.clone()) {
        return Err("Settings::load differs from the files one by one".to_owned());
    }
    settles(&settings)?;
    compare(&object_of(Some(ts))?, &settings, &rejected, &files)
}

/// What an import leaves as it was, written apart from the crate.
const PRESERVED: [&str; 4] = ["recentFiles", "pinnedFiles", "syncFolder", "syncFolderMigrated"];

fn run_import(c: &Value, ts: &Json) -> Outcome {
    let first = open(text(&c["first"]))?;
    let incoming = open(text(&c["incoming"]))?;
    let mut settings = Settings::default();
    let mut rejected = Vec::new();
    apply(&mut settings, &first.patch, &mut ids(), &mut rejected)?;
    let before = settings.to_object();
    let new = settings.import(&incoming.raw, &mut ids());
    // On import, what is kept is the default, or the user's data.
    let mut base = Object::new();
    for (k, v) in Settings::default().to_object().iter() {
        let user = PRESERVED.contains(&k.lossy().as_ref());
        base.push_entry(k.clone(), if user { before.get(&k.lossy()).unwrap_or(v).clone() } else { v.clone() });
    }
    check_kept(&base, &settings.to_object(), &new)?;
    check_refused(&incoming.patch, &new)?;
    // An import keeps the user's data, so what could not be read of them stays unread.
    rejected.retain(|r| PRESERVED.contains(&r.field.as_str()));
    rejected.extend(new);
    settles(&settings)?;
    let migrated = object_of(ts.get("migrated"))?;
    let mut met = compare(&migrated, &settings, &rejected, &[&incoming])?;
    if !same(ts.get("plain"), ts.get("migrated")) {
        met.insert("an imported old file is migrated");
    }
    Ok(met)
}

fn check(name: &str, ts: Option<&Json>, rust: Json) -> Outcome {
    if same(ts, Some(&rust)) {
        Ok(BTreeSet::new())
    } else {
        Err(format!("{name}: TS {:?}, Rust {}", ts.map(stable_json), stable_json(&rust)))
    }
}

fn run_location(c: &Value, ts: &Json) -> Outcome {
    let sede = |v: &Value| ConfigLocation::from_name(text(v)).ok_or("unknown location");
    let (from, to) = (sede(&c["from"])?, sede(&c["to"])?);
    let (app, vault) = (text(&c["appDir"]), text(&c["vault"]));
    let parsed = location::parse_key(text(&c["key"]))
        .map(|(file, sede)| serde_json::json!({ "file": file.name(), "location": sede.as_str() }));
    let plan: Vec<Value> = location::migration_plan(from, to, app, vault)
        .into_iter()
        .map(|m| serde_json::json!({ "file": m.file.name(), "source": m.source, "destination": m.destination }))
        .collect();
    let settings = object_of(Some(&parse(text(&c["settings"]))?))?;
    let rust = serde_json::json!({
        "effective": location::effective(from, vault).as_str(),
        "dir": location::config_dir(from, app, vault),
        "keys": ConfigFile::ALL.map(|f| location::sync_key(from, f)),
        "parsed": parsed,
        "plan": plan,
        "strip": stable_json(&Json::Object(location::strip_machine_local(&settings))),
    });
    check("location", Some(ts), made(&rust)?)
}

fn run_ambient(c: &Value, ts: &Json) -> Outcome {
    let mut new_id = ids();
    let raw = |field: &str| parse(text(&c[field]));
    let mix = ambient::normalize_mix(Some(&raw("mix")?));
    let saved = ambient::normalize_saved(Some(&raw("saved")?), &mut new_id);
    let (legacy, playing) = ambient::migrate_legacy(Some(&raw("legacy")?));
    let name = text(&c["name"]);
    let own = [ambient::create_saved(name, &mix, &mut new_id)];
    let channels = |s: ambient::SavedChannels| {
        ambient::SavedMix { id: Text::Utf8(String::new()), name: Text::Utf8(String::new()), channels: s }
            .to_json()
            .get("channels")
            .cloned()
            .unwrap_or(Json::Null)
    };
    let pick = c["pick"].as_u64().unwrap_or_default() as usize;
    let valid = ambient::validate_name(name, &saved, c["except"].as_str()).map(|e| match e {
        ambient::NameError::Empty => "empty",
        ambient::NameError::TooLong => "tooLong",
        ambient::NameError::Duplicate => "duplicate",
    });
    let legacy_json = {
        let mut o = Object::new();
        o.push_entry(Text::Utf8("mix".into()), legacy.to_json());
        o.push_entry(Text::Utf8("playing".into()), Json::Bool(playing));
        Json::Object(o)
    };
    let found = |m: Option<&ambient::SavedMix>, name: bool| {
        m.map_or(Json::Null, |m| Json::String(if name { m.name.clone() } else { m.id.clone() }))
    };
    let parts = [
        ("mix", mix.to_json()),
        ("saved", Json::Array(saved.iter().map(ambient::SavedMix::to_json).collect())),
        ("legacy", legacy_json),
        ("active", channels(ambient::active_channels(&mix))),
        ("found", found(ambient::find_active(&mix, &saved), false)),
        ("own", found(ambient::find_active(&mix, &own), true)),
        ("applied", saved.get(pick).map_or(Json::Null, |s| ambient::apply_saved(&mix, s).to_json())),
        ("valid", valid.map_or(Json::Null, Json::string)),
        ("next", Json::string(&ambient::next_name(&saved, text(&c["base"])))),
    ];
    for (name, value) in parts {
        check(name, ts.get(name), value)?;
    }
    Ok(BTreeSet::new())
}

fn run_stable(c: &Value, ts: &Json) -> Outcome {
    let (a, b, other) = (parse(text(&c["a"]))?, parse(text(&c["b"]))?, parse(text(&c["c"]))?);
    let mut sync = SettingsSync::default();
    let first = sync.should_broadcast(&a);
    let changes = sync.receive(&a, &b);
    let rust = Json::Array(vec![
        Json::string(&stable_json(&a)),
        Json::string(&stable_json(&b)),
        Json::Bool(first),
        Json::Bool(changes),
        Json::Bool(sync.should_broadcast(&b)),
        Json::Bool(sync.should_broadcast(&other)),
    ]);
    // The answers hold stable JSON as text: comparing them compares that text exactly.
    check("stable", Some(ts), rust)
}

fn run_snippets(c: &Value, ts: &Json) -> Outcome {
    let trigger = text(&c["trigger"]);
    let OpenedList::Read { entries, .. } = snippets::open(Some(text(&c["list"])), &mut Names::default()) else {
        return Err("snippets not read".to_owned());
    };
    let rust = Json::Array(vec![
        Json::Bool(snippets::is_valid_trigger(trigger)),
        Json::Bool(snippets::is_trigger_unique(trigger, &entries, c["exclude"].as_str())),
    ]);
    check("snippets", Some(ts), rust)
}

fn run(c: &Value, ts: &Json) -> Outcome {
    match text(&c["op"]) {
        "defaults" => {
            let settings = Settings::default();
            compare(&object_of(Some(ts))?, &settings, &[], &[])
        }
        "load" => run_load(c, ts),
        "import" => run_import(c, ts),
        "location" => run_location(c, ts),
        "ambient" => run_ambient(c, ts),
        "stable" => run_stable(c, ts),
        "snippets" => run_snippets(c, ts),
        other => Err(format!("unknown operation {other}")),
    }
}

fn execute() -> Result<bool, String> {
    let mut seeds: Vec<u64> = Vec::new();
    let mut count = 20_000u64;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let value = args.next().and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| format!("{a} needs a number"))?;
        match a.as_str() {
            "--seed" => seeds.push(value),
            "--cases" => count = value,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if seeds.is_empty() {
        seeds = vec![1, 2, 3];
    }
    let mut all_equal = true;
    for seed in seeds {
        let cases: Vec<Value> = (0..count).map(|i| case(seed, i, Settings::FIELDS)).collect();
        let ts = in_batches(&cases, BATCH, BATCHES_AT_ONCE, &format!("s{seed}"), |batch, label| {
            let input = serde_json::to_string(batch).map_err(|e| e.to_string())?;
            ask("config", &input, &[], label)
        })?;
        if ts.len() != cases.len() {
            return Err(format!("the TS answered for {} cases out of {count}", ts.len()));
        }
        let mut differences = Vec::new();
        let mut meant: BTreeMap<&str, usize> = BTreeMap::new();
        let mut with_meant = 0usize;
        let mut run_by_op: BTreeMap<String, usize> = BTreeMap::new();
        for (i, (c, t)) in cases.iter().zip(&ts).enumerate() {
            *run_by_op.entry(text(&c["op"]).to_owned()).or_default() += 1;
            let outcome = match t["ok"].as_str() {
                Some(answer) => parse(answer).and_then(|answer| run(c, &answer)),
                None => Err(format!("the TS failed: {}", t["errore"])),
            };
            match outcome {
                Ok(met) => {
                    with_meant += usize::from(!met.is_empty());
                    met.into_iter().for_each(|why| *meant.entry(why).or_default() += 1);
                }
                Err(why) => differences.push((i, why)),
            }
        }
        println!("seed {seed}: {count} cases, {} differences", differences.len());
        println!("  by operation: {run_by_op:?}");
        println!("  cases with a difference on purpose: {with_meant}: {meant:?}");
        all_equal &= differences.is_empty();
        for (i, why) in differences.iter().take(6) {
            println!("--- case {i}: {}\n  {why}", cases[*i]);
        }
    }
    Ok(all_equal)
}

fn main() -> ExitCode {
    match execute() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(m) => {
            eprintln!("{m}");
            ExitCode::from(2)
        }
    }
}
