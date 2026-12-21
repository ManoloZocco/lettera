//! `oracle_odt`: the oracle of ODT writing on generated documents (task 7a of Phase 1).
//!
//! It generates documents and export options (`generate_odt`), has the TypeScript write them in one go
//! (`bun run oracolo:odt`, the `buildOdt` of the app), writes them with `lettera_formats::odt::write` and
//! compares the packages: the names of the entries and their order, then every part byte for byte. That is
//! stricter than comparing the normalized packages. A case that both sides refuse counts as equal.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracle_odt -- [--seed N]... [--documents N] [--reduce K]
//! ```
//!
//! - `--seed N`: the seed (repeatable); default 1;
//! - `--documents N`: how many documents per seed; default 5000;
//! - `--reduce K`: for the first K differences, looks for the minimal case (more rounds of the TS oracle).
//!
//! Exits with 0 if there are no differences, 1 if there are, 2 if something went wrong.

use std::collections::BTreeMap;
use std::io::{Cursor, Read};
use std::process::ExitCode;

use lettera_formats::odt::write;
use lettera_golden::generate_odt::case;
use lettera_golden::odt::{from_hex, options_from_json};
use lettera_golden::oracle::{ask, in_batches};
use lettera_model::{from_json, to_json};
use serde_json::{json, Value};

const BATCH: usize = 1000;
const BATCHES_AT_ONCE: usize = 4;

/// The package that one side wrote, or why it did not.
type Output = Result<Vec<u8>, String>;

fn ts_side(cases: &[Value], label: &str) -> Result<Vec<Output>, String> {
    in_batches(cases, BATCH, BATCHES_AT_ONCE, label, |batch, label| {
        let text = serde_json::to_string(batch).map_err(|e| e.to_string())?;
        ask("odt", &text, &[], label)?
            .iter()
            .map(|v| match v["errore"].as_str() {
                Some(e) => Ok(Err(e.to_owned())),
                None => from_hex(v["zip"].as_str().ok_or("the TS gave no package")?).map(Ok),
            })
            .collect()
    })
}

fn rust_side(case: &Value) -> Result<Output, String> {
    let doc = from_json(&case["doc"].to_string()).map_err(|e| e.to_string())?;
    let options = options_from_json(&case["options"])?;
    Ok(write(&doc, &options).map_err(|e| e.to_string()))
}

/// The entries of a package, in order.
fn entries(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| e.to_string())?;
    (0..archive.len())
        .map(|i| {
            let mut file = archive.by_index(i).map_err(|e| e.to_string())?;
            let name = file.name().map_err(|e| e.to_string())?.into_owned();
            let mut data = Vec::new();
            file.read_to_end(&mut data).map_err(|e| e.to_string())?;
            Ok((name, data))
        })
        .collect()
}

/// The first difference between the two sides, if there is one.
fn difference(ts: &Output, rust: &Output) -> Result<Option<String>, String> {
    let (ts, rust) = match (ts, rust) {
        (Err(_), Err(_)) => return Ok(None),
        (Ok(_), Err(e)) => return Ok(Some(format!("only Rust refuses: {e}"))),
        (Err(e), Ok(_)) => return Ok(Some(format!("only the TS refuses: {e}"))),
        (Ok(ts), Ok(rust)) => (entries(ts)?, entries(rust)?),
    };
    let names = |e: &[(String, Vec<u8>)]| e.iter().map(|(n, _)| n.clone()).collect::<Vec<_>>();
    if names(&ts) != names(&rust) {
        return Ok(Some(format!("entries: TS {:?}, Rust {:?}", names(&ts), names(&rust))));
    }
    for ((name, a), (_, b)) in ts.iter().zip(&rust) {
        if a != b {
            let at = a.iter().zip(b).position(|(x, y)| x != y).unwrap_or_else(|| a.len().min(b.len()));
            let around = |s: &[u8]| {
                let from = at.saturating_sub(120).min(s.len());
                String::from_utf8_lossy(&s[from..(at + 200).min(s.len())]).into_owned()
            };
            return Ok(Some(format!("{name}, byte {at}:\n  TS:   {:?}\n  Rust: {:?}", around(a), around(b))));
        }
    }
    Ok(None)
}

/// The simpler versions of a case: one value less, a shorter text, a node replaced by its children.
fn candidates(value: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    match value {
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                let mut less = items.clone();
                less.remove(i);
                out.push(Value::Array(less));
                if let Some(children) = item["content"].as_array() {
                    let mut lifted = items.clone();
                    lifted.splice(i..=i, children.clone());
                    out.push(Value::Array(lifted));
                }
                for smaller in candidates(item) {
                    let mut changed = items.clone();
                    changed[i] = smaller;
                    out.push(Value::Array(changed));
                }
            }
        }
        Value::Object(map) => {
            for (key, child) in map {
                if !matches!(key.as_str(), "type" | "doc" | "options") {
                    let mut less = map.clone();
                    less.remove(key);
                    out.push(Value::Object(less));
                }
                for smaller in candidates(child) {
                    let mut changed = map.clone();
                    changed.insert(key.clone(), smaller);
                    out.push(Value::Object(changed));
                }
            }
        }
        Value::String(s) if s.chars().count() > 1 => {
            let chars: Vec<char> = s.chars().collect();
            for part in [&chars[..chars.len() / 2], &chars[chars.len() / 2..], &chars[1..], &chars[..chars.len() - 1]] {
                out.push(json!(part.iter().collect::<String>()));
            }
        }
        _ => {}
    }
    out
}

fn reduce(mut case: Value, label: &str) -> Result<Value, String> {
    for round in 0..80 {
        let mut tries = candidates(&case);
        tries.retain(|c| rust_side(c).is_ok());
        tries.sort_by_cached_key(|c| c.to_string().len());
        tries.truncate(2000);
        let ts = ts_side(&tries, &format!("{label}-r{round}"))?;
        let mut found = None;
        for (c, t) in tries.iter().zip(&ts) {
            if difference(t, &rust_side(c)?)?.is_some() {
                found = Some(c.clone());
                break;
            }
        }
        match found {
            Some(c) => case = c,
            None => break,
        }
    }
    Ok(case)
}

fn execute(args: &[String]) -> Result<bool, String> {
    let mut seeds: Vec<u64> = Vec::new();
    let mut documents = 5000u64;
    let mut to_reduce = 0usize;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || {
            it.next().and_then(|v| v.parse::<u64>().ok()).ok_or_else(|| format!("{a} needs a number"))
        };
        match a.as_str() {
            "--seed" => seeds.push(value()?),
            "--documents" => documents = value()?,
            "--reduce" => to_reduce = value()? as usize,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if seeds.is_empty() {
        seeds.push(1);
    }

    let mut all_equal = true;
    for seed in seeds {
        let mut cases = Vec::new();
        for i in 0..documents {
            let (doc, options) = case(seed, i);
            let doc: Value = serde_json::from_str(&to_json(&doc)).map_err(|e| format!("document {i}: {e}"))?;
            cases.push(json!({ "doc": doc, "options": options }));
        }
        let start = std::time::Instant::now();
        let ts = ts_side(&cases, &format!("s{seed}"))?;
        let ts_time = start.elapsed();
        if ts.len() != cases.len() {
            return Err(format!("the TS answered for {} documents out of {}", ts.len(), cases.len()));
        }
        let mut differences = Vec::new();
        let mut refused = 0;
        // Why both sides refused: how many cases for each pair of messages.
        let mut reasons: BTreeMap<(String, String), usize> = BTreeMap::new();
        let mut bytes = 0;
        for (i, (c, t)) in cases.iter().zip(&ts).enumerate() {
            let r = rust_side(c).map_err(|e| format!("seed {seed}, document {i}: {e}"))?;
            if let (Err(a), Err(b)) = (t, &r) {
                refused += 1;
                *reasons.entry((a.clone(), b.clone())).or_default() += 1;
            }
            bytes += r.as_ref().map_or(0, Vec::len);
            if let Some(d) = difference(t, &r)? {
                differences.push((i, d));
            }
        }
        println!(
            "seed {seed}: {documents} documents, {} differences, {refused} refused by both sides \
             ({bytes} bytes of ODT, TS {ts_time:.1?})",
            differences.len()
        );
        all_equal &= differences.is_empty();
        for ((ts, rust), count) in &reasons {
            println!("  refused {count}: TS {ts:?}, Rust {rust:?}");
        }
        for (k, (i, d)) in differences.iter().enumerate().take(to_reduce.max(3)) {
            println!("--- document {i}: {d}");
            if k < to_reduce {
                let minimal = reduce(cases[*i].clone(), &format!("s{seed}-d{i}"))?;
                let t = ts_side(std::slice::from_ref(&minimal), &format!("s{seed}-m{i}"))?;
                let found = difference(&t[0], &rust_side(&minimal)?)?.unwrap_or_default();
                println!("minimal case: {minimal}\n{found}");
            }
        }
    }
    Ok(all_equal)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match execute(&args) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(m) => {
            eprintln!("{m}");
            ExitCode::from(2)
        }
    }
}
