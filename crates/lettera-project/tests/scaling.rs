//! The time of every function that goes through a text or a list, at a size and at four times it: it
//! has to grow like the size. `cargo test --release -p lettera-project --test scaling -- --nocapture`
//! prints the times. The sizes are small enough for a debug build.

#![allow(clippy::unwrap_used)]

use std::hint::black_box;
use std::time::Instant;

use lettera_project::backup::{self, Candidate};
use lettera_project::binder::{self, DirEntry, Manifest};
use lettera_project::compile::{self, Config, Document};
use lettera_project::date::DateTime;
use lettera_project::history;
use lettera_project::json;
use lettera_project::session::{self, PaneTabs, SplitMode, TabRef, Window};

/// The shortest of a few runs, in seconds.
fn time(run: &dyn Fn()) -> f64 {
    (0..7)
        .map(|_| {
            let start = Instant::now();
            run();
            start.elapsed().as_secs_f64()
        })
        .fold(f64::INFINITY, f64::min)
}

/// `make(n)` prepares an input of size `n` and gives what to time on it. A linear function takes
/// about 4 times as long on `4n`, a quadratic one 16 times.
fn linear(name: &str, n: usize, make: impl Fn(usize) -> Box<dyn Fn()>) {
    let (small, large) = (make(n), make(4 * n));
    let mut ratio = f64::INFINITY;
    // Other tests run at the same time: a second try before saying it does not scale.
    for _ in 0..3 {
        let (a, b) = (time(&*small), time(&*large));
        println!("{name:22} n={n:7}  {:9.3} ms  4n {:9.3} ms  x{:.1}", a * 1e3, b * 1e3, b / a);
        ratio = ratio.min(b / a);
        if ratio < 10.0 {
            return;
        }
    }
    panic!("{name}: {ratio:.1} times as long for 4 times the input");
}

fn names(n: usize, make: impl Fn(&DateTime) -> String) -> Vec<String> {
    (0..n as i64).map(|i| make(&DateTime::from_utc_ms(1_700_000_000_000 - i * 3_600_000))).collect()
}

fn entries(n: usize) -> Vec<DirEntry> {
    (0..n).map(|i| DirEntry { name: format!("c{i}.md"), ..DirEntry::default() }).collect()
}

fn manifest(n: usize) -> Manifest {
    let mut k = 0;
    binder::new_manifest("t", &entries(n), &mut || {
        k += 1;
        k.to_string()
    })
}

fn utc(at: &DateTime) -> Option<i64> {
    Some(at.utc_ms())
}

// One test, so that the timings do not run side by side.
#[test]
fn time_grows_like_the_size() {
    linear("json parse, keys", 5000, |n| {
        let body: Vec<String> = (0..n).map(|i| format!("\"k{i}\":[1,\"a\\n\"]")).collect();
        let text = format!("{{{}}}", body.join(","));
        Box::new(move || drop(black_box(json::parse(&text))))
    });
    linear("json parse, string", 50000, |n| {
        let text = format!("\"{}\"", "è\\n\\ud800".repeat(n));
        Box::new(move || drop(black_box(json::parse(&text))))
    });
    linear("json write", 5000, |n| {
        let m = manifest(n);
        Box::new(move || drop(black_box(m.to_json())))
    });
    linear("backup manifest", 5000, |n| {
        let body: Vec<String> = (0..n).map(|i| format!("{{\"key\":\"{i}\",\"size\":1,\"modifiedAt\":2}}")).collect();
        let text = format!("{{\"files\":[{}]}}", body.join(","));
        Box::new(move || drop(black_box(backup::parse_manifest(&text).map(|m| m.map(|m| m.to_json())))))
    });
    linear("incremental_plan", 12500, |n| {
        let files: Vec<Candidate> =
            (0..n).map(|i| Candidate { key: format!("{i}.md"), size: 1.0, modified_at: 2.0 }).collect();
        let body: Vec<String> = (0..n).map(|i| format!("{{\"key\":\"{i}.md\",\"size\":1,\"modifiedAt\":2}}")).collect();
        let previous = backup::parse_manifest(&format!("{{\"files\":[{}]}}", body.join(","))).unwrap().unwrap();
        Box::new(move || drop(black_box(backup::incremental_plan(&files, Some(&previous)))))
    });
    linear("unique_names", 12500, |n| {
        let paths: Vec<String> = (0..n).map(|i| format!("/d{i}/nota{}.md", i % 7)).collect();
        Box::new(move || drop(black_box(backup::unique_names(&paths, "", &mut backup::Names::default()))))
    });
    linear("snapshots_to_purge", 12500, |n| {
        let names = names(n, backup::snapshot_name);
        Box::new(move || drop(black_box(backup::snapshots_to_purge(&names, 1_800_000_000_000, utc))))
    });
    linear("versions_to_purge", 12500, |n| {
        let names = names(n, history::version_name);
        Box::new(move || drop(black_box(history::versions_to_purge(&names, 1_700_000_000_000, utc))))
    });
    linear("changed_chars", 250000, |n| {
        let (a, b) = ("è🙂a".repeat(n), "è🙂b".repeat(n));
        Box::new(move || {
            black_box(history::changed_chars(&a, &b));
        })
    });
    linear("history_dir", 100, |n| {
        // Longer keys are refused at once.
        let key = "a/".repeat(n) + "b";
        Box::new(move || {
            for _ in 0..2_000 {
                black_box(history::history_dir(black_box(&key)));
            }
        })
    });
    linear("split_frontmatter", 125000, |n| {
        let text = format!("---\n{}--\n---\ncorpo", "a: -\r\n".repeat(n));
        Box::new(move || {
            black_box(history::split_frontmatter(&text));
        })
    });
    linear("session build", 12500, |n| {
        let paths: Vec<(String, String)> = (0..n).map(|i| (i.to_string(), format!("/p/{i}.md"))).collect();
        Box::new(move || {
            let tabs = paths.iter().map(|(id, path)| TabRef { id, path, preview: false }).collect();
            let window = Window {
                current_folder: None,
                sidebar_open: true,
                split_mode: SplitMode::None,
                split_ratio: 0.5,
                active_pane: 0,
            };
            let last = paths.last().map(|p| p.0.as_str());
            let session = session::build(window, [PaneTabs { tabs, active_tab_id: last }, PaneTabs::default()]);
            black_box(session::parse(&session.to_json()));
        })
    });
    linear("build_tree", 12500, |n| {
        let entries = entries(n);
        Box::new(move || drop(black_box(binder::build_tree(&entries, &mut String::new))))
    });
    linear("sync", 5000, |n| {
        let (m, entries) = (manifest(n), entries(2 * n));
        Box::new(move || {
            let mut m = m.clone();
            drop(black_box(binder::sync(&mut m, &entries, &mut String::new)));
        })
    });
    linear("project_candidates", 8000, |n| {
        // The walk is bounded by `max_depth` (2 or 4): the length of the path is what grows. It only copies the
        // path, so it is timed many times on small blocks (16 and 64 KB): with one large block the time is that
        // of the memory asked from the system, which on Windows does not grow like the size.
        let dir = "/a".repeat(n);
        Box::new(move || {
            for _ in 0..2_000 {
                black_box(binder::project_candidates(black_box(&dir), 4));
            }
        })
    });
    linear("flatten + saved_choice", 12500, |n| {
        let body: Vec<String> = (0..n).map(|i| format!("{{\"id\":\"{i}\",\"type\":\"file\",\"path\":\"a\"}}")).collect();
        let ids: Vec<String> = (0..n).map(|i| format!("\"{i}\"")).collect();
        let text = format!(
            "{{\"tree\":[{}],\"compileConfig\":{{\"docOrder\":[{}]}}}}",
            body.join(","),
            ids.join(",")
        );
        let m = Manifest::parse(&text).unwrap();
        Box::new(move || {
            drop(black_box(compile::flatten(&m)));
            drop(black_box(compile::saved_choice(&m)));
        })
    });
    linear("selection", 12500, |n| {
        let ids: Vec<String> = (0..n).map(|i| i.to_string()).collect();
        let saved: Vec<String> = (n / 2..n + n / 2).rev().map(|i| i.to_string()).collect();
        Box::new(move || drop(black_box(compile::selection(&ids, &saved, &saved))))
    });
    linear("count_words", 125000, |n| {
        let text = "parola\u{a0}è ".repeat(n);
        Box::new(move || {
            black_box(compile::count_words(&text));
        })
    });
    linear("markdown + html_page", 2500, |n| {
        let documents: Vec<Document> = (0..n)
            .map(|i| Document {
                id: i.to_string(),
                title: "T".to_owned(),
                path: "a".to_owned(),
                markdown: "testo <&> ".repeat(20),
                word_count: 1,
                missing: false,
            })
            .collect();
        Box::new(move || {
            let text = compile::markdown(&documents, &Config::default()).unwrap();
            drop(black_box(compile::html_page(&text, &text, &Config::default())));
        })
    });
}
