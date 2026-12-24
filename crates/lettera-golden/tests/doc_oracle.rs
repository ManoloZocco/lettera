//! The frozen cases of the oracle of `lettera-doc`: what ProseMirror and the editor of the app
//! did, done again in Rust. They are made again with `scripts/oracolo/doc.sh 7 40 doc` (and
//! `stato`), copying here the file that it writes in the target folder.
#![allow(clippy::unwrap_used)]

use lettera_golden::{doc_oracle, state_oracle};
use serde_json::Value;

fn replay(cases: &str, check: fn(&Value) -> Result<usize, String>) -> usize {
    let one = |(i, line)| {
        let case = serde_json::from_str(line).unwrap();
        check(&case).unwrap_or_else(|e| panic!("case {i}, {e}"))
    };
    cases.lines().enumerate().map(one).sum()
}

#[test]
fn the_changes_have_the_steps_of_prosemirror() {
    let cases = include_str!("cases/oracle-doc.jsonl");
    assert_eq!(replay(cases, doc_oracle::check), 480);
}

#[test]
fn commands_keys_and_history_do_what_the_editor_does() {
    let cases = include_str!("cases/oracle-state.jsonl");
    assert_eq!(replay(cases, state_oracle::check), 960);
}
