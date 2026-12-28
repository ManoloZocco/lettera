//! Backup snapshots: the manifest of one, what a new one has to copy, the names, and which old ones
//! to delete. The port of `src/lib/backup.ts`.

use std::collections::{HashMap, HashSet};

use crate::date::{digit_groups, overflowing, DateTime};
use crate::json::{self, Json, Object, Text};
use crate::Error;

/// Name of the file of a snapshot that maps the copies to their original paths.
pub const MANIFEST_NAME: &str = "lettera-manifest.json";
/// In a snapshot that has not all it should: it is there from the start, and goes when all is copied. So also one
/// that the app was closed in the middle of has it. It lists what is missing, when that is known.
pub const INCOMPLETE_NAME: &str = "lettera-incompleto.txt";

/// Where guest files sit inside a snapshot, apart from those of the vault.
pub const GUEST_DIR: &str = "ospiti";

const MAX_SNAPSHOTS: usize = 50;
const RETENTION_MS: i64 = 30 * 24 * 60 * 60 * 1000;

/// A file in a snapshot. A field is `None` when it is missing or has a value of another type; the
/// latter stays in `extra`, together with the fields this version does not know.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ManifestFile {
    pub name: Option<String>,
    pub original_path: Option<String>,
    pub is_scratch: Option<bool>,
    pub key: Option<String>,
    pub size: Option<f64>,
    pub modified_at: Option<f64>,
    /// `vault`, `guest` or `scratch`.
    pub source: Option<String>,
    pub extra: Object,
}

/// The manifest of a snapshot.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Manifest {
    /// ISO date.
    pub created_at: Option<String>,
    pub files: Vec<ManifestFile>,
    /// The snapshot the unchanged files were linked from.
    pub based_on: Option<String>,
    pub extra: Object,
}

fn text(v: &Json) -> Option<String> {
    // A lone surrogate stays in `extra`, as it is.
    match v {
        Json::String(Text::Utf8(s)) => Some(s.clone()),
        _ => None,
    }
}

fn number(v: &Json) -> Option<f64> {
    match v {
        Json::Number(n) => Some(*n),
        _ => None,
    }
}

fn file_from(entry: &Object) -> ManifestFile {
    let mut file = ManifestFile::default();
    for (key, value) in entry.iter() {
        let known = match &*key.lossy() {
            "name" => text(value).map(|v| file.name = Some(v)),
            "originalPath" => text(value).map(|v| file.original_path = Some(v)),
            "isScratch" => match value {
                Json::Bool(v) => {
                    file.is_scratch = Some(*v);
                    Some(())
                }
                _ => None,
            },
            "key" => text(value).map(|v| file.key = Some(v)),
            "size" => number(value).map(|v| file.size = Some(v)),
            "modifiedAt" => number(value).map(|v| file.modified_at = Some(v)),
            "source" => text(value).map(|v| file.source = Some(v)),
            _ => None,
        };
        if known.is_none() {
            file.extra.push_entry(key.clone(), value.clone());
        }
    }
    file
}

/// Reads a manifest; `Ok(None)` for the text `null`. An error is a manifest the app cannot build
/// on: the next snapshot then copies everything. (Today the app stops making backups instead, until
/// the folder is changed or the app restarted.)
pub fn parse_manifest(source: &str) -> Result<Option<Manifest>, Error> {
    let value = json::parse(source)?;
    let object = match value {
        Json::Null => return Ok(None),
        Json::Object(o) => o,
        _ => return Ok(Some(Manifest::default())),
    };
    let mut manifest = Manifest::default();
    for (key, value) in object.iter() {
        let known = match &*key.lossy() {
            "createdAt" => text(value).map(|v| manifest.created_at = Some(v)),
            "basedOn" => text(value).map(|v| manifest.based_on = Some(v)),
            "files" => match value {
                Json::Array(entries) => {
                    for entry in entries {
                        match entry {
                            Json::Null => return Err(Error::NotAList("files")),
                            Json::Object(o) => manifest.files.push(file_from(o)),
                            _ => {}
                        }
                    }
                    Some(())
                }
                // A string is a list of characters, none of which has a key.
                Json::String(_) | Json::Null => Some(()),
                _ => return Err(Error::NotAList("files")),
            },
            _ => None,
        };
        if known.is_none() {
            manifest.extra.push_entry(key.clone(), value.clone());
        }
    }
    Ok(Some(manifest))
}

impl Manifest {
    /// The text of `lettera-manifest.json`.
    pub fn to_json(&self) -> String {
        let file = |f: &ManifestFile| {
            let mut o = Object::new();
            let text = |o: &mut Object, key: &str, v: &Option<String>| {
                if let Some(v) = v {
                    o.push(key, Json::string(v));
                }
            };
            text(&mut o, "name", &f.name);
            text(&mut o, "originalPath", &f.original_path);
            if let Some(v) = f.is_scratch {
                o.push("isScratch", Json::Bool(v));
            }
            text(&mut o, "key", &f.key);
            if let Some(v) = f.size {
                o.push("size", Json::Number(v));
            }
            if let Some(v) = f.modified_at {
                o.push("modifiedAt", Json::Number(v));
            }
            text(&mut o, "source", &f.source);
            o.append(&f.extra);
            Json::Object(o)
        };
        let mut o = Object::new();
        if let Some(v) = &self.created_at {
            o.push("createdAt", Json::string(v));
        }
        // A `files` of another type is in `extra`.
        if self.extra.get("files").is_none() {
            o.push("files", Json::Array(self.files.iter().map(file).collect()));
        }
        if let Some(v) = &self.based_on {
            o.push("basedOn", Json::string(v));
        }
        o.append(&self.extra);
        Json::Object(o).to_pretty()
    }
}

/// A file of the vault as the walk of the folder reports it.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub key: String,
    pub size: f64,
    pub modified_at: f64,
}

/// What to do with a file in a new snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Read it from the vault.
    Copy,
    /// Hard link the copy that the previous snapshot holds.
    Link,
}

/// One step of a snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    pub key: String,
    pub action: Action,
}

/// What a new snapshot has to do, file by file: a file is unchanged when the previous snapshot holds
/// it with the same size and modification time.
pub fn incremental_plan(files: &[Candidate], previous: Option<&Manifest>) -> Vec<Step> {
    let mut held: HashMap<&str, &ManifestFile> = HashMap::new();
    for entry in previous.map_or(&[][..], |m| &m.files) {
        if let Some(key) = entry.key.as_deref().filter(|k| !k.is_empty()) {
            held.insert(key, entry);
        }
    }
    files
        .iter()
        .map(|file| {
            let unchanged = held
                .get(file.key.as_str())
                .is_some_and(|b| b.size == Some(file.size) && b.modified_at == Some(file.modified_at));
            Step { key: file.key.clone(), action: if unchanged { Action::Link } else { Action::Copy } }
        })
        .collect()
}

/// The names of the copies of a snapshot, so that none lands on another. Names that differ only in case are one
/// file on macOS and Windows, and count as one everywhere.
#[derive(Debug, Clone, Default)]
pub struct Names {
    taken: HashSet<String>,
    /// For a name already asked for, the first number not tried yet.
    next: HashMap<String, usize>,
}

impl Names {
    /// Marks a name as in use.
    pub fn take(&mut self, name: &str) {
        self.taken.insert(name.to_lowercase());
    }

    /// `name`, or the first of `name_1`, `name_2`... that no other copy has, with the number before the
    /// extension. The name is then in use. It may have folders before it, divided by `/`.
    pub fn unique(&mut self, name: &str) -> String {
        let lower = name.to_lowercase();
        if self.taken.insert(lower.clone()) {
            return name.to_owned();
        }
        let base = name.rfind('/').map_or(0, |slash| slash + 1);
        let (stem, extension) = match name.rfind('.') {
            Some(dot) if dot > base => name.split_at(dot),
            _ => (name, ""),
        };
        let n = self.next.entry(lower).or_insert(1);
        loop {
            let unique = format!("{stem}_{n}{extension}");
            *n += 1;
            if self.taken.insert(unique.to_lowercase()) {
                return unique;
            }
        }
    }
}

/// The name a copy of each path takes in `folder` (empty, or with its `/`): `readme.md`, `readme_1.md`,
/// `readme_2.md`.
pub fn unique_names<S: AsRef<str>>(paths: &[S], folder: &str, names: &mut Names) -> Vec<String> {
    paths
        .iter()
        .map(|path| {
            let path = path.as_ref();
            let base = path.rsplit(['/', '\\']).next().unwrap_or(path);
            names.unique(&format!("{folder}{base}"))
        })
        .collect()
}

/// The name of the folder of a snapshot, `YYYY-MM-DD_HHmm`.
pub fn snapshot_name(at: &DateTime) -> String {
    format!("{}-{:02}-{:02}_{:02}{:02}", at.year, at.month, at.day, at.hour, at.minute)
}

/// The moment a folder name says, or `None` if it is not one. As in the app, fields out of range
/// count on: `2026-02-31` is the 3rd of March.
pub fn parse_snapshot_name(name: &str) -> Option<DateTime> {
    let groups = [(4, Some(b'-')), (2, Some(b'-')), (2, Some(b'_')), (2, None), (2, None)];
    let ([year, month, day, hour, minute], rest) = digit_groups(name, groups)?;
    rest.is_empty().then(|| overflowing(year, month, day, hour, minute, 0))
}

/// What can go of `to_purge`: a complete snapshot only if [`MAX_SNAPSHOTS`] complete ones are newer, or a file that
/// cannot be copied would in time leave only snapshots without it.
pub fn without_last_complete<S: AsRef<str>>(
    to_purge: Vec<String>,
    names: &[S],
    is_complete: impl Fn(&str) -> bool,
) -> Vec<String> {
    if to_purge.is_empty() {
        return to_purge;
    }
    let wanted: HashSet<&str> = to_purge.iter().map(String::as_str).collect();
    let mut newest_first: Vec<&str> = names.iter().map(AsRef::as_ref).filter(|n| parse_snapshot_name(n).is_some()).collect();
    newest_first.sort_unstable_by(|a, b| b.cmp(a));
    let mut complete = 0;
    let mut purge = Vec::new();
    for name in newest_first {
        // From here on there is nothing to ask: there can be thousands of them.
        if complete < MAX_SNAPSHOTS && is_complete(name) {
            complete += 1;
        } else if wanted.contains(name) {
            purge.push(name.to_owned());
        }
    }
    purge
}

/// The snapshots to delete: those that are neither among the newest 50 nor less than 30 days old.
/// `now` is in milliseconds; `to_epoch` turns a local time into an instant, with `None` for a time
/// the clock skips, whose snapshot is then kept like any other folder that is not a snapshot.
pub fn snapshots_to_purge<S: AsRef<str>>(
    names: &[S],
    now: i64,
    to_epoch: impl Fn(&DateTime) -> Option<i64>,
) -> Vec<String> {
    let cutoff = now.saturating_sub(RETENTION_MS);
    let mut dated: Vec<(&str, i64)> = names
        .iter()
        .filter_map(|n| Some((n.as_ref(), to_epoch(&parse_snapshot_name(n.as_ref())?)?)))
        .collect();
    // Newest first; stable, so equal moments keep their order.
    dated.sort_by_key(|&(_, at)| std::cmp::Reverse(at));
    dated.into_iter().skip(MAX_SNAPSHOTS).filter(|&(_, at)| at < cutoff).map(|(n, _)| n.to_owned()).collect()
}
