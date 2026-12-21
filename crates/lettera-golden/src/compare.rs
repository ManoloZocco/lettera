//! The comparison between the Rust side and the TypeScript oracle.
//!
//! The extension point is [`OPERATIONS`]: a list of operations. Each operation says which
//! operation of the TS oracle to run (`scripts/oracolo/oracolo.ts`), which Rust function
//! produces the same result from that output, and which files of the TS output are
//! compared (by path prefix). When a Rust side arrives for a format (tasks 4-9 of Phase 1)
//! a line is added here, without touching the rest.

use lettera_formats::export::ExportOptions;
use lettera_formats::markdown::write;
use lettera_formats::{docx, odt};
use lettera_model::{from_json, to_json, Node};

use crate::normalize::normalize_package;
use crate::odt::options_from_json;

/// A file of the output, TS or Rust: relative path with `/` and content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub path: String,
    pub content: Vec<u8>,
}

/// What the Rust side receives: the output of the TS oracle (the raw package too, for the
/// operations that start from it).
pub struct Input<'a> {
    pub ts_output: &'a [File],
}

impl Input<'_> {
    fn file(&self, path: &str) -> Result<&File, String> {
        self.ts_output
            .iter()
            .find(|f| f.path == path)
            .ok_or_else(|| format!("the TS oracle did not produce {path}"))
    }
}

pub struct Operation {
    /// The command-line name.
    pub name: &'static str,
    /// The operation of the TS oracle to run (`OPERAZIONI` in `scripts/oracolo/oracolo.ts`).
    pub ts_oracle: &'static str,
    /// The files of the TS output whose path starts like this are compared.
    pub prefix: &'static str,
    /// The Rust side: returns the files with the same paths as the TS output.
    pub rust: fn(&Input) -> Result<Vec<File>, String>,
}

/// The operations that have a Rust side today.
pub const OPERATIONS: &[Operation] = &[
    Operation {
        name: "json",
        ts_oracle: "apri",
        // `doc.json` and, if there is one, `doc-assestato.json`
        prefix: "doc",
        rust: json,
    },
    Operation {
        name: "scrivi-md",
        ts_oracle: "salva-md",
        prefix: "documento.md",
        rust: write_md,
    },
    Operation {
        name: "scrivi-docx",
        ts_oracle: "esporta-docx",
        prefix: "normalizzato/",
        rust: write_docx,
    },
    Operation {
        name: "scrivi-odt",
        ts_oracle: "esporta-odt",
        prefix: "normalizzato/",
        rust: write_odt,
    },
    Operation {
        name: "normalizza-docx",
        ts_oracle: "esporta-docx",
        prefix: "normalizzato/",
        rust: normalize,
    },
    Operation {
        name: "normalizza-odt",
        ts_oracle: "esporta-odt",
        prefix: "normalizzato/",
        rust: normalize,
    },
];

pub fn operation(name: &str) -> Option<&'static Operation> {
    OPERATIONS.iter().find(|o| o.name == name)
}

/// Round trip through `lettera-model` on the oracle's `doc.json`, and on
/// `doc-assestato.json` when the oracle produces it.
fn json(input: &Input) -> Result<Vec<File>, String> {
    let mut output = vec![round_trip(input.file("doc.json")?)?];
    if let Ok(settled) = input.file("doc-assestato.json") {
        output.push(round_trip(settled)?);
    }
    Ok(output)
}

fn round_trip(original: &File) -> Result<File, String> {
    let text = std::str::from_utf8(&original.content).map_err(|e| e.to_string())?;
    let tree = from_json(text).map_err(|e| e.to_string())?;
    Ok(File {
        path: original.path.clone(),
        content: (to_json(&tree) + "\n").into_bytes(),
    })
}

/// Writes the Markdown in Rust from the settled editor JSON (`ingresso.json`) and the frontmatter.
fn write_md(input: &Input) -> Result<Vec<File>, String> {
    let json = input.file("ingresso.json")?;
    let text = std::str::from_utf8(&json.content).map_err(|e| e.to_string())?;
    let tree = from_json(text).map_err(|e| e.to_string())?;
    let frontmatter = match input.file("frontmatter.txt") {
        Ok(f) => Some(String::from_utf8(f.content.clone()).map_err(|e| e.to_string())?),
        Err(_) => None,
    };
    let md = write(&tree, frontmatter.as_deref()).map_err(|e| e.to_string())?;
    Ok(vec![File {
        path: "documento.md".to_owned(),
        content: md.into_bytes(),
    }])
}

/// Normalizes in Rust the oracle's raw package (`documento.zip`).
fn normalize(input: &Input) -> Result<Vec<File>, String> {
    let zip = input.file("documento.zip")?;
    normalized(&zip.content)
}

/// Writes the DOCX in Rust from the editor JSON and the options.
fn write_docx(input: &Input) -> Result<Vec<File>, String> {
    let (tree, options) = office_input(input)?;
    normalized(&docx::write(&tree, &options).map_err(|e| e.to_string())?)
}

/// Writes the ODT in Rust from the editor JSON and the options.
fn write_odt(input: &Input) -> Result<Vec<File>, String> {
    let (tree, options) = office_input(input)?;
    normalized(&odt::write(&tree, &options).map_err(|e| e.to_string())?)
}

/// What an office export of the TS oracle started from: `ingresso.json` and `opzioni.json`.
fn office_input(input: &Input) -> Result<(Node, ExportOptions), String> {
    let text = |path| std::str::from_utf8(&input.file(path)?.content).map_err(|e| e.to_string());
    let tree = from_json(text("ingresso.json")?).map_err(|e| e.to_string())?;
    let options = serde_json::from_str(text("opzioni.json")?).map_err(|e| e.to_string())?;
    let mut options = options_from_json(&options)?;
    // The date is that of the export: the normalization replaces it, but it must be there.
    options.created = "2000-01-01T00:00:00".to_owned();
    Ok((tree, options))
}

fn normalized(zip: &[u8]) -> Result<Vec<File>, String> {
    let entries = normalize_package(zip).map_err(|e| e.to_string())?;
    Ok(entries
        .into_iter()
        .map(|v| File {
            path: format!("normalizzato/{}", v.path),
            content: v.content,
        })
        .collect())
}

/// The first difference between two outputs, limited to the files with the `prefix`: a file that
/// is missing on one side, or the first differing line of a file (with the path). `None` if they
/// coincide.
pub fn first_difference(rust: &[File], ts: &[File], prefix: &str) -> Option<String> {
    let selected = |fs: &'_ [File]| -> Vec<File> {
        let mut v: Vec<File> = fs
            .iter()
            .filter(|f| f.path.starts_with(prefix))
            .cloned()
            .collect();
        v.sort_by(|a, b| a.path.cmp(&b.path));
        v
    };
    let (rust, ts) = (selected(rust), selected(ts));
    for f in &ts {
        if !rust.iter().any(|r| r.path == f.path) {
            return Some(format!("{}: present in the TS oracle, missing in Rust", f.path));
        }
    }
    for r in &rust {
        let Some(t) = ts.iter().find(|t| t.path == r.path) else {
            return Some(format!("{}: present in Rust, missing in the TS oracle", r.path));
        };
        if r.content != t.content {
            return Some(file_difference(&r.path, &r.content, &t.content));
        }
    }
    None
}

fn file_difference(path: &str, rust: &[u8], ts: &[u8]) -> String {
    let (Ok(r), Ok(t)) = (std::str::from_utf8(rust), std::str::from_utf8(ts)) else {
        let first = rust.iter().zip(ts).position(|(a, b)| a != b);
        return match first {
            Some(i) => format!("{path}: different byte at position {i}"),
            None => format!(
                "{path}: different lengths ({} against {} bytes)",
                rust.len(),
                ts.len()
            ),
        };
    };
    let (mut rust_lines, mut ts_lines) = (r.lines(), t.lines());
    let mut line = 1;
    loop {
        match (rust_lines.next(), ts_lines.next()) {
            (Some(a), Some(b)) if a == b => line += 1,
            (None, None) => return format!("{path}: same lines, but the end of the file is different"),
            (a, b) => {
                return format!(
                    "{path}, line {line}:\n  Rust: {}\n  TS:   {}",
                    a.unwrap_or("(ended)"),
                    b.unwrap_or("(ended)")
                )
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn f(path: &str, text: &str) -> File {
        File {
            path: path.to_owned(),
            content: text.as_bytes().to_vec(),
        }
    }

    #[test]
    fn equal_outputs_have_no_difference() {
        let a = [f("normalizzato/a.xml", "x\ny\n")];
        assert_eq!(first_difference(&a, &a, "normalizzato/"), None);
    }

    #[test]
    fn shows_the_first_differing_line_with_the_path() {
        let rust = [f("normalizzato/a.xml", "x\ny\nz\n")];
        let ts = [f("normalizzato/a.xml", "x\nQ\nz\n")];
        let d = first_difference(&rust, &ts, "normalizzato/").unwrap();
        assert!(d.starts_with("normalizzato/a.xml, line 2"), "{d}");
    }

    #[test]
    fn reports_missing_files_and_ignores_files_outside_the_prefix() {
        let rust = [f("normalizzato/a.xml", "x\n")];
        let ts = [f("normalizzato/a.xml", "x\n"), f("normalizzato/b.xml", "y\n"), f("documento.zip", "zip")];
        let d = first_difference(&rust, &ts, "normalizzato/").unwrap();
        assert!(d.contains("b.xml") && d.contains("missing in Rust"), "{d}");
        assert_eq!(first_difference(&rust, &ts[..1], "normalizzato/"), None);
    }

    #[test]
    fn operations_have_unique_names() {
        for (i, a) in OPERATIONS.iter().enumerate() {
            assert!(OPERATIONS[i + 1..].iter().all(|b| b.name != a.name));
        }
        assert!(operation("json").is_some() && operation("nessuna").is_none());
    }
}
