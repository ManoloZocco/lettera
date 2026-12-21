//! `oracle_read`: the oracle of reading Markdown up to the HTML (task 5a of Phase 1).
//!
//! It generates Markdown (`generate_read`), writes it to a file, has the TypeScript convert it in
//! one go (`bun run oracolo:leggi`: `marked.parse` with Lettera's extensions), converts it with
//! `lettera_formats::markdown::to_unsanitized_html` and compares, byte for byte.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracle_read -- [--seed N]... [--documents N]
//!     [--generator write|fragments|lines]... [--dir DIR]... [--json FILE]...
//!     [--reduce K] [--fixture FILE] [--show K]
//! ```
//!
//! - `--seed N`: the seed (repeatable: several seeds are run in a row); default 1;
//! - `--documents N`: how many documents per seed and per generator; default 10000;
//! - `--generator G`: which generator (repeatable): `write` (the Markdown that `write` writes
//!   for the documents of `generate_md`), `fragments` (fragments of every construct, nested and
//!   mangled), `lines` (random lines from a vocabulary), `special` (the hand-written cases, only
//!   one for each corner, without a seed). Default: the first three;
//! - `--dir DIR`: instead of generating, tries every `.md` of a folder (subfolders too, except the
//!   `README.md` files: for example marked's `test/specs`, or `tests/golden`);
//! - `--json FILE`: instead of generating, tries the `markdown` field of every entry of a JSON file
//!   of examples (like marked's `commonmark.0.31.2.json` and `gfm.0.29.json`);
//! - `--reduce K`: for the first K differences, looks for the minimal case (more rounds of the
//!   TS oracle);
//! - `--show K`: how many differences to show in full; default 3;
//! - `--fixture FILE`: instead of comparing, writes to FILE the documents with the TS HTML
//!   (the fast test of `lettera-formats` reads them, without bun).
//!
//! Exits with 0 if there are no differences, 1 if there are, 2 if something went wrong.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use lettera_formats::markdown::to_unsanitized_html;
use lettera_golden::generate_read::{from_fragments, from_lines, from_write, special, SPECIAL};
use lettera_golden::oracle::{ask, in_batches, md_in_folder};
use serde_json::{json, Value};

/// The output of the TS oracle for a Markdown.
#[derive(Clone, PartialEq, Eq, Debug)]
enum Output {
    Html(String),
    Error(String),
}

/// How many Markdown documents per vitest process, and how many processes at once.
const BATCH: usize = 5000;
const BATCHES_AT_ONCE: usize = 2;

fn ts_side(docs: &[String], label: &str) -> Result<Vec<Output>, String> {
    in_batches(docs, BATCH, BATCHES_AT_ONCE, label, |batch, label| {
        let input = serde_json::to_string(batch).map_err(|e| e.to_string())?;
        let entries = ask("leggi", &input, &[], label)?;
        Ok(entries
            .iter()
            .map(|v| match v.get("errore").and_then(Value::as_str) {
                Some(e) => Output::Error(e.to_owned()),
                None => Output::Html(v.get("html").and_then(Value::as_str).unwrap_or_default().to_owned()),
            })
            .collect())
    })
}

/// The comparison between the two sides. "Same" also holds when both fail.
fn same(ts: &Output, rust: &Result<String, String>) -> bool {
    match (ts, rust) {
        (Output::Html(a), Ok(b)) => a == b,
        (Output::Error(_), Err(_)) => true,
        _ => false,
    }
}

fn rust(md: &str) -> Result<String, String> {
    to_unsanitized_html(md).map_err(|e| e.to_string())
}

/// The 64-bit FNV-1a fingerprint (the same as in the test of `lettera-formats`).
fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3))
}

fn show(s: &str) -> String {
    format!("{s:?}")
}

/// Reduces a Markdown that gives a difference, removing pieces while it still gives one.
fn reduce(md: &str, label: &str) -> Result<String, String> {
    let mut current: Vec<char> = md.chars().collect();
    for round in 0..80 {
        let mut candidates: Vec<Vec<char>> = Vec::new();
        let mut size = current.len() / 2;
        while size >= 1 {
            let mut start = 0;
            while start < current.len() {
                let end = (start + size).min(current.len());
                let mut c = current[..start].to_vec();
                c.extend_from_slice(&current[end..]);
                candidates.push(c);
                start += size;
            }
            size /= 2;
        }
        // Whole lines too.
        let text: String = current.iter().collect();
        let lines: Vec<&str> = text.split('\n').collect();
        if lines.len() > 1 {
            for i in 0..lines.len() {
                let mut v = lines.clone();
                v.remove(i);
                candidates.push(v.join("\n").chars().collect());
            }
        }
        candidates.sort();
        candidates.dedup();
        candidates.retain(|c| c.len() < current.len());
        candidates.sort_by_key(Vec::len);
        candidates.truncate(4000);
        if candidates.is_empty() {
            break;
        }
        let strings: Vec<String> = candidates.iter().map(|c| c.iter().collect()).collect();
        let ts = ts_side(&strings, &format!("{label}-r{round}"))?;
        match strings.iter().zip(&ts).find(|(s, u)| !same(u, &rust(s))) {
            Some((s, _)) => current = s.chars().collect(),
            None => break,
        }
    }
    Ok(current.iter().collect())
}

struct Options {
    seeds: Vec<u64>,
    documents: u64,
    generators: Vec<String>,
    dirs: Vec<String>,
    json: Vec<String>,
    to_reduce: usize,
    to_show: usize,
    fixture: Option<String>,
}

fn read_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        seeds: Vec::new(),
        documents: 10_000,
        generators: Vec::new(),
        dirs: Vec::new(),
        json: Vec::new(),
        to_reduce: 0,
        to_show: 3,
        fixture: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().cloned().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "--seed" => o.seeds.push(value("--seed")?.parse().map_err(|_| "invalid seed")?),
            "--documents" => o.documents = value("--documents")?.parse().map_err(|_| "invalid number")?,
            "--generator" => {
                let g = value("--generator")?;
                if !["write", "fragments", "lines", "special"].contains(&g.as_str()) {
                    return Err(format!("unknown generator: {g}"));
                }
                o.generators.push(g);
            }
            "--dir" => o.dirs.push(value("--dir")?),
            "--json" => o.json.push(value("--json")?),
            "--reduce" => o.to_reduce = value("--reduce")?.parse().map_err(|_| "invalid number")?,
            "--show" => o.to_show = value("--show")?.parse().map_err(|_| "invalid number")?,
            "--fixture" => o.fixture = Some(value("--fixture")?),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if o.seeds.is_empty() {
        o.seeds.push(1);
    }
    if o.generators.is_empty() {
        o.generators = ["write", "fragments", "lines"].map(str::to_owned).to_vec();
    }
    Ok(o)
}

/// Compares a set of Markdown documents with the TS; `names` says where each one comes from. True
/// if equal.
fn compare(name: &str, docs: &[String], names: &[String], o: &Options, label: &str) -> Result<bool, String> {
    let start = std::time::Instant::now();
    let ts = ts_side(docs, label)?;
    let ts_time = start.elapsed();
    if ts.len() != docs.len() {
        return Err(format!("the TS answered for {} documents out of {}", ts.len(), docs.len()));
    }
    let start = std::time::Instant::now();
    let rs: Vec<Result<String, String>> = docs.iter().map(|d| rust(d)).collect();
    let rust_time = start.elapsed();

    let differences: Vec<usize> = (0..docs.len()).filter(|&i| !same(&ts[i], &rs[i])).collect();
    let ts_errors = ts.iter().filter(|u| matches!(u, Output::Error(_))).count();
    let rust_errors = rs.iter().filter(|r| r.is_err()).count();
    println!(
        "{name}: {} documents, {} differences, errors in both {} (TS {ts_errors}, Rust {rust_errors}) (TS {ts_time:.1?}, Rust {rust_time:.1?})",
        docs.len(),
        differences.len(),
        ts.iter().zip(&rs).filter(|(u, r)| matches!(u, Output::Error(_)) && r.is_err()).count(),
    );
    for (k, &i) in differences.iter().enumerate().take(o.to_show.max(o.to_reduce)) {
        let reduced = k < o.to_reduce;
        let (md, ts_out, rust_out) = if reduced {
            let minimal = reduce(&docs[i], &format!("{label}-d{i}"))?;
            let u = ts_side(std::slice::from_ref(&minimal), &format!("{label}-m{i}"))?;
            let r = rust(&minimal);
            (minimal, u.into_iter().next().unwrap_or(Output::Error("no answer".into())), r)
        } else {
            (docs[i].clone(), ts[i].clone(), rs[i].clone())
        };
        println!("--- {} ({}){}", i, names.get(i).map_or("", String::as_str), if reduced { " reduced" } else { "" });
        println!("md:   {}", show(&md));
        match &ts_out {
            Output::Html(h) => println!("TS:   {}", show(h)),
            Output::Error(e) => println!("TS:   error: {e}"),
        }
        match &rust_out {
            Ok(h) => println!("Rust: {}", show(h)),
            Err(e) => println!("Rust: error: {e}"),
        }
    }
    Ok(differences.is_empty())
}

fn execute(args: &[String]) -> Result<bool, String> {
    let o = read_options(args)?;
    let mut all_equal = true;

    if !o.dirs.is_empty() || !o.json.is_empty() {
        let mut entries: Vec<(String, String)> = Vec::new();
        for c in &o.dirs {
            md_in_folder(Path::new(c), &mut entries)?;
        }
        for f in &o.json {
            let read: Value = serde_json::from_str(&fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| e.to_string())?;
            for (i, v) in read.as_array().ok_or("the JSON is not an array")?.iter().enumerate() {
                if let Some(md) = v.get("markdown").and_then(Value::as_str) {
                    entries.push((format!("{f}#{i}"), md.to_owned()));
                }
            }
        }
        let (names, docs): (Vec<String>, Vec<String>) = entries.into_iter().unzip();
        if let Some(file) = &o.fixture {
            // Large files (the novel) are not frozen whole: length and FNV-1a fingerprint.
            let ts = ts_side(&docs, "fixture-file")?;
            let mut entries = Vec::new();
            for (name, u) in names.iter().zip(&ts) {
                let Output::Html(html) = u else { return Err(format!("{name}: TS error")) };
                let name = name.strip_prefix("./").unwrap_or(name);
                entries.push(if html.len() > 100_000 {
                    json!({ "nome": name, "byte": html.len(), "fnv": format!("{:016x}", fnv1a(html.as_bytes())) })
                } else {
                    json!({ "nome": name, "html": html })
                });
            }
            fs::write(file, serde_json::to_string(&entries).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            println!("the file {file} holds {} documents", entries.len());
            return Ok(true);
        }
        return compare("file", &docs, &names, &o, "file");
    }

    for seed in &o.seeds {
        for g in &o.generators {
            let docs: Vec<String> = (0..o.documents)
                .map(|i| match g.as_str() {
                    "write" => from_write(*seed, i),
                    "fragments" => from_fragments(*seed, i),
                    "special" => special(i),
                    _ => from_lines(*seed, i),
                })
                .take(if g == "special" { SPECIAL.len() } else { usize::MAX })
                .collect();
            if let Some(file) = &o.fixture {
                let ts = ts_side(&docs, &format!("s{seed}{g}"))?;
                let entries: Vec<Value> = docs
                    .iter()
                    .zip(&ts)
                    .filter_map(|(md, u)| match u {
                        Output::Html(h) => Some(json!({ "md": md, "html": h })),
                        Output::Error(_) => None,
                    })
                    .collect();
                let existing: Vec<Value> = fs::read_to_string(file)
                    .ok()
                    .and_then(|t| serde_json::from_str(&t).ok())
                    .unwrap_or_default();
                let all: Vec<Value> = if g == &o.generators[0] && seed == &o.seeds[0] { entries } else { [existing, entries].concat() };
                fs::write(file, serde_json::to_string(&all).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                println!("seed {seed} {g}: the file {file} now holds {} documents", all.len());
                continue;
            }
            let names: Vec<String> = (0..docs.len()).map(|i| format!("{g} {seed}/{i}")).collect();
            if !compare(&format!("seed {seed} {g}"), &docs, &names, &o, &format!("s{seed}{g}"))? {
                all_equal = false;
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
