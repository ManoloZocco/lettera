//! The Rust normalization of the raw packages (`tests/data/<name>/documento*-{docx,odt}.zip`,
//! produced by the TS export with `bun run oracolo:zip`) must give, file by file and byte by byte,
//! the folders `tests/golden/<name>/attesi/documento*-{docx,odt}/` (`_pacchetto.txt` included).

#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use lettera_golden::normalize::normalize_package;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// All the files under `dir`, with the relative path written with `/`.
fn files_in_dir(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fn visit(base: &Path, current: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(base, &path, out);
            } else {
                let relative = path
                    .strip_prefix(base)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.insert(relative, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(dir, dir, &mut out);
    out
}

fn compare(name: &str, package: &str, zip: &Path, expected_dir: &Path) {
    let entries = normalize_package(&fs::read(zip).unwrap())
        .unwrap_or_else(|e| panic!("{name}/{package}: {e}"));
    let actual_files: BTreeMap<String, Vec<u8>> =
        entries.into_iter().map(|v| (v.path, v.content)).collect();
    let expected = files_in_dir(expected_dir);

    let extra: Vec<_> = actual_files.keys().filter(|k| !expected.contains_key(*k)).collect();
    let missing: Vec<_> = expected.keys().filter(|k| !actual_files.contains_key(*k)).collect();
    assert!(
        extra.is_empty() && missing.is_empty(),
        "{name}/{package}: different files. Extra: {extra:?}; missing: {missing:?}"
    );
    for (path, expected_content) in &expected {
        let actual = &actual_files[path];
        if actual != expected_content {
            let a = String::from_utf8_lossy(expected_content);
            let o = String::from_utf8_lossy(actual);
            let difference = a.lines().zip(o.lines()).enumerate().find(|(_, (x, y))| x != y);
            let detail = match difference {
                Some((i, (x, y))) => format!("line {}: expected {x:?}, got {y:?}", i + 1),
                None => format!("length: expected {} lines, got {}", a.lines().count(), o.lines().count()),
            };
            panic!("{name}/{package}/{path}: differs from the expected output ({detail})");
        }
    }
}

#[test]
fn rust_normalization_reproduces_the_expected_output_for_every_package() {
    let data = root().join("tests/data");
    let golden = root().join("../../tests/golden");
    let mut tested = 0;
    for dir in fs::read_dir(&data).unwrap() {
        let dir = dir.unwrap().path();
        let name = dir.file_name().unwrap().to_string_lossy().into_owned();
        for zip in fs::read_dir(&dir).unwrap() {
            let zip = zip.unwrap().path();
            let Some(package) = zip.file_stem().map(|s| s.to_string_lossy().into_owned()) else {
                continue;
            };
            if zip.extension().is_none_or(|e| e != "zip") {
                continue;
            }
            compare(&name, &package, &zip, &golden.join(&name).join("attesi").join(&package));
            tested += 1;
        }
    }
    // 14 documents x (docx + odt), plus the two "moderno" packages of testo-italiano.
    assert_eq!(tested, 14 * 2 + 2, "packages tested");
    println!("Rust normalization: {tested} packages identical to the expected output");
}
