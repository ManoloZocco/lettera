//! The times of the functions of `lettera-lang` that walk a text or a list, at n and at 4n units: a ratio near 4
//! means linear time (sorting adds a little).
//!
//! ```text
//! cargo run --release -p lettera-golden --bin measure_lang
//! ```

use std::hint::black_box;

use lettera_golden::measure::{each, median_ms, print_ratios};
use lettera_lang::date::Day;
use lettera_lang::stats::{self, DailyRecord, MonthlyAggregate, WritingStats};
use lettera_lang::{count, frequency};
use lettera_model::{Node, NodeType};

/// A form: given its size, it prepares its input and returns the median time of the function on it.
type Form = fn(usize) -> f64;

const ROUNDS: usize = 7;

fn time<T>(mut run: impl FnMut() -> T) -> f64 {
    median_ms(ROUNDS, || {
        black_box(run());
    })
}

fn paragraph(text: String) -> Node {
    let mut node = Node::new(NodeType::Paragraph);
    node.content.push(Node::text(text));
    node
}

fn document(blocks: Vec<Node>) -> Node {
    let mut node = Node::new(NodeType::Doc);
    node.content = blocks;
    node
}

/// A date for each `i`, one day before the other, and a few repeated.
fn records(n: usize) -> Vec<DailyRecord> {
    let today = today();
    (0..n)
        .map(|i| DailyRecord {
            date: today.plus(-(i as i64)).key(),
            words_written: 100.0,
            files_worked_on: vec!["/v/a.md".to_owned()],
            ..DailyRecord::default()
        })
        .collect()
}

#[allow(clippy::unwrap_used)] // A constant date.
fn today() -> Day {
    Day::parse("2026-12-22").unwrap()
}

fn history(n: usize) -> WritingStats {
    let monthly = (0..n)
        .map(|i| MonthlyAggregate { month: format!("{:04}-{:02}", i / 12, i % 12 + 1), ..Default::default() })
        .collect();
    WritingStats { daily: records(n), monthly, ..Default::default() }
}

fn main() {
    let forms: &[(&str, Form, usize)] = &[
        ("count: many blocks", |n| {
            let doc = document((0..n).map(|_| paragraph("uno due tre quattro".to_owned())).collect());
            time(|| count::document(&doc))
        }, 20_000),
        ("count: one long block", |n| {
            let doc = document(vec![paragraph("parola ".repeat(n))]);
            time(|| count::document(&doc))
        }, 200_000),
        ("plain_text", |n| {
            let doc = document((0..n).map(|_| paragraph("uno due tre quattro".to_owned())).collect());
            time(|| frequency::plain_text(&doc))
        }, 100_000),
        ("frequency: distinct words", |n| {
            let text = each(n, |i| format!("parola{i} "));
            time(|| frequency::analyze(&text, 2))
        }, 50_000),
        ("frequency: punctuation", |n| {
            let text = "a.b,c;'d\" «e» ".repeat(n);
            time(|| frequency::analyze(&text, 2))
        }, 20_000),
        ("frequency: one long word", |n| {
            let text = "a".repeat(n);
            time(|| frequency::analyze(&text, 2))
        }, 200_000),
        ("upsert", |n| {
            let stats = history(n);
            let files: Vec<String> = (0..n).map(|i| format!("/v/{i}.md")).collect();
            let one = stats::DeviceCount { words: 1.0, seconds: 1.0, pomodoros: 0.0 };
            time(|| stats::upsert_daily_record(&stats, "2026-12-22", one, &files, Some("a")))
        }, 5_000),
        ("current_streak", |n| {
            let daily = records(n);
            time(|| stats::current_streak(&daily, 1.0, today()))
        }, 10_000),
        ("longest_streak", |n| {
            let daily = records(n);
            time(|| stats::longest_streak(&daily, 1.0))
        }, 10_000),
        ("retention: all old", |n| {
            let stats = history(n);
            time(|| stats::apply_retention(&stats, today().plus(100_000)))
        }, 10_000),
        ("last_n_days", |n| {
            let daily = records(n);
            time(|| stats::last_n_days(&daily, n, today()))
        }, 10_000),
        ("all_time_words", |n| {
            let stats = history(n);
            time(|| stats::all_time_words(&stats))
        }, 100_000),
        ("merge", |n| {
            let stats = history(n);
            time(|| stats::merge(&stats, &stats))
        }, 5_000),
    ];
    print_ratios(forms, |form, n| form(n));
}
