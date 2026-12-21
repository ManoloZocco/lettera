//! `odt::write` gives, after normalization, every `attesi/documento-odt/` and `attesi/documento-moderno-odt/`
//! of the golden corpus (`tests/golden/`), pictures included.
//!
//! The input is the one of `scripts/golden/congela.ts`: the settled editor (`doc-assestato.json`, or
//! `doc.json`), the name of the folder as title, Italian, no variables, and the pictures that the app can
//! read (local files and `data:` URLs that are PNG, JPEG, GIF or BMP).

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lettera_formats::export::{image_sources, probe_image, ExportImage, ExportOptions, Language, Style};
use lettera_formats::odt::write;
use lettera_golden::normalize::normalize_package;
use lettera_model::{from_json, Node};

fn golden() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden")
}

fn base64(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut bits, mut count) = (0u32, 0);
    for c in text.bytes().take_while(|&c| c != b'=') {
        let digit = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|&d| d == c);
        bits = (bits << 6) | digit.unwrap() as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

fn read_image(src: &str) -> Option<ExportImage> {
    let data = if let Some(path) = src.strip_prefix("localfile://localhost/golden/") {
        fs::read(golden().join(path)).ok()?
    } else {
        base64(src.strip_prefix("data:")?.split_once(";base64,")?.1)
    };
    let probe = probe_image(&data)?;
    Some(ExportImage { data, kind: probe.kind, width: probe.width, height: probe.height })
}

fn document(expected: &Path) -> Node {
    let settled = expected.join("doc-assestato.json");
    let input = if settled.is_file() { settled } else { expected.join("doc.json") };
    from_json(&fs::read_to_string(input).unwrap()).unwrap()
}

fn read_folder(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_folder(base, &path, out);
        } else {
            let name = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            out.insert(name, fs::read(&path).unwrap());
        }
    }
}

#[test]
fn odt_matches_the_expected_output_on_the_whole_golden_corpus() {
    let mut compared = 0;
    let mut pictures = 0;
    for dir in fs::read_dir(golden()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.is_dir()) {
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        let attesi = dir.join("attesi");
        for (folder, style) in [("documento-odt", Style::Classic), ("documento-moderno-odt", Style::Modern)] {
            if !attesi.join(folder).is_dir() {
                continue;
            }
            let doc = document(&attesi);
            let images = image_sources(&doc)
                .into_iter()
                .filter_map(|src| Some((src.to_owned(), read_image(src)?)))
                .collect();
            let options = ExportOptions {
                title: name.clone(),
                style,
                language: Some(Language::It),
                variables: Some(Default::default()),
                images,
                created: "2026-12-21T10:30:00".to_owned(),
                ..ExportOptions::default()
            };
            let written = normalize_package(&write(&doc, &options).unwrap()).unwrap();
            let written: BTreeMap<String, Vec<u8>> = written.into_iter().map(|e| (e.path, e.content)).collect();
            let mut expected = BTreeMap::new();
            read_folder(&attesi.join(folder), &attesi.join(folder), &mut expected);
            pictures += expected.keys().filter(|k| k.starts_with("Pictures/")).count();
            let names = |m: &BTreeMap<String, Vec<u8>>| m.keys().cloned().collect::<Vec<_>>();
            assert_eq!(names(&written), names(&expected), "{name}/{folder}");
            for (path, content) in &expected {
                let (got, want) = (String::from_utf8_lossy(&written[path]), String::from_utf8_lossy(content));
                if written[path] != *content {
                    let line = got.lines().zip(want.lines()).find(|(a, b)| a != b);
                    panic!("{name}/{folder}/{path} differs: {line:?}");
                }
            }
            compared += 1;
        }
    }
    assert!(compared >= 15, "compared {compared} packages");
    assert!(pictures >= 4, "compared {pictures} pictures");
}
