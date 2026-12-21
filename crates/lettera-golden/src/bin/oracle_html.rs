//! `oracle_html`: the oracle for HTML to document (task 5b of Phase 1).
//!
//! It generates inputs (Markdown or raw HTML), has the app's TypeScript process them in one go in the
//! system WebKit (`bun run oracolo:html`, `scripts/oracolo/html.entry.ts`), processes them with
//! `lettera_formats::html` and compares the outputs: the document as JSON or, for `sanitize`, the
//! sanitized HTML. Run it with `scripts/oracolo/html.sh`, which builds what it
//! needs first.
//!
//! ```text
//! scripts/oracolo/html.sh [--seed N]... [--documents N] [--kind md|html|saved|sanitize]...
//!     [--generator G]... [--dir DIR]... [--payload FILE]...
//!     [--reduce K] [--show K] [--fixture FILE]
//! ```
//!
//! - `--kind`: the path: `md` (a Markdown file), `html` (raw HTML as an importer would give it),
//!   `saved` (HTML of a saved document), `sanitize` (DOMPurify only). Default: `md`, `html`, `saved`;
//! - `--generator G`: for `md` `write`, `fragments`, `lines`, `special` (as in `oracolo_leggi`);
//!   for the others `soup`, `tree`, `special`, `styles`, `deep`. Default: all but `special` and `deep`,
//!   and `styles` only for `html`;
//! - `--dir DIR`: for `md`, every `.md` of a folder; `--payload FILE`: for the other kinds, a JSON
//!   file with an array of HTML strings (DOMPurify's known attacks);
//! - `--reduce K`: for the first K differences, look for the smallest case; `--show K`: how many
//!   to show;
//! - `--fixture FILE`: instead of comparing, ask the TS again for the outputs of the cases in the file
//!   (`k` the kind, `t` the text, `c` the folder: a new case needs only these) and write them there. The
//!   fast test of `lettera-formats` reads them, with no WebKit.
//!
//! Known differences, about one in 10000 of the `soup` and `fragments` documents and none in the others:
//!
//! - some end tags (`</sub>`, `</optgroup>`, unknown ones) with a `foreignObject` or an `ms` never closed
//!   in between (`<optgroup><math><ms></optgroup>x`): WebKit ignores them, and what follows is lost if
//!   the sanitizer takes the element away; html5ever closes the element, and the text stays;
//! - after a reference to a character that does not exist (`&#0;`) WebKit still accepts a `<frameset>`,
//!   and the document is empty: Rust keeps the text;
//! - white space in a table before a `<!DOCTYPE>`: html5ever takes it out of the table together with the
//!   text that follows, WebKit leaves it there; and white space after `</html>`, which html5ever puts in
//!   the formatting tag to reopen (`<h4><i></h4></html> x`) and WebKit before it;
//! - a NUL right after a `<` that opens no tag: WebKit reads it as `\u{fffd}`, html5ever drops it;
//! - a few colors, written in another way ([`lettera_formats`], `html/color.rs`);
//! - beyond 510 nested elements, where WebKit closes one to open the next, the formatting tags (`b`)
//!   and the list items: the text is all there, but it can be in another of the deepest elements.
//!
//! The white space at the start of sanitized HTML is not compared: from a character reference (`&#9;`)
//! WebKit keeps it and the specification drops it, and it is never content.
//!
//! Exits with 0 if there are no differences, 1 if there are, 2 if something went wrong.

use std::fs;
use std::path::Path;
use std::process::ExitCode;

use lettera_formats::html::{self, Source};
use lettera_golden::generate_html::{from_deep, from_soup, from_tree, special as html_special, styled, SPECIAL as HTML_SPECIAL};
use lettera_golden::genera_leggi::{da_frammenti, da_righe, da_scrivi, da_speciali as md_special, SPECIALI as MD_SPECIAL};
use lettera_golden::oracolo::{a_lotti, chiedi, md_di_cartella};
use lettera_model::to_json;
use serde_json::{json, Value};

/// One input: the kind, the text, and the document's folder (only for `md`).
#[derive(Clone, Debug, PartialEq, Eq)]
struct Input {
    kind: String,
    text: String,
    dir: Option<String>,
}

/// What one side gives: the document as JSON or, for the kind `sanitize`, the HTML; or its error.
type Output = Result<String, String>;

const BATCH: usize = 2500;
const BATCHES_AT_ONCE: usize = 2;

fn ts_side(inputs: &[Input], label: &str) -> Result<Vec<Output>, String> {
    a_lotti(inputs, BATCH, BATCHES_AT_ONCE, label, |batch, label| {
        let entries: Vec<Value> = batch.iter().map(|i| json!({ "k": i.kind, "t": i.text, "c": i.dir })).collect();
        let input = serde_json::to_string(&entries).map_err(|e| e.to_string())?;
        let answers = chiedi("html", &input, &[], label)?;
        Ok(answers
            .iter()
            .map(|v| match v.get("error").and_then(Value::as_str) {
                Some(e) => Err(e.to_owned()),
                None => Ok(v.get("out").and_then(Value::as_str).unwrap_or_default().to_owned()),
            })
            .collect())
    })
}

fn rust_side(i: &Input) -> Output {
    let source = match i.kind.as_str() {
        "sanitize" => return Ok(html::probe::sanitize(&i.text)),
        "md" => Source::Markdown,
        "html" => Source::Html,
        _ => Source::Saved,
    };
    html::steps(source, &i.text, i.dir.as_deref()).map(|steps| to_json(&steps.doc))
}

struct Options {
    seeds: Vec<u64>,
    documents: u64,
    kinds: Vec<String>,
    generators: Vec<String>,
    dirs: Vec<String>,
    payloads: Vec<String>,
    to_reduce: usize,
    to_show: usize,
    fixture: Option<String>,
}

/// Compares the two sides. "Same" also holds when both fail.
fn same(kind: &str, ts: &Output, rust: &Output) -> bool {
    match (ts, rust) {
        (Ok(a), Ok(b)) if kind == "sanitize" => {
            let trimmed = |s: &str| s.trim_start_matches(|c: char| c.is_ascii_whitespace()).to_owned();
            trimmed(a) == trimmed(b)
        }
        (Ok(a), Ok(b)) => a == b,
        (Err(_), Err(_)) => true,
        _ => false,
    }
}

fn print_output(label: &str, output: &Output) {
    match output {
        Ok(text) => println!("{label}: {:?}", text.replace("\n ", "").replace("  ", "")),
        Err(e) => println!("{label} error: {e}"),
    }
}

/// Shrinks an input that gives a difference, removing pieces while it still gives one.
fn reduce(input: &Input, label: &str) -> Result<Input, String> {
    let mut current: Vec<char> = input.text.chars().collect();
    for round in 0..60 {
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
        candidates.sort();
        candidates.dedup();
        candidates.retain(|c| c.len() < current.len());
        candidates.sort_by_key(Vec::len);
        candidates.truncate(3000);
        if candidates.is_empty() {
            break;
        }
        let inputs: Vec<Input> = candidates
            .iter()
            .map(|c| Input { kind: input.kind.clone(), text: c.iter().collect(), dir: input.dir.clone() })
            .collect();
        let ts = ts_side(&inputs, &format!("{label}-r{round}"))?;
        match inputs.iter().zip(&ts).find(|(i, u)| !same(&i.kind, u, &rust_side(i))) {
            Some((i, _)) => current = i.text.chars().collect(),
            None => break,
        }
    }
    Ok(Input { kind: input.kind.clone(), text: current.iter().collect(), dir: input.dir.clone() })
}

/// Compares a set of inputs with the TS side; `names` says where each one comes from. True if equal.
fn compare(title: &str, docs: &[Input], names: &[String], o: &Options, label: &str) -> Result<bool, String> {
    let start = std::time::Instant::now();
    let ts = ts_side(docs, label)?;
    let ts_time = start.elapsed();
    if ts.len() != docs.len() {
        return Err(format!("the TS side answered for {} documents out of {}", ts.len(), docs.len()));
    }
    let start = std::time::Instant::now();
    let rs: Vec<Output> = docs.iter().map(rust_side).collect();
    let rust_time = start.elapsed();

    let differences: Vec<usize> = (0..docs.len()).filter(|&i| !same(&docs[i].kind, &ts[i], &rs[i])).collect();
    let ts_failures = ts.iter().filter(|u| u.is_err()).count();
    let rust_failures = rs.iter().filter(|r| r.is_err()).count();
    println!(
        "{title}: {} inputs, {} differences, failures TS {ts_failures} Rust {rust_failures} (TS {ts_time:.1?}, Rust {rust_time:.1?})",
        docs.len(),
        differences.len(),
    );
    for (k, &i) in differences.iter().enumerate().take(o.to_show.max(o.to_reduce)) {
        let reduced = k < o.to_reduce;
        let (input, ts_out, rust_out) = if reduced {
            let minimal = reduce(&docs[i], &format!("{label}-d{i}"))?;
            let u = ts_side(std::slice::from_ref(&minimal), &format!("{label}-m{i}"))?;
            let r = rust_side(&minimal);
            (minimal, u.into_iter().next().unwrap_or(Err("no answer".into())), r)
        } else {
            (docs[i].clone(), ts[i].clone(), rs[i].clone())
        };
        println!("--- {} ({}){}", i, names.get(i).map_or("", String::as_str), if reduced { " reduced" } else { "" });
        println!("{}:   {:?}   (folder {:?})", input.kind, input.text, input.dir);
        print_output("TS  ", &ts_out);
        print_output("Rust", &rust_out);
    }
    Ok(differences.is_empty())
}

fn read_options(args: &[String]) -> Result<Options, String> {
    let mut o = Options {
        seeds: Vec::new(),
        documents: 10_000,
        kinds: Vec::new(),
        generators: Vec::new(),
        dirs: Vec::new(),
        payloads: Vec::new(),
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
            "--kind" => {
                let k = value("--kind")?;
                if !["md", "html", "saved", "sanitize"].contains(&k.as_str()) {
                    return Err(format!("unknown kind: {k}"));
                }
                o.kinds.push(k);
            }
            "--generator" => o.generators.push(value("--generator")?),
            "--dir" => o.dirs.push(value("--dir")?),
            "--payload" => o.payloads.push(value("--payload")?),
            "--reduce" => o.to_reduce = value("--reduce")?.parse().map_err(|_| "invalid number")?,
            "--show" => o.to_show = value("--show")?.parse().map_err(|_| "invalid number")?,
            "--fixture" => o.fixture = Some(value("--fixture")?),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if o.seeds.is_empty() {
        o.seeds.push(1);
    }
    if o.kinds.is_empty() {
        o.kinds = ["md", "html", "saved"].map(str::to_owned).to_vec();
    }
    Ok(o)
}

/// The document folders that alternate for generated Markdown: none, a Unix one, a Windows one.
fn dir_for(i: u64) -> Option<String> {
    match i % 3 {
        0 => None,
        1 => Some("/Users/m/Documenti".to_owned()),
        _ => Some("C:\\Users\\m\\Doc è".to_owned()),
    }
}

/// Input `i` of generator `g` for kind `k`.
fn generate(k: &str, g: &str, seed: u64, i: u64) -> Option<String> {
    Some(match (k, g) {
        ("md", "write") => da_scrivi(seed, i),
        ("md", "fragments") => da_frammenti(seed, i),
        ("md", "lines") => da_righe(seed, i),
        ("md", "special") => md_special(i),
        ("md", _) => return None,
        (_, "soup") => from_soup(seed, i),
        (_, "tree") => from_tree(seed, i),
        (_, "deep") => from_deep(seed, i),
        (_, "special") => html_special(i),
        (_, "styles") => styled(seed, i),
        _ => return None,
    })
}

fn default_generators(k: &str) -> Vec<String> {
    let v: &[&str] = match k {
        "md" => &["fragments", "lines", "write"],
        "html" => &["soup", "tree", "styles"],
        _ => &["soup", "tree"],
    };
    v.iter().map(|s| (*s).to_owned()).collect()
}

fn execute(args: &[String]) -> Result<bool, String> {
    let o = read_options(args)?;
    if let Some(file) = &o.fixture {
        return refresh_fixture(file);
    }
    let mut all_equal = true;

    if !o.dirs.is_empty() || !o.payloads.is_empty() {
        let mut inputs: Vec<Input> = Vec::new();
        let mut names: Vec<String> = Vec::new();
        for d in &o.dirs {
            let mut found = Vec::new();
            md_di_cartella(Path::new(d), &mut found)?;
            for (n, text) in found {
                let dir = dir_for(inputs.len() as u64);
                inputs.push(Input { kind: "md".into(), text, dir });
                names.push(n);
            }
        }
        for f in &o.payloads {
            let read: Value = serde_json::from_str(&fs::read_to_string(f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| e.to_string())?;
            for (i, v) in read.as_array().ok_or("the JSON is not an array")?.iter().enumerate() {
                let Some(t) = v.as_str() else { continue };
                for k in o.kinds.iter().filter(|k| *k != "md") {
                    inputs.push(Input { kind: k.clone(), text: t.to_owned(), dir: None });
                    names.push(format!("{f}#{i} {k}"));
                }
            }
        }
        return compare("file", &inputs, &names, &o, "file");
    }

    for seed in &o.seeds {
        for k in &o.kinds {
            let generators = if o.generators.is_empty() { default_generators(k) } else { o.generators.clone() };
            for g in &generators {
                let count = if g == "special" {
                    if k == "md" {
                        MD_SPECIAL.len()
                    } else {
                        HTML_SPECIAL.len()
                    }
                } else {
                    o.documents as usize
                };
                let mut inputs = Vec::new();
                for i in 0..count as u64 {
                    let Some(text) = generate(k, g, *seed, i) else {
                        return Err(format!("generator \"{g}\" does not exist for kind \"{k}\""));
                    };
                    inputs.push(Input { kind: k.clone(), text, dir: if k == "md" { dir_for(i) } else { None } });
                }
                let names: Vec<String> = (0..inputs.len()).map(|i| format!("{k} {g} {seed}/{i}")).collect();
                if !compare(&format!("seed {seed} {k} {g}"), &inputs, &names, &o, &format!("s{seed}{k}{g}"))? {
                    all_equal = false;
                }
            }
        }
    }
    Ok(all_equal)
}

/// Rewrites a file of frozen cases with what the TS gives today: the document `d` as JSON, the HTML
/// `s` for `sanitize`, or `error`. One case per line.
fn refresh_fixture(file: &str) -> Result<bool, String> {
    let read = fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let cases: Vec<Value> = serde_json::from_str(&read).map_err(|e| format!("{file}: {e}"))?;
    let field = |c: &Value, n: &str| c.get(n).and_then(Value::as_str).map(str::to_owned);
    let inputs = cases
        .iter()
        .map(|c| Some(Input { kind: field(c, "k")?, text: field(c, "t")?, dir: field(c, "c") }))
        .collect::<Option<Vec<_>>>()
        .ok_or("a case has no \"k\" or no \"t\"")?;
    let mut lines = Vec::new();
    for (i, answer) in inputs.iter().zip(ts_side(&inputs, "fixture")?) {
        let (name, value) = match answer {
            Err(e) => ("error", Value::String(e)),
            Ok(html) if i.kind == "sanitize" => ("s", Value::String(html)),
            Ok(doc) => ("d", serde_json::from_str(&doc).map_err(|e| e.to_string())?),
        };
        let mut case = json!({ "k": i.kind, "t": i.text, name: value });
        if let Some(dir) = &i.dir {
            case["c"] = json!(dir);
        }
        lines.push(case.to_string());
    }
    fs::write(file, format!("[\n{}\n]\n", lines.join(",\n"))).map_err(|e| e.to_string())?;
    println!("{file}: {} cases", lines.len());
    Ok(true)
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
