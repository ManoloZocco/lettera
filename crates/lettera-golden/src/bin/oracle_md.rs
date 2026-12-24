//! `oracle_md`: the oracle of Markdown writing on generated documents (task 4 of Phase 1).
//!
//! It generates random documents valid for the schema (`generate_md`), writes them to a file, has
//! the TypeScript convert them in one go (`bun run oracolo:md`: a single vitest process, with the
//! same functions as the app), converts them with `lettera_formats::markdown::write` and compares.
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracle_md -- [--seed N]... [--documents N] [--reduce K] [--fixture FILE]
//! ```
//!
//! - `--seed N`: the seed (repeatable: several seeds are run in a row); default 1;
//! - `--documents N`: how many documents per seed; default 10000;
//! - `--reduce K`: for the first K differences, looks for the minimal case (more rounds of the
//!   TS oracle);
//! - `--fixture FILE`: instead of comparing, writes to FILE the documents with the TS output
//!   (the fast test of `lettera-formats` reads them, without bun);
//! - `--compare-html`: compares the HTML of the editor with `lettera_formats::html::write` instead. The
//!   styles are compared as the editor reads them back: a browser writes them again in its own way;
//! - `--html`: in the differences, also prints the HTML turndown starts from.
//!
//! Exits with 0 if there are no differences, 1 if there are, 2 if something went wrong.

use std::fs;
use std::process::ExitCode;

use lettera_formats::html::{steps, Source};
use lettera_formats::markdown::write;
use lettera_golden::generate_md::document;
use lettera_golden::oracle::{ask, in_batches};
use lettera_model::{to_json, validate, Node};
use serde_json::{json, Value};

type Case = (Node, Option<String>);

/// The output of the TS oracle for a document.
enum Output {
    Md { md: String, html: Option<String> },
    Error(String),
}

/// How many documents per vitest process. jsdom leaks about half a megabyte of memory per document
/// (every `DOMParser` that turndown creates stays alive), so ten thousand documents in a single
/// process do not fit in the 2 GB of V8: it works in batches, each in its own process, a few
/// batches at a time.
const BATCH: usize = 2000;
const BATCHES_AT_ONCE: usize = 3;

/// Has the TypeScript convert `cases`, in batches of [`BATCH`] documents.
fn ts_side(cases: &[Case], with_html: bool, label: &str) -> Result<Vec<Output>, String> {
    in_batches(cases, BATCH, BATCHES_AT_ONCE, label, |batch, label| {
        run_batch(batch, with_html, label)
    })
}

/// One batch: a vitest process.
fn run_batch(cases: &[Case], with_html: bool, label: &str) -> Result<Vec<Output>, String> {
    let mut text = String::from("[");
    for (i, (doc, fm)) in cases.iter().enumerate() {
        if i > 0 {
            text.push(',');
        }
        let doc_json: Value = serde_json::from_str(&to_json(doc)).map_err(|e| e.to_string())?;
        let entry = match fm {
            Some(f) => json!({ "doc": doc_json, "frontmatter": f }),
            None => json!({ "doc": doc_json }),
        };
        text.push_str(&entry.to_string());
    }
    text.push(']');
    let html = if with_html { "1" } else { "0" };
    let entries = ask("md", &text, &[("ORACOLO_MD_HTML", html)], label)?;
    Ok(entries
        .iter()
        .map(|v| match v.get("errore").and_then(Value::as_str) {
            Some(e) => Output::Error(e.to_owned()),
            None => Output::Md {
                md: v
                    .get("md")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                html: v.get("html").and_then(Value::as_str).map(str::to_owned),
            },
        })
        .collect())
}

/// The document on one line (the keys not in TipTap's order: it is meant to be read).
fn compact(doc: &Node) -> String {
    serde_json::from_str::<Value>(&to_json(doc))
        .map(|v| v.to_string())
        .unwrap_or_default()
}

fn show(s: &str) -> String {
    format!("{s:?}")
}

// --- reduction to the minimal case ---

fn for_each_node(doc: &Node, path: &mut Vec<usize>, f: &mut dyn FnMut(&[usize], &Node)) {
    f(path, doc);
    for (i, child) in doc.content.iter().enumerate() {
        path.push(i);
        for_each_node(child, path, f);
        path.pop();
    }
}

fn node_mut<'a>(doc: &'a mut Node, path: &[usize]) -> &'a mut Node {
    let mut n = doc;
    for &i in path {
        n = &mut n.content[i];
    }
    n
}

/// The simpler versions of a document: one child less, one mark less, a shorter text, an attribute
/// at its default value, a node replaced by its children.
fn candidates(doc: &Node) -> Vec<Node> {
    let mut v: Vec<Node> = Vec::new();
    let mut paths: Vec<(Vec<usize>, Node)> = Vec::new();
    for_each_node(doc, &mut Vec::new(), &mut |p, n| {
        paths.push((p.to_vec(), n.clone()))
    });
    for (p, n) in &paths {
        for (i, child) in n.content.iter().enumerate() {
            let mut c = doc.clone();
            node_mut(&mut c, p).content.remove(i);
            v.push(c);
            if !child.content.is_empty() && child.text.is_none() {
                // The node replaced by its children.
                let mut c = doc.clone();
                let children = child.content.clone();
                let parent = node_mut(&mut c, p);
                parent.content.splice(i..=i, children);
                v.push(c);
            }
        }
        for i in 0..n.marks.len() {
            let mut c = doc.clone();
            node_mut(&mut c, p).marks.remove(i);
            v.push(c);
        }
        if let Some(text) = &n.text {
            let chars: Vec<char> = text.chars().collect();
            let mut tries: Vec<String> = Vec::new();
            if chars.len() > 1 {
                tries.push(chars[..chars.len() / 2].iter().collect());
                tries.push(chars[chars.len() / 2..].iter().collect());
                tries.push(chars[1..].iter().collect());
                tries.push(chars[..chars.len() - 1].iter().collect());
            }
            tries.push("a".to_owned());
            for new_text in tries {
                if new_text != *text && !new_text.is_empty() {
                    let mut c = doc.clone();
                    node_mut(&mut c, p).text = Some(new_text);
                    v.push(c);
                }
            }
        }
        let default_attrs = lettera_model::schema()
            .node(&n.kind)
            .map(|d| d.default_attrs());
        if let Some(defaults) = default_attrs {
            for (k, val) in n.attrs.iter() {
                if defaults.get(k) != Some(val) {
                    if let Some(def) = defaults.get(k) {
                        let mut c = doc.clone();
                        node_mut(&mut c, p).attrs.insert(k.to_owned(), def.clone());
                        v.push(c);
                    }
                }
            }
        }
    }
    v.retain(|c| validate(c).is_ok());
    v
}

fn size(doc: &Node) -> usize {
    compact(doc).len()
}

/// Reduces a document that gives a difference, until every simpler version no longer gives one.
fn reduce(mut doc: Node, fm: Option<String>, label: &str) -> Result<Node, String> {
    for round in 0..60 {
        let mut tries = candidates(&doc);
        tries.sort_by_key(size);
        tries.dedup_by_key(|c| compact(c));
        if tries.is_empty() {
            break;
        }
        let cases: Vec<Case> = tries.iter().map(|d| (d.clone(), fm.clone())).collect();
        let ts = ts_side(&cases, false, &format!("{label}-r{round}"))?;
        let mut found = None;
        for (d, u) in tries.iter().zip(&ts) {
            if let Output::Md { md, .. } = u {
                if write(d, fm.as_deref()).map_or(true, |r| r != *md) {
                    found = Some(d.clone());
                    break;
                }
            }
        }
        match found {
            Some(d) => doc = d,
            None => break,
        }
    }
    Ok(doc)
}

/// The HTML without the styles.
fn bare(html: &str) -> String {
    let mut out = String::new();
    let mut parts = html.split(" style=\"");
    out.push_str(parts.next().unwrap_or_default());
    for part in parts {
        out.push_str(part.split_once('"').map_or(part, |(_, rest)| rest));
    }
    out
}

/// Every `rgb(255, 0, 0)` as `#ff0000`: a browser turns the second into the first.
fn hex_colors(text: &str) -> String {
    let mut parts = text.split("rgb(");
    let mut out = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let color = part.split_once(')').and_then(|(numbers, rest)| {
            let numbers: Vec<u8> = numbers.split(',').map(|n| n.trim().parse().ok()).collect::<Option<_>>()?;
            Some((<[u8; 3]>::try_from(numbers).ok()?, rest))
        });
        match color {
            Some(([r, g, b], rest)) => out.push_str(&format!("#{r:02x}{g:02x}{b:02x}{rest}")),
            None => out.push_str(&format!("rgb({part}")),
        }
    }
    out
}

/// Compares the HTML of the editor with the one of Rust, and the documents read back from them.
fn same_html(cases: &[Case], ts: &[Output]) -> bool {
    let read = |html: &str| steps(Source::Saved, html, None).map(|steps| hex_colors(&to_json(&steps.doc)));
    let mut differences = 0;
    for (i, ((doc, _), output)) in cases.iter().zip(ts).enumerate() {
        let Output::Md { html: Some(theirs), .. } = output else { continue };
        let ours = lettera_formats::html::write(doc);
        let (mut ours, mut theirs) = (bare(&ours), bare(theirs));
        if ours == theirs {
            // Then the styles.
            let html = lettera_formats::html::write(doc);
            let Output::Md { html: Some(original), .. } = output else { continue };
            (ours, theirs) = (format!("{:?}", read(&html)), format!("{:?}", read(original)));
        }
        if ours != theirs {
            differences += 1;
            if differences <= 5 {
                let at = ours.bytes().zip(theirs.bytes()).take_while(|(a, b)| a == b).count().saturating_sub(60);
                let from = |s: &str| s.char_indices().skip_while(|(ix, _)| *ix < at).map(|(_, c)| c).take(300).collect::<String>();
                println!("--- document {i}\nTS:   {}\nRust: {}", from(&theirs), from(&ours));
            }
        }
    }
    println!("HTML: {} documents, {differences} differences", cases.len());
    differences == 0
}

fn execute(args: &[String]) -> Result<bool, String> {
    let mut seeds: Vec<u64> = Vec::new();
    let mut documents = 10_000u64;
    let mut to_reduce = 0usize;
    let mut fixture: Option<String> = None;
    let mut with_html = false;
    let mut compare_html = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "--seed" => seeds.push(value("--seed")?.parse().map_err(|_| "invalid seed")?),
            "--documents" => {
                documents = value("--documents")?
                    .parse()
                    .map_err(|_| "invalid number")?
            }
            "--reduce" => {
                to_reduce = value("--reduce")?
                    .parse()
                    .map_err(|_| "invalid number")?
            }
            "--fixture" => fixture = Some(value("--fixture")?.clone()),
            "--html" => with_html = true,
            "--compare-html" => compare_html = true,
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if seeds.is_empty() {
        seeds.push(1);
    }

    let mut all_equal = true;
    for seed in seeds {
        let cases: Vec<Case> = (0..documents).map(|i| document(seed, i)).collect();
        for (i, (doc, _)) in cases.iter().enumerate() {
            validate(doc).map_err(|e| format!("seed {seed}, document {i}: the generator produced an invalid document: {e}"))?;
        }
        let start = std::time::Instant::now();
        let ts = ts_side(&cases, with_html || compare_html, &format!("s{seed}"))?;
        let ts_time = start.elapsed();
        if ts.len() != cases.len() {
            return Err(format!(
                "the TS answered for {} documents out of {}",
                ts.len(),
                cases.len()
            ));
        }

        if compare_html {
            all_equal &= same_html(&cases, &ts);
            continue;
        }

        if let Some(file) = &fixture {
            let mut entries = Vec::new();
            for ((doc, fm), u) in cases.iter().zip(&ts) {
                if let Output::Md { md, .. } = u {
                    let mut entry = json!({ "doc": compact(doc), "md": md });
                    if let Some(f) = fm {
                        entry["frontmatter"] = json!(f);
                    }
                    entries.push(entry);
                }
            }
            fs::write(
                file,
                serde_json::to_string(&Value::Array(entries)).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
            println!("wrote {} documents to {file}", cases.len());
            return Ok(true);
        }

        let mut differences = Vec::new();
        let mut ts_errors = 0;
        let start = std::time::Instant::now();
        let rust: Vec<Result<String, String>> = cases
            .iter()
            .map(|(d, fm)| write(d, fm.as_deref()).map_err(|e| e.to_string()))
            .collect();
        let rust_time = start.elapsed();
        for (i, (u, r)) in ts.iter().zip(&rust).enumerate() {
            match (u, r) {
                (Output::Md { md, .. }, Ok(r)) if md == r => {}
                (Output::Error(_), _) => ts_errors += 1,
                _ => differences.push(i),
            }
        }
        println!(
            "seed {seed}: {} documents, {} differences, {ts_errors} rejected by the TS (TS {:.1?}, Rust {:.1?})",
            cases.len(),
            differences.len(),
            ts_time,
            rust_time
        );
        if ts_errors > 0 {
            all_equal = false;
            for (i, u) in ts
                .iter()
                .enumerate()
                .filter(|(_, u)| matches!(u, Output::Error(_)))
                .take(3)
            {
                if let Output::Error(e) = u {
                    println!(
                        "  document {i} invalid for ProseMirror: {e}\n  {}",
                        compact(&cases[i].0)
                    );
                }
            }
        }
        if !differences.is_empty() {
            all_equal = false;
        }
        for (k, &i) in
            differences
                .iter()
                .enumerate()
                .take(if to_reduce > 0 { to_reduce } else { 3 })
        {
            let (doc, fm) = &cases[i];
            let (doc, ts_md, html) = if k < to_reduce {
                let minimal = reduce(doc.clone(), fm.clone(), &format!("s{seed}-d{i}"))?;
                let u = ts_side(
                    &[(minimal.clone(), fm.clone())],
                    true,
                    &format!("s{seed}-m{i}"),
                )?;
                match u.into_iter().next() {
                    Some(Output::Md { md, html }) => (minimal, md, html),
                    _ => return Err("the TS did not answer on the minimal case".into()),
                }
            } else {
                let Output::Md { md, html } = &ts[i] else {
                    continue;
                };
                (doc.clone(), md.clone(), html.clone())
            };
            println!(
                "--- document {i}{}",
                if k < to_reduce { " (reduced)" } else { "" }
            );
            println!("doc:  {}", compact(&doc));
            if let Some(f) = fm {
                println!("fm:   {}", show(f));
            }
            if let Some(h) = html {
                println!("html: {h}");
            }
            println!("TS:   {}", show(&ts_md));
            println!(
                "Rust: {}",
                show(&write(&doc, fm.as_deref()).unwrap_or_else(|e| format!("error: {e}")))
            );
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
