//! Numbers and strings are written like `JSON.stringify` does: the cases in
//! `tests/dati/js-json.json` were written by Bun (`scripts/modello/fixture-json.ts`).

#![allow(clippy::unwrap_used)]

use lettera_model::{from_json, to_json, Error, Value};

fn fixture() -> serde_json::Value {
    let text = include_str!("dati/js-json.json");
    serde_json::from_str(text).unwrap()
}

fn entries(fixture: &serde_json::Value, section: &str, a: &str, b: &str) -> Vec<(String, String)> {
    fixture[section]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            (
                v[a].as_str().unwrap().to_owned(),
                v[b].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn numbers_are_written_like_javascript() {
    let cases = entries(&fixture(), "numeri", "ingresso", "atteso");
    assert!(cases.len() > 3000);
    for (input, expected) in &cases {
        let doc = from_json(&format!(r#"{{"type":"x","attrs":{{"n":{input}}}}}"#)).unwrap();
        let written = to_json(&doc);
        let line = format!("    \"n\": {expected}\n");
        assert!(
            written.contains(&line),
            "input {input}: expected {expected}, written {}",
            written.lines().nth(3).unwrap_or("")
        );
        // And what JavaScript writes is read back identical: going back changes nothing.
        assert_eq!(
            to_json(&from_json(&written).unwrap()),
            written,
            "input {input}"
        );
    }
}

#[test]
fn strings_are_written_like_javascript() {
    let cases = entries(&fixture(), "stringhe", "testo", "atteso");
    assert!(cases.len() > 130);
    for (text, expected) in &cases {
        let json = format!("{{\n  \"type\": \"text\",\n  \"text\": {expected}\n}}");
        let node = from_json(&json).unwrap();
        assert_eq!(
            node.text.as_deref(),
            Some(text.as_str()),
            "reading {expected}"
        );
        assert_eq!(to_json(&node), json, "writing {text:?}");
    }
}

#[test]
fn out_of_range_numbers() {
    let write = |n: f64| {
        let mut doc = from_json(r#"{"type":"x"}"#).unwrap();
        doc.attrs.insert("n", Value::Number(n));
        to_json(&doc)
    };
    assert!(write(-0.0).contains("\"n\": 0\n"));
    assert!(write(1.0).contains("\"n\": 1\n"));
    assert!(write(1e21).contains("\"n\": 1e+21\n"));
    assert!(write(1e-7).contains("\"n\": 1e-7\n"));
    // Like JSON.stringify: non-finite values become null.
    assert!(write(f64::NAN).contains("\"n\": null\n"));
    assert!(write(f64::INFINITY).contains("\"n\": null\n"));
}

#[test]
fn a_lone_surrogate_is_an_error() {
    // JavaScript writes it as \ud83d: a Rust String cannot hold it.
    let error = from_json(r#"{"type":"text","text":"\ud83d"}"#).unwrap_err();
    assert!(matches!(error, Error::Json { line: 1, .. }), "{error}");
    // The whole pair, written as an escape, is the emoji.
    let node = from_json(r#"{"type":"text","text":"\ud83d\ude00"}"#).unwrap();
    assert_eq!(node.text.as_deref(), Some("😀"));
}
