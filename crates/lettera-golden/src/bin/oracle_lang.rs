//! `oracle_lang`: the oracle of `lettera-lang` (lot 10a of Phase 1): counts, word frequency, writing statistics
//! and session.
//!
//! It generates cases (`generate_lang`), has the TypeScript answer them in one go (`bun run oracolo:lang`, with
//! `TZ=UTC`), answers them with `lettera_lang` and compares the two JSON values. What differs on purpose is
//! handled, and counted, like this:
//!
//! - a broken statistics file: the Rust side has to refuse it, whatever the TypeScript does with it;
//! - a date that is not one, where the longest streak is computed: the TypeScript gets the records without it,
//!   and the Rust, which gets all of them, has to give the same, plus a streak of one for that day on its own;
//! - characters that the JavaScript of the oracle (Node) knows from a newer Unicode than the Rust tables do: they
//!   are replaced with U+FFFF, which is nothing for both, before either side sees the case;
//! - keys that are not known, in `applyRetention` and `mergeWritingStats`: the TypeScript drops them, the Rust
//!   keeps them.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracle_lang -- [--seed N]... [--cases N]
//! ```
//!
//! Exits with 0 if there are no differences, 1 if there are, 2 if something went wrong.

use std::collections::{BTreeMap, BTreeSet};
use std::process::ExitCode;

use lettera_golden::generate_lang::case;
use lettera_golden::oracle::{ask, in_batches};
use lettera_doc::{Node, Selection, State};
use lettera_lang::date::Day;
use lettera_lang::language::Language;
use lettera_lang::session::{apply_flush, Session};
use lettera_lang::stats::{self, DeviceCount, WritingStats};
use lettera_lang::{count, dialogue, focus, frequency, synonym};
use lettera_model::from_json;
use serde::Serialize;
use serde_json::{json, Value};

const BATCH: usize = 2000;
const BATCHES_AT_ONCE: usize = 4;

/// The value as it reads back from its JSON text: numbers parse the same way on both sides.
fn value(x: &impl Serialize) -> Result<Value, String> {
    let text = serde_json::to_string(x).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

fn string<'v>(v: &'v Value, key: &str) -> Result<&'v str, String> {
    v[key].as_str().ok_or_else(|| format!("no string {key}"))
}

fn float(v: &Value, key: &str) -> Result<f64, String> {
    v[key].as_f64().ok_or_else(|| format!("no number {key}"))
}

fn day(v: &Value) -> Result<Day, String> {
    Day::parse(string(v, "today")?).ok_or_else(|| "today is not a day".to_owned())
}

fn parse_stats(v: &Value) -> Result<WritingStats, String> {
    serde_json::from_value(v.clone()).map_err(|e| e.to_string())
}

fn rust_side(case: &Value) -> Result<Value, String> {
    let stats_of = |key: &str| parse_stats(&case[key]);
    match string(case, "op")? {
        "count" => {
            let doc = from_json(&case["doc"].to_string()).map_err(|e| e.to_string())?;
            let text = frequency::plain_text(&doc);
            Ok(json!({
                "words": count::words(&doc),
                "characters": count::characters(&doc),
                "frequency": value(&frequency::analyze(&text, 2))?,
                // The space between two blocks is not the same: that there is one is enough.
                "textContent": text.split_ascii_whitespace().collect::<Vec<_>>().join(" "),
            }))
        }
        "frequency" => {
            let min = float(case, "minLength")? as usize;
            value(&frequency::analyze(string(case, "text")?, min))
        }
        "upsert" => {
            let files: Vec<String> = serde_json::from_value(case["files"].clone()).map_err(|e| e.to_string())?;
            let count = DeviceCount {
                words: float(case, "words")?,
                seconds: float(case, "seconds")?,
                pomodoros: float(case, "pomodoros")?,
            };
            let device = case["device"].as_str();
            value(&stats::upsert_daily_record(&stats_of("stats")?, string(case, "date")?, count, &files, device))
        }
        "current" => value(&stats::current_streak(&stats_of("stats")?.daily, float(case, "goal")?, day(case)?)),
        "longest" => value(&stats::longest_streak(&stats_of("stats")?.daily, float(case, "goal")?)),
        "retention" => value(&stats::apply_retention(&stats_of("stats")?, day(case)?)),
        "lastn" => {
            let days = stats::last_n_days(&stats_of("stats")?.daily, float(case, "n")? as usize, day(case)?);
            value(&days.iter().map(|(date, words)| json!({ "date": date, "words": words })).collect::<Vec<_>>())
        }
        "alltime" => value(&stats::all_time_words(&stats_of("stats")?)),
        "merge" => value(&stats::merge(&stats_of("stats")?, &stats_of("cloud")?)),
        "receive" => value(&stats::receive(&stats_of("stats")?, &stats_of("cloud")?, day(case)?)),
        "duration" => value(&stats::format_duration(float(case, "seconds")?)),
        "session" => session(case),
        "dialogue" => {
            let found = dialogue::in_text(string(case, "text")?, language(case)?);
            value(&found.into_iter().map(|r| [r.start, r.end]).collect::<Vec<_>>())
        }
        "sentence" => {
            let state = paragraph(string(case, "text")?)?;
            let block = state.doc().child(0).ok_or("no paragraph")?;
            value(&focus::sentence(block, float(case, "at")? as usize).map(|r| [r.start, r.end]))
        }
        "synonym" => {
            let anchor = float(case, "from")? as usize + 1;
            let head = float(case, "to")? as usize + 1;
            let state = paragraph(string(case, "text")?)?.with_selection(Selection::Text { anchor, head });
            let target = synonym::target(&state.map_err(|e| e.to_string())?, language(case)?);
            Ok(target.map_or(Value::Null, |t| json!({ "from": t.from, "to": t.to, "text": t.text, "before": t.before })))
        }
        other => Err(format!("unknown operation: {other}")),
    }
}

fn language(case: &Value) -> Result<Option<Language>, String> {
    Ok(Language::from_code(string(case, "language")?))
}

/// A document with a paragraph.
fn paragraph(text: &str) -> Result<State, String> {
    let json = json!({ "type": "doc", "content": [{ "type": "paragraph", "content": [{ "type": "text", "text": text }] }] });
    let model = from_json(&json.to_string()).map_err(|e| e.to_string())?;
    Ok(State::new(Node::from_model(&model).map_err(|e| e.to_string())?))
}

fn session(case: &Value) -> Result<Value, String> {
    let mut all = parse_stats(&case["stats"])?;
    let (today, goal) = (day(case)?, float(case, "goal")?);
    let mut session = Session::new(float(case, "start")? as i64);
    let mut out = Vec::new();
    for event in case["events"].as_array().ok_or("no events")? {
        let now = float(event, "now")? as i64;
        out.push(match string(event, "kind")? {
            "edit" => {
                let words = |key| float(event, key).map(|n| n as usize);
                let changed = event["changed"].as_bool().ok_or("no changed")?;
                session.record_update(words("before")?, words("after")?, changed, now);
                Value::Null
            }
            "flush" => {
                let file = event["file"].as_str().filter(|f| !f.is_empty() && *f != "new");
                if let Some(flush) = session.flush(now) {
                    all = apply_flush(&all, flush, today, file, goal, "qui");
                }
                value(&all)?
            }
            _ => {
                let s = session.stats(now);
                json!({
                    "stats": {
                        "wordsWritten": s.words_written,
                        "activeMinutes": s.active_minutes,
                        "activeSeconds": s.active_seconds,
                        "wordsPerMinute": s.words_per_minute,
                    },
                    "unflushed": session.unflushed_words(),
                    "today": session.words_today(&all, today),
                })
            }
        });
    }
    Ok(Value::Array(out))
}

/// Every number as a float, so that `5` and `5.0` are equal.
fn floats(v: &mut Value) {
    match v {
        Value::Number(n) => *v = n.as_f64().map_or(Value::Null, |x| json!(x + 0.0)),
        Value::Array(items) => items.iter_mut().for_each(floats),
        Value::Object(map) => map.values_mut().for_each(floats),
        _ => {}
    }
}

/// Whether the longest streak is computed for this case, and there is a date that is not one among the records.
fn dates_that_are_not(case: &Value) -> bool {
    let computes = matches!(case["op"].as_str(), Some("longest" | "session"))
        && case["goal"].as_f64().is_some_and(|g| g > 0.0);
    computes && case["stats"]["daily"].as_array().is_some_and(|d| d.iter().any(|r| !is_a_date(r)))
}

fn is_a_date(record: &Value) -> bool {
    record["date"].as_str().and_then(Day::parse).is_some()
}

/// The case as the TypeScript gets it.
fn for_typescript(case: &Value) -> Value {
    let mut case = case.clone();
    if case["broken"] != true && dates_that_are_not(&case) {
        if let Some(daily) = case["stats"]["daily"].as_array_mut() {
            daily.retain(is_a_date);
        }
    }
    case
}

/// Makes the Rust answer comparable with the one the TypeScript gave on the records without the wrong dates.
fn without_wrong_dates(case: &Value, ts: &mut Value, rust: &mut Value) {
    let goal = case["goal"].as_f64().unwrap_or(0.0);
    let alone = case["stats"]["daily"]
        .as_array()
        .is_some_and(|d| d.iter().any(|r| !is_a_date(r) && r["wordsWritten"].as_f64().is_some_and(|w| w >= goal)));
    let floor = if alone { 1.0 } else { 0.0 };
    if case["op"] == "longest" {
        if let Some(n) = ts.as_f64() {
            *ts = json!(n.max(floor));
        }
        return;
    }
    // A session: each flush answers with the statistics, unchanged until something was flushed.
    let start = case["stats"].clone();
    let (Some(ts), Some(rust)) = (ts.as_array_mut(), rust.as_array_mut()) else { return };
    let mut flushed = false;
    for (t, r) in ts.iter_mut().zip(rust) {
        if t.get("daily").is_none() {
            continue;
        }
        if let Some(daily) = r["daily"].as_array_mut() {
            daily.retain(is_a_date);
        }
        let mut unchanged = start.clone();
        if let Some(daily) = unchanged["daily"].as_array_mut() {
            daily.retain(is_a_date);
        }
        floats(&mut unchanged);
        flushed |= *t != unchanged;
        if flushed {
            if let Some(n) = t["longestStreak"].as_f64() {
                t["longestStreak"] = json!(n.max(floor));
            }
        }
    }
}

/// Removes from the Rust answer the unknown keys that the TypeScript dropped. Returns how many.
fn drop_unknown(ts: &Value, rust: &mut Value) -> usize {
    match (ts, rust) {
        (Value::Object(t), Value::Object(r)) => {
            let before = r.len();
            r.retain(|k, _| !k.starts_with("x_") || t.contains_key(k));
            let here = before - r.len();
            here + r.iter_mut().map(|(k, v)| t.get(k).map_or(0, |t| drop_unknown(t, v))).sum::<usize>()
        }
        (Value::Array(t), Value::Array(r)) => t.iter().zip(r).map(|(t, r)| drop_unknown(t, r)).sum(),
        _ => 0,
    }
}

#[derive(Default)]
struct Tally {
    by_operation: BTreeMap<String, usize>,
    broken: usize,
    broken_ts_answered: usize,
    wrong_dates: usize,
    kept_keys: usize,
    both_refused: usize,
}

fn compare(case: &Value, answer: &Value, tally: &mut Tally) -> Result<Option<String>, String> {
    let rust = rust_side(case);
    if case["broken"] == true {
        tally.broken += 1;
        tally.broken_ts_answered += usize::from(answer.get("errore").is_none());
        return Ok(rust.ok().map(|r| format!("a broken file was read: {r}")));
    }
    if let Some(error) = answer.get("errore") {
        return Ok(match rust {
            Err(_) => {
                tally.both_refused += 1;
                None
            }
            Ok(r) => Some(format!("TS throws {error}, Rust {r}")),
        });
    }
    let mut rust = match rust {
        Ok(r) => r,
        Err(e) => return Ok(Some(format!("Rust refuses: {e}"))),
    };
    let mut ts = answer["out"].clone();
    floats(&mut ts);
    floats(&mut rust);
    if dates_that_are_not(case) {
        tally.wrong_dates += 1;
        without_wrong_dates(case, &mut ts, &mut rust);
    }
    if matches!(case["op"].as_str(), Some("retention" | "merge" | "receive")) {
        tally.kept_keys += usize::from(drop_unknown(&ts, &mut rust) > 0);
    }
    Ok((ts != rust).then(|| format!("\n  TS:   {ts}\n  Rust: {rust}")))
}

/// Every string of the value.
fn strings<'v>(v: &'v mut Value, visit: &mut impl FnMut(&'v mut String)) {
    match v {
        Value::String(s) => visit(s),
        Value::Array(items) => items.iter_mut().for_each(|v| strings(v, visit)),
        Value::Object(map) => map.values_mut().for_each(|v| strings(v, visit)),
        _ => {}
    }
}

/// The characters of the cases on which the two Unicode versions disagree.
#[allow(clippy::unwrap_used)] // A constant pattern.
fn unknown_to_rust(cases: &mut [Value]) -> Result<BTreeSet<char>, String> {
    let mut all = BTreeSet::new();
    for case in cases {
        strings(case, &mut |s| all.extend(s.chars().filter(|c| !c.is_ascii())));
    }
    let chars: String = all.iter().collect();
    let text = json!([{ "op": "unicode", "chars": chars }]).to_string();
    let answer = ask("lang", &text, &[("TZ", "UTC")], "unicode")?;
    let answers = answer.first().and_then(|a| a["out"].as_array()).ok_or("no answer on the characters")?;
    if answers.len() != all.len() {
        return Err("the characters and the answers on them do not match".to_owned());
    }
    let of_word = regress::Regex::with_flags(r"[\p{L}\p{M}\p{N}\p{Cf}]", "u").unwrap();
    Ok(all
        .into_iter()
        .zip(answers)
        .filter(|(c, a)| {
            let one = c.to_string();
            a[0] != of_word.find(&one).is_some() || a[1] != one.to_lowercase()
        })
        .map(|(c, _)| c)
        .collect())
}

fn execute(args: &[String]) -> Result<bool, String> {
    let mut seeds: Vec<u64> = Vec::new();
    let mut count = 10_000u64;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut number = || {
            it.next().and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| format!("{a} needs a number"))
        };
        match a.as_str() {
            "--seed" => seeds.push(number()?),
            "--cases" => count = number()?,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if seeds.is_empty() {
        seeds = vec![1, 2, 3];
    }
    let mut all_equal = true;
    for seed in seeds {
        let mut cases: Vec<Value> = (0..count).map(|i| case(seed, i)).collect();
        let unknown = unknown_to_rust(&mut cases)?;
        let mut replaced = 0;
        for case in &mut cases {
            let mut found = false;
            strings(case, &mut |s| {
                if s.contains(|c| unknown.contains(&c)) {
                    // As long as before: a case may have positions in the text.
                    let hidden = |c: char| (if unknown.contains(&c) { '\u{ffff}' } else { c }, c.len_utf16());
                    let same_length = |(new, units): (char, usize)| std::iter::repeat_n(new, units / new.len_utf16());
                    *s = s.chars().map(hidden).flat_map(same_length).collect();
                    found = true;
                }
            });
            replaced += usize::from(found);
        }
        let inputs: Vec<Value> = cases.iter().map(for_typescript).collect();
        let answers = in_batches(&inputs, BATCH, BATCHES_AT_ONCE, &format!("s{seed}"), |batch, label| {
            let text = serde_json::to_string(batch).map_err(|e| e.to_string())?;
            ask("lang", &text, &[("TZ", "UTC")], label)
        })?;
        if answers.len() != cases.len() {
            return Err(format!("the TS answered {} cases out of {}", answers.len(), cases.len()));
        }
        let mut tally = Tally::default();
        let mut differences = Vec::new();
        for (i, (c, answer)) in cases.iter().zip(&answers).enumerate() {
            *tally.by_operation.entry(c["op"].as_str().unwrap_or("?").to_owned()).or_default() += 1;
            if let Some(d) = compare(c, answer, &mut tally)? {
                differences.push((i, d));
            }
        }
        println!("seed {seed}: {count} cases, {} differences", differences.len());
        println!("  by operation: {:?}", tally.by_operation);
        println!(
            "  on purpose: {} broken files refused (TS answered {}), {} with a date that is not one, {} with \
             unknown keys that only Rust keeps; refused by both: {}",
            tally.broken, tally.broken_ts_answered, tally.wrong_dates, tally.kept_keys, tally.both_refused
        );
        let codes: Vec<String> = unknown.iter().map(|&c| format!("U+{:04X}", u32::from(c))).collect();
        println!("  characters newer in Node than in the Rust tables: {codes:?}, replaced in {replaced} cases");
        all_equal &= differences.is_empty();
        for (i, d) in differences.iter().take(5) {
            let input: String = cases[*i].to_string().chars().take(3000).collect();
            println!("--- case {i}: {d}\n  input: {input}");
        }
    }
    Ok(all_equal)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match execute(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(2)
        }
    }
}
