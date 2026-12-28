//! A copy of the vault every now and then, in a folder of the user, as today's app makes it: the two
//! can go on from each other's.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{App, AppContext, AsyncApp, Global, SharedString, Task};
use jiff::Zoned;
use lettera_disk::{readable_files, atomic_write, copy, link_or_copy};
use lettera_project::backup::{
    Action, Candidate, Manifest, ManifestFile, Names, GUEST_DIR, INCOMPLETE_NAME, MANIFEST_NAME, incremental_plan,
    parse_manifest, parse_snapshot_name, snapshot_name, snapshots_to_purge, unique_names, without_last_complete,
};
use lettera_workspace::vault;

use crate::document::Document;
use crate::notices::Mood;
use crate::{Environment, LetteraWindow, time};

/// If a name is the same in another case.
pub const IGNORE_CASE: bool = cfg!(any(target_os = "macos", windows));

/// A note with no file is worth a copy from this many characters.
const WORTH: usize = 100;

/// The work that goes on while there is a folder for the copies.
struct Backups(#[allow(dead_code)] Option<Task<()>>);

impl Global for Backups {}

/// Starts again, with the settings of now: the first copy is after a few seconds.
pub fn schedule(cx: &mut App) {
    let settings = &cx.global::<Environment>().settings;
    let (folder, every) = (settings.backup_folder.clone(), settings.backup_interval);
    let wanted = !folder.is_empty() && every > 0.;
    let every = Duration::from_secs_f64((every / 1000.).clamp(1., 1e9));
    let work = async move |cx: &mut AsyncApp| {
        cx.background_executor().timer(Duration::from_secs(5)).await;
        // If the user was told that something is not copied.
        let mut is_told = false;
        loop {
            let job = cx.update(|cx| Job::new(PathBuf::from(&folder), cx));
            match cx.background_spawn(async move { job.run(&Zoned::now()) }).await {
                Ok(missing) if missing.is_empty() => is_told = false,
                Ok(missing) if !is_told => {
                    is_told = true;
                    cx.update(|cx| incomplete(&missing, cx));
                }
                Ok(_) => {}
                Err(error) => {
                    // Every few minutes it would be the same.
                    crate::report::complain!("the backups stopped: {error}");
                    return cx.update(stopped);
                }
            }
            cx.background_executor().timer(every).await;
        }
    };
    let task = wanted.then(|| cx.spawn(work));
    cx.set_global(Backups(task));
}

/// Tells the user, in the window in front.
fn stopped(cx: &mut App) {
    let detail = cx.global::<Environment>().texts.get("backup.stoppedDesc");
    tell(Mood::Bad, "backup.stopped", detail, cx);
}

/// The same for what could not be copied.
fn incomplete(missing: &[String], cx: &mut App) {
    let texts = &cx.global::<Environment>().texts;
    let detail = texts.with("backup.incompleteDesc", "count", &missing.len().to_string());
    let detail = detail.replace("{{name}}", missing.first().map_or("", String::as_str));
    tell(Mood::Careful, "backup.incomplete", detail.into(), cx);
}

fn tell(mood: Mood, text: &str, detail: SharedString, cx: &mut App) {
    let text = cx.global::<Environment>().texts.get(text);
    let Some(window) = crate::front(cx) else { return };
    window.update(cx, |this, _, cx| this.notify(mood, "backup", text, Some(detail), None, cx)).ok();
}

/// What a copy is made of.
struct Job {
    folder: PathBuf,
    vault: String,
    open: Vec<String>,
    /// The documents without a file, with their titles.
    loose: Vec<(String, Document)>,
}

impl Job {
    fn new(folder: PathBuf, cx: &mut App) -> Self {
        let mut job =
            Self { folder, vault: cx.global::<Environment>().settings.vault_folder.clone(), open: Vec::new(), loose: Vec::new() };
        for window in cx.windows().iter().filter_map(|window| window.downcast::<LetteraWindow>()) {
            let Ok(window) = window.read(cx) else { continue };
            for tab in window.panes.tabs() {
                match &tab.path {
                    Some(path) if !job.open.contains(path) => job.open.push(path.clone()),
                    Some(_) => {}
                    None => job.loose.push((tab.title.clone(), tab.content.clone())),
                }
            }
        }
        job
    }

    /// Makes the copy. Gives what is there and could not be copied. An error if there can be no copy in that folder.
    fn run(&self, now: &Zoned) -> Result<Vec<String>, String> {
        // Not made here: it would be in the place where a disk will be connected.
        if !self.folder.is_dir() {
            return Err(format!("{} is not there", self.folder.display()));
        }
        let backups = self.folder.join("backup");
        let name = snapshot_name(&time::local(now));
        let previous = previous(&backups);
        if previous.as_ref().is_some_and(|(last, manifest)| *last == name && manifest.is_some()) {
            return Ok(Vec::new());
        }
        let outside = |file: &str| vault::is_guest(&backups.to_string_lossy(), file, IGNORE_CASE);
        let files = if self.vault.is_empty() {
            Vec::new()
        } else {
            // A disk that is not connected comes back.
            let Ok(files) = readable_files(Path::new(&self.vault)) else { return Ok(Vec::new()) };
            // Of any kind, also those that the devices do not exchange. The files of this copy itself go where those in
            // the vault would, as when a copy is put back by hand.
            let wanted = |key: &str| {
                ![MANIFEST_NAME, INCOMPLETE_NAME].iter().any(|own| key.eq_ignore_ascii_case(own))
                    && vault::path_of(&self.vault, key).is_some_and(|path| outside(&path))
            };
            files.into_iter().filter(|file| wanted(&file.key)).collect()
        };
        let here = backups.join(&name);
        std::fs::create_dir_all(&here).map_err(|error| error.to_string())?;
        let sign = here.join(INCOMPLETE_NAME);
        if let Err(error) = atomic_write(&sign, b"") {
            std::fs::remove_dir_all(&here).ok();
            return Err(error);
        }
        let mut missing = Vec::new();
        let mut copied = self.copy_vault(&files, previous.as_ref(), &backups, &here, &mut missing);
        copied.extend(self.copy_others(&files, &here, &mut missing));
        if copied.is_empty() {
            return std::fs::remove_dir_all(&here).map(|()| missing).map_err(|error| error.to_string());
        }
        let manifest = Manifest {
            created_at: Some(now.timestamp().to_string()),
            files: copied,
            based_on: previous.map(|(name, _)| name),
            ..Manifest::default()
        };
        if atomic_write(&here.join(MANIFEST_NAME), manifest.to_json().as_bytes()).is_err() {
            // The copies are there all the same, but it cannot be told where they go back.
            missing.push(MANIFEST_NAME.to_owned());
        }
        if missing.is_empty() {
            std::fs::remove_file(sign).ok();
        } else {
            // If there is no room for the list, the empty one says enough.
            atomic_write(&sign, format!("{}\n", missing.join("\n")).as_bytes()).ok();
        }
        let names = folders(&backups);
        let old = snapshots_to_purge(&names, now.timestamp().as_millisecond(), time::epoch);
        for old in without_last_complete(old, &names, |name| !backups.join(name).join(INCOMPLETE_NAME).exists()) {
            std::fs::remove_dir_all(backups.join(old)).ok();
        }
        Ok(missing)
    }

    fn copy_vault(
        &self,
        files: &[lettera_disk::VaultFile],
        previous: Option<&(String, Option<Manifest>)>,
        backups: &Path,
        here: &Path,
        missing: &mut Vec<String>,
    ) -> Vec<ManifestFile> {
        let manifest = previous.and_then(|(_, manifest)| manifest.as_ref());
        let candidates: Vec<_> = files
            .iter()
            .map(|file| Candidate { key: file.key.clone(), size: file.size as f64, modified_at: file.modified_at as f64 })
            .collect();
        let held_names: HashMap<&str, &str> = manifest
            .map_or(&[][..], |manifest| &manifest.files)
            .iter()
            .filter_map(|held| Some((held.key.as_deref()?, held.name.as_deref().or(held.key.as_deref())?)))
            .collect();
        let steps = incremental_plan(&candidates, manifest);
        let mut copied = Vec::new();
        for (step, file) in steps.into_iter().zip(files) {
            let Some(source) = vault::path_of(&self.vault, &step.key) else { continue };
            let to = here.join(&step.key);
            let held = previous.filter(|_| step.action == Action::Link);
            let held = held.and_then(|(name, _)| Some(backups.join(name).join(held_names.get(step.key.as_str())?)));
            // The copy of the last time may be gone, or be empty for a defect of older versions.
            let linked = held.is_some_and(|held| link_or_copy(&held, &to, Some(file.size)).is_ok());
            // The file may have been saved since it was looked at.
            let size = match if linked { Ok(file.size) } else { copy(Path::new(&source), &to) } {
                Ok(size) => size,
                Err(error) => {
                    crate::report::complain!("{} is not in the backup: {error}", step.key);
                    // One that was deleted meanwhile is not missing, unless all the vault is gone.
                    if is_there(&source) || !is_there(&self.vault) {
                        missing.push(step.key);
                    }
                    continue;
                }
            };
            copied.push(ManifestFile {
                name: Some(step.key.clone()),
                original_path: Some(source),
                key: Some(step.key),
                size: Some(size as f64),
                modified_at: Some(file.modified_at as f64),
                source: Some("vault".into()),
                ..ManifestFile::default()
            });
        }
        copied
    }

    /// The open files from out of the vault, and the documents without a file.
    fn copy_others(&self, files: &[lettera_disk::VaultFile], here: &Path, missing: &mut Vec<String>) -> Vec<ManifestFile> {
        let mut names = Names::default();
        names.take(MANIFEST_NAME);
        names.take(INCOMPLETE_NAME);
        for file in files {
            names.take(&file.key);
        }
        let guests: Vec<_> =
            self.open.iter().filter(|path| self.vault.is_empty() || vault::is_guest(&self.vault, path, IGNORE_CASE)).collect();
        let folder = if self.vault.is_empty() { String::new() } else { format!("{GUEST_DIR}/") };
        let mut copied = Vec::new();
        for (path, name) in guests.iter().zip(unique_names(&guests, &folder, &mut names)) {
            match copy(Path::new(path), &here.join(&name)) {
                Ok(_) => copied.push(ManifestFile {
                    name: Some(name),
                    original_path: Some((*path).clone()),
                    source: Some("guest".into()),
                    ..ManifestFile::default()
                }),
                Err(error) => {
                    crate::report::complain!("{path} is not in the backup: {error}");
                    if is_there(path) {
                        missing.push(lettera_workspace::paths::file_name(path).to_owned());
                    }
                }
            }
        }
        for (title, document) in &self.loose {
            let Ok(text) = document.to_text() else { continue };
            if text.trim().chars().count() <= WORTH {
                continue;
            }
            let title: String = title.chars().map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c }).collect();
            let name = names.unique(&format!("scratch_{title}.md"));
            match atomic_write(&here.join(&name), text.as_bytes()) {
                Ok(()) => copied.push(ManifestFile {
                    name: Some(name),
                    original_path: Some(String::new()),
                    is_scratch: Some(true),
                    source: Some("scratch".into()),
                    ..ManifestFile::default()
                }),
                Err(error) => {
                    crate::report::complain!("{title} is not in the backup: {error}");
                    missing.push(title);
                }
            }
        }
        copied
    }
}

/// One that cannot be asked about is there: better a word too many than a copy that is not.
fn is_there(path: &str) -> bool {
    Path::new(path).try_exists().unwrap_or(true)
}

pub fn folders(backups: &Path) -> Vec<String> {
    let entries = std::fs::read_dir(backups).into_iter().flatten().flatten();
    let folders = entries.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()));
    folders.map(|entry| entry.file_name().to_string_lossy().into_owned()).collect()
}

/// What is in a copy, if it can be read.
pub fn manifest(copy: &Path) -> Option<Manifest> {
    let text = std::fs::read_to_string(copy.join(MANIFEST_NAME)).ok()?;
    parse_manifest(&text).ok().flatten()
}

/// The last copy, and what is in it if it can be read.
fn previous(backups: &Path) -> Option<(String, Option<Manifest>)> {
    let last = folders(backups).into_iter().filter(|name| parse_snapshot_name(name).is_some()).max()?;
    let manifest = manifest(&backups.join(&last));
    Some((last, manifest))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn old_copies_go_and_the_empty_ones_heal() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        std::fs::create_dir_all(path("vault/a")).unwrap();
        std::fs::write(path("vault/a/uno.md"), "uno").unwrap();
        std::fs::write(path("vault/foto.png"), [0x89, 0xff, 0]).unwrap();
        std::fs::write(path("vault").join(MANIFEST_NAME), "{}").unwrap();
        // The copies are in the vault itself.
        let job = Job { folder: path("vault"), vault: path("vault").to_string_lossy().into(), open: Vec::new(), loose: Vec::new() };
        let at = |text: &str| format!("{text}[Europe/Rome]").parse::<Zoned>().unwrap();
        for n in 0..52 {
            job.run(&at(&format!("2025-01-01T10:{n:02}:00+01:00"))).unwrap();
        }
        let last = path("vault/backup/2025-01-01_1051");
        let manifest = std::fs::read_to_string(last.join(MANIFEST_NAME)).unwrap();
        assert_eq!(manifest.matches("\"key\"").count(), 2, "{manifest}");
        // All of the vault, byte for byte.
        assert_eq!(std::fs::read(last.join("foto.png")).unwrap(), [0x89, 0xff, 0]);
        // Emptied by an older version: the next one takes the file of the vault again.
        std::fs::write(last.join("a/uno.md"), "").unwrap();
        job.run(&at("2025-03-01T11:00:00+01:00")).unwrap();
        assert_eq!(std::fs::read_to_string(path("vault/backup/2025-03-01_1100/a/uno.md")).unwrap(), "uno");
        // The newest fifty stay, however old.
        let copies = folders(&path("vault/backup"));
        assert_eq!(copies.len(), 50);
        assert!(!copies.contains(&"2025-01-01_1002".to_owned()));
    }

    #[test]
    fn copies_without_something_say_it_and_do_not_push_out_the_complete_ones() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        for name in ["vault", "copie", "fuori/cartella.md"] {
            std::fs::create_dir_all(path(name)).unwrap();
        }
        std::fs::write(path("vault/uno.md"), "uno").unwrap();
        let text = |name: &str| path(name).to_string_lossy().into_owned();
        let job = |open: &[&str]| Job {
            folder: path("copie"),
            vault: text("vault"),
            open: open.iter().map(|name| text(name)).collect(),
            loose: Vec::new(),
        };
        let at = |text: &str| format!("{text}:00+01:00[Europe/Rome]").parse::<Zoned>().unwrap();
        // One that is gone is not missing.
        assert!(job(&["fuori/tolto.md"]).run(&at("2025-01-01T09:00")).unwrap().is_empty());
        assert!(!path("copie/backup/2025-01-01_0900").join(INCOMPLETE_NAME).exists());
        // A folder cannot be copied as a file: there it is, and it is not in the copy.
        for n in 0..52 {
            let missing = job(&["fuori/cartella.md"]).run(&at(&format!("2025-01-01T10:{n:02}"))).unwrap();
            assert_eq!(missing, ["cartella.md"]);
        }
        let last = path("copie/backup/2025-01-01_1051");
        assert_eq!(std::fs::read_to_string(last.join(INCOMPLETE_NAME)).unwrap(), "cartella.md\n");
        assert_eq!(std::fs::read_to_string(last.join("uno.md")).unwrap(), "uno");
        // Two months later the old ones without something go, and the complete one stays.
        assert!(job(&[]).run(&at("2025-03-01T11:00")).unwrap().is_empty());
        let copies = folders(&path("copie/backup"));
        assert!(copies.contains(&"2025-01-01_0900".to_owned()), "{copies:?}");
        assert!(!copies.contains(&"2025-01-01_1000".to_owned()), "{copies:?}");
        assert_eq!(copies.len(), 51);
    }
}
