//! `oracle_project`: the oracle of the project logic (lot 10b): backups, versions, session, binder and
//! compilation.
//!
//! It generates cases (`generate_project`), has the TypeScript run them in one go
//! (`bun run oracolo:project`, the functions of `src/lib/`), runs them with `lettera_project` and compares
//! the results. Both sides run in UTC. A case that both sides refuse counts as equal. The differences made
//! on purpose are counted apart, by name (see [`on_purpose`]).
//!
//! ```text
//! cargo run --release -p lettera-golden --bin oracle_project -- [--seed N]... [--cases N]
//! ```
//!
//! - `--seed N`: the seed (repeatable); default 1, 2 and 3;
//! - `--cases N`: how many cases per seed; default 20000.
//!
//! Exits with 0 if there are no other differences, 1 if there are, 2 if something went wrong.

use std::collections::BTreeMap;
use std::process::ExitCode;

use lettera_golden::generate_project::case;
use lettera_golden::oracle::{ask, in_batches};
use lettera_project::binder::{self, DirEntry, Manifest};
use lettera_project::compile::{self, Config, Document};
use lettera_project::date::DateTime;
use lettera_project::session::{self, PaneTabs, SplitMode, TabRef, Window};
use lettera_project::{backup, history, Error};
use serde_json::{json, Value};

const BATCH: usize = 2000;
const BATCHES_AT_ONCE: usize = 4;

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

fn texts(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().map(|s| text(s).to_owned()).collect()).unwrap_or_default()
}

fn int(v: &Value) -> i64 {
    v.as_i64().unwrap_or_default()
}

fn fields(d: Option<DateTime>) -> Value {
    d.map_or(Value::Null, |d| json!([d.year, d.month, d.day, d.hour, d.minute, d.second]))
}

fn utc(at: &DateTime) -> Option<i64> {
    Some(at.utc_ms())
}

fn entries(v: &Value) -> Vec<DirEntry> {
    let entry = |e: &Value| DirEntry {
        name: text(&e["name"]).to_owned(),
        is_directory: e["isDirectory"] == true,
        children: entries(&e["children"]),
    };
    v.as_array().map(|a| a.iter().map(entry).collect()).unwrap_or_default()
}

fn ids() -> impl FnMut() -> String {
    let mut n = 0;
    move || {
        n += 1;
        format!("id-{n}")
    }
}

fn run_plan(c: &Value) -> Result<Value, Error> {
    let files: Vec<backup::Candidate> = c["files"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|f| backup::Candidate {
            key: text(&f["key"]).to_owned(),
            size: f["size"].as_f64().unwrap_or_default(),
            modified_at: f["modifiedAt"].as_f64().unwrap_or_default(),
        })
        .collect();
    let previous = backup::parse_manifest(text(&c["previous"]))?;
    // Writing and reading a manifest again must not change the plan.
    let again = match &previous {
        Some(m) => backup::parse_manifest(&m.to_json())?,
        None => None,
    };
    let plan = backup::incremental_plan(&files, previous.as_ref());
    assert_eq!(plan, backup::incremental_plan(&files, again.as_ref()), "{}", c["previous"]);
    Ok(plan
        .into_iter()
        .map(|s| json!({ "key": s.key, "action": if s.action == backup::Action::Link { "link" } else { "copy" } }))
        .collect())
}

fn run_session(c: &Value) -> Value {
    let Some(s) = session::parse(text(&c["text"])) else { return Value::Null };
    let mode = match s.split_mode {
        SplitMode::None => "none",
        SplitMode::Horizontal => "horizontal",
        SplitMode::Vertical => "vertical",
        SplitMode::Other => "other",
    };
    json!({
        "currentFolder": s.current_folder,
        "sidebarOpen": s.sidebar_open,
        "splitMode": mode,
        "splitRatio": s.split_ratio,
        "activePane": s.active_pane,
        "panes": s.panes.iter().map(|p| json!({ "paths": p.paths, "activePath": p.active_path })).collect::<Vec<_>>(),
        "content": s.has_content(),
    })
}

fn run_snapshot(c: &Value) -> Value {
    let state = &c["state"];
    let pane = |i: usize| {
        let pane = &state["panes"][i];
        let tabs = pane["tabs"].as_array().into_iter().flatten();
        PaneTabs {
            tabs: tabs
                .map(|t| TabRef { id: text(&t["id"]), path: text(&t["path"]), preview: t["kind"] == "preview" })
                .collect(),
            active_tab_id: pane["activeTabId"].as_str(),
        }
    };
    let window = Window {
        current_folder: state["currentFolder"].as_str(),
        sidebar_open: state["sidebarOpen"] == true,
        split_mode: match text(&state["splitMode"]) {
            "horizontal" => SplitMode::Horizontal,
            "vertical" => SplitMode::Vertical,
            _ => SplitMode::None,
        },
        split_ratio: state["splitRatio"].as_f64().unwrap_or_default(),
        active_pane: int(&state["activePaneIndex"]) as usize,
    };
    json!(session::build(window, [pane(0), pane(1)]).to_json())
}

fn run_compile(c: &Value) -> Result<Value, Error> {
    let manifest = Manifest::parse(text(&c["text"]))?;
    let files = compile::flatten(&manifest)?;
    let documents: Vec<Document> = files
        .iter()
        .filter_map(|&item| {
            let read = item.path().and_then(|p| c["files"][p].as_str().map(str::to_owned));
            Document::new(item, read)
        })
        .collect();
    let config = Config::of(&manifest);
    let (saved_order, saved_selected) = compile::saved_choice(&manifest)?;
    let ids: Vec<String> = documents.iter().map(|d| d.id.clone()).collect();
    let choice = compile::selection(&ids, &saved_order, &saved_selected);
    let layout = compile::print_layout(&config);
    let page = compile::html_page(text(&c["html"]), text(&c["title"]), &config);
    let font_size = page.split("font-size: ").nth(1).and_then(|s| s.split("pt;").next()).unwrap_or_default();
    Ok(json!({
        "files": files.iter().map(|f| f.id()).collect::<Vec<_>>(),
        "docs": documents.iter().map(|d| json!([d.id, d.title, d.path, d.word_count, d.missing])).collect::<Vec<_>>(),
        "order": choice.order,
        "selected": choice.selected,
        "markdown": compile::markdown(&documents, &config)?,
        "layout": [layout.margin, layout.font_family, font_size, layout.line_height],
        "page": page,
    }))
}

/// What the Rust side gives for a case.
fn run(c: &Value) -> Result<Value, Error> {
    let now = int(&c["now"]);
    Ok(match text(&c["op"]) {
        "plan" => run_plan(c)?,
        "names" => {
            let mut names = backup::Names::default();
            texts(&c["taken"]).iter().for_each(|name| names.take(name));
            json!(backup::unique_names(&texts(&c["paths"]), text(&c["folder"]), &mut names))
        }
        "snapshots" => {
            let names = texts(&c["names"]);
            json!({
                "parsed": names.iter().map(|n| fields(backup::parse_snapshot_name(n))).collect::<Vec<_>>(),
                "purge": backup::snapshots_to_purge(&names, now, utc),
                "made": backup::snapshot_name(&DateTime::from_utc_ms(now)),
            })
        }
        "versions" => {
            let names = texts(&c["names"]);
            json!({
                "parsed": names.iter().map(|n| fields(history::parse_version_name(n))).collect::<Vec<_>>(),
                "purge": history::versions_to_purge(&names, now, utc),
                "made": history::version_name(&DateTime::from_utc_ms(now)),
            })
        }
        "history" => {
            let check = &c["check"];
            json!({
                "dir": history::history_dir(text(&c["key"])),
                "changed": history::changed_chars(text(&c["before"]), text(&c["after"])),
                "write": history::should_write_version(history::VersionCheck {
                    last_version_at: check["lastVersionAt"].as_i64(),
                    last_change_at: int(&check["lastChangeAt"]),
                    changed_chars: int(&check["changedChars"]) as usize,
                    now: int(&check["now"]),
                }),
            })
        }
        "frontmatter" => {
            let (frontmatter, body) = history::split_frontmatter(text(&c["text"]));
            json!({ "frontmatter": frontmatter, "body": body })
        }
        "session" => run_session(c),
        "snapshot" => run_snapshot(c),
        "manifest" => {
            let manifest = Manifest::parse(text(&c["text"]))?;
            json!([manifest.to_json(), manifest.is_project()])
        }
        "tree" => {
            let tree = binder::build_tree(&entries(&c["entries"]), &mut ids());
            json!(lettera_project::json::Json::Array(tree.iter().map(binder::BinderItem::to_value).collect()).to_pretty())
        }
        "sync" => {
            let mut manifest = Manifest::parse(text(&c["text"]))?;
            let changed = binder::sync(&mut manifest, &entries(&c["entries"]), &mut ids())?;
            json!([changed, manifest.to_json()])
        }
        "create" => json!(binder::new_manifest(text(&c["title"]), &entries(&c["entries"]), &mut ids()).to_json()),
        "roots" => json!(binder::project_candidates(text(&c["dir"]), int(&c["depth"]) as usize)),
        "compile" => run_compile(c)?,
        other => unreachable!("unknown operation {other}"),
    })
}

/// Equality of the two answers: `2` and `2.0` are one number, as in JavaScript.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Array(a), Value::Array(b)) => a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b)),
        (Value::Object(a), Value::Object(b)) => {
            a.len() == b.len() && a.iter().all(|(k, a)| b.get(k).is_some_and(|b| same(a, b)))
        }
        _ => a == b,
    }
}

/// The name of a difference that is meant, if this is one.
fn on_purpose(c: &Value, ts: &Value, rust: &Result<Value, Error>) -> Option<&'static str> {
    ts.get("ok")?;
    match rust {
        // `TypeScript` takes a `tree` that is a string apart into characters.
        Err(Error::NotAList("tree")) => {
            let manifest = Manifest::parse(text(&c["text"])).ok()?;
            manifest.json().get("tree")?.as_str().map(|_| "a tree that is a string is refused")
        }
        // More than 10000 `#`.
        Err(Error::HeadingLevel) => {
            let manifest = Manifest::parse(text(&c["text"])).ok()?;
            (Config::of(&manifest).heading_level > 10_000.0).then_some("a heading level over 10000 is refused")
        }
        _ => None,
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
        let cases: Vec<Value> = (0..count).map(|i| case(seed, i)).collect();
        let ts = in_batches(&cases, BATCH, BATCHES_AT_ONCE, &format!("s{seed}"), |batch, label| {
            let input = serde_json::to_string(batch).map_err(|e| e.to_string())?;
            ask("project", &input, &[("TZ", "UTC")], label)
        })?;
        if ts.len() != cases.len() {
            return Err(format!("the TS answered for {} cases out of {count}", ts.len()));
        }
        let mut differences = Vec::new();
        let mut refused: BTreeMap<String, usize> = BTreeMap::new();
        let mut meant: BTreeMap<&str, usize> = BTreeMap::new();
        for (i, (c, t)) in cases.iter().zip(&ts).enumerate() {
            let rust = run(c);
            match (t.get("ok"), &rust) {
                (Some(a), Ok(b)) if same(a, b) => {}
                (None, Err(_)) => *refused.entry(text(&c["op"]).to_owned()).or_default() += 1,
                _ => match on_purpose(c, t, &rust) {
                    Some(why) => *meant.entry(why).or_default() += 1,
                    None => differences.push((i, t.clone(), rust)),
                },
            }
        }
        println!("seed {seed}: {count} cases, {} differences", differences.len());
        println!("  refused by both sides: {refused:?}");
        println!("  different on purpose: {meant:?}");
        all_equal &= differences.is_empty();
        let mut shown: BTreeMap<String, usize> = BTreeMap::new();
        for (i, t, rust) in &differences {
            let op = text(&cases[*i]["op"]).to_owned();
            let n = shown.entry(op).or_default();
            *n += 1;
            if *n <= 2 {
                println!("--- case {i}: {}\n  TS:   {t}\n  Rust: {rust:?}", cases[*i]);
            }
        }
        for (op, n) in shown {
            println!("  {op}: {n}");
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
