//! The backups in the settings, where a file is taken back.

use std::path::{Path, PathBuf};

use gpui::{App, Context, Div, Role, ScrollHandle, SharedString, Stateful, Task, Window, div, prelude::*, px};
use lettera_project::backup::{MANIFEST_NAME, parse_snapshot_name};
use lettera_project::date::DateTime;
use lettera_theme::Palette;

use crate::ui::Seen;
use crate::scrollbar::Scrolls as _;
use crate::Environment;
use crate::backup::{folders, manifest};
use crate::controls::{Size, Tone, action, action_icon};
use crate::files::reveal_name;
use crate::icons::sized;
use crate::look::{self, color};
use crate::settings_controls::{SMALL, SizedAs as _};
use crate::ui::{Sights, Spoken as _, bare};

/// Where a file of a backup was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Was {
    At(String),
    /// Nowhere: it was a document without a file.
    Loose,
    /// The oldest backups do not say it.
    Unknown,
}

/// A file that is in a backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub title: String,
    pub copy: PathBuf,
    pub was: Was,
    pub size: Option<u64>,
}

struct Backup {
    date: DateTime,
    files: Vec<File>,
}

pub struct BackupList {
    /// From the newest; `None` while they are being read. Reading them again leaves the old ones.
    backups: Option<Vec<Backup>>,
    is_open: bool,
    /// The one whose files are shown.
    shown: Option<usize>,
    /// The button, the head of each backup, and then the files of the one that is shown.
    sights: Sights,
    seen: Seen,
    reading: Task<()>,
}

/// The files of a backup.
fn files(backup: &Path) -> Vec<File> {
    let Some(manifest) = manifest(backup) else {
        let names = std::fs::read_dir(backup).into_iter().flatten().flatten();
        let names = names.filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file())).filter_map(|entry| entry.file_name().into_string().ok());
        let mut names: Vec<_> = names.filter(|name| name != MANIFEST_NAME).collect();
        names.sort();
        return names.into_iter().map(|name| File { copy: backup.join(&name), title: name, was: Was::Unknown, size: None }).collect();
    };
    let file = |entry: lettera_project::backup::ManifestFile| {
        let name = entry.name.filter(|name| name != MANIFEST_NAME)?;
        // It is a name, not a way to another folder.
        if Path::new(&name).components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
            return None;
        }
        let was = match entry.original_path.filter(|path| !path.is_empty()) {
            _ if entry.is_scratch == Some(true) => Was::Loose,
            Some(path) => Was::At(path),
            None => Was::Unknown,
        };
        let title = match was {
            Was::Loose => name.strip_prefix("scratch_").unwrap_or(&name).trim_end_matches(".md").to_owned(),
            _ => name.clone(),
        };
        Some(File { title, copy: backup.join(&name), was, size: entry.size.map(|size| size as u64) })
    };
    manifest.files.into_iter().filter_map(file).collect()
}

/// The backups of a folder that have something, from the newest.
fn backups(folder: &Path) -> Vec<Backup> {
    let mut names: Vec<_> = folders(folder).into_iter().filter_map(|name| Some((parse_snapshot_name(&name)?, name))).collect();
    names.sort_by(|a, b| b.1.cmp(&a.1));
    let backups = names.into_iter().map(|(date, name)| Backup { date, files: files(&folder.join(name)) });
    backups.filter(|backup| !backup.files.is_empty()).collect()
}

impl BackupList {
    /// `scroll` is what it is in.
    pub fn new(scroll: ScrollHandle, cx: &mut App) -> Self {
        Self { backups: None, is_open: false, shown: None, sights: Sights::new(scroll), seen: Seen::new(ScrollHandle::new(), cx), reading: Task::ready(()) }
    }

    /// Shows them, or hides them.
    pub fn open(&mut self, is_open: bool, cx: &mut Context<Self>) {
        self.is_open = is_open;
        cx.notify();
        if !is_open {
            return;
        }
        let folder = PathBuf::from(&cx.global::<Environment>().settings.backup_folder).join("backup");
        let read = cx.background_spawn(async move { backups(&folder) });
        self.reading = cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                this.shown = this.shown.filter(|at| *at < read.len());
                this.backups = Some(read);
                cx.notify();
            })
            .ok();
        });
    }

    /// Takes back a file, in the window of the documents.
    fn take(&self, (backup, file): (usize, usize), window: &mut Window, cx: &mut Context<Self>) {
        let Some(backup) = self.backups.as_ref().and_then(|backups| backups.get(backup)) else { return };
        let Some(file) = backup.files.get(file).cloned() else { return };
        if file.was == Was::Unknown {
            return cx.reveal_path(&file.copy);
        }
        let (date, asks) = (cx.global::<Environment>().texts.date(&backup.date), window.window_handle());
        // It asks here, and this window is busy now.
        cx.defer(move |cx| {
            if let Some(window) = crate::front(cx) {
                window.update(cx, |this, window, cx| this.restore_file(file, &date, asks, window, cx)).ok();
            }
        });
    }

    fn file(&self, at: (usize, usize), file: &File, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let texts = &cx.global::<Environment>().texts;
        let (name, picture) = match file.was {
            Was::At(_) => (texts.get("settings.saving.restore"), Some("rotate-ccw")),
            Was::Loose => (texts.get("settings.saving.open"), None),
            Was::Unknown => (texts.get(reveal_name()), Some("folder-open")),
        };
        let label: SharedString = format!("{name}: {}", file.title).into();
        let (primary, quiet) = (color(colors.primary), color(colors.muted_foreground));
        let button = if file.was == Was::Unknown {
            action(("backup-file", at.1), label, Tone::Ghost, Size::Icon, colors).children(picture.map(|name| action_icon(name, 10., Tone::Ghost, colors)))
        } else {
            bare(("backup-file", at.1), label, colors)
                .tab_index(0)
                .flex_none()
                .h(px(24.))
                .px_1p5()
                .gap_1()
                .rounded_sm()
                .text_color(primary)
                .hover(move |s| s.bg(primary.opacity(0.1)))
                .children(picture.map(|name| sized(name, 10., primary)))
                .child(name)
        };
        let button = button.debug_selector(|| format!("backup-file-{}", at.1)).on_click(cx.listener(move |this, _, window, cx| this.take(at, window, cx)));
        let sign = if file.was == Was::Loose { "✎ " } else { "" };
        div()
            .id(("backup-row", at.1))
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .sized_as(SMALL)
            .text_color(quiet)
            .child(div().min_w_0().truncate().child(format!("{sign}{}", file.title)))
            .child(button)
    }

    fn backup(&self, at: usize, backup: &Backup, colors: &Palette, window: &Window, cx: &Context<Self>) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let (date, is_shown) = (texts.date(&backup.date), self.shown == Some(at));
        let count = texts.with("settings.saving.snapshotFiles", "count", &texts.number(backup.files.len()));
        let strong = color(colors.foreground);
        let head = bare(("backup", at), format!("{date}, {count}").into(), colors)
            .debug_selector(|| format!("backup-{at}"))
            .tab_index(0)
            .aria_expanded(is_shown)
            .w_full()
            .justify_between()
            .px_3()
            .py_2()
            .hover(move |s| s.bg(strong.opacity(0.05)))
            .child(div().sized_as((12., 16.)).text_color(strong).child(date))
            .child(div().sized_as(SMALL).text_color(color(colors.muted_foreground)).child(count))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.shown = (this.shown != Some(at)).then_some(at);
                cx.notify();
            }));
        let files = is_shown.then(|| {
            let files = self.seen.list(backup.files.len(), (24., 4.), window, cx, |ix| self.file((at, ix), &backup.files[ix], colors, cx).into_any_element());
            div().px_3().pb_2().child(files)
        });
        div().when(at > 0, |row| row.border_t_1().border_color(color(colors.border))).child(head).children(files)
    }
}

impl Render for BackupList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        self.sights.prepare(1, window, cx);
        let texts = &cx.global::<Environment>().texts;
        let name = texts.get("settings.saving.browseBackups");
        let button = action("settings.saving.browseBackups", name.clone(), Tone::Outline, Size::Medium, &colors)
            .debug_selector(|| "settings.saving.browseBackups".into())
            .aria_expanded(self.is_open)
            .child(action_icon("history", 12., Tone::Outline, &colors))
            .child(name)
            .child(action_icon(if self.is_open { "chevron-down" } else { "chevron-right" }, 12., Tone::Outline, &colors))
            .on_click(cx.listener(|this, _, _, cx| this.open(!this.is_open, cx)));
        let says = |key: &str| {
            let text = texts.get(key);
            let says = div().id("backups-none").role(Role::Status).spoken().aria_label(text.clone()).px_3().py_2().sized_as(SMALL);
            says.text_color(color(colors.muted_foreground)).child(text).into_any_element()
        };
        let list = self.is_open.then(|| {
            let rows = match &self.backups {
                None => vec![says("common.loading")],
                Some(backups) if backups.is_empty() => vec![says("settings.saving.noSnapshots")],
                Some(backups) => backups.iter().enumerate().map(|(at, backup)| self.backup(at, backup, &colors, window, cx).into_any_element()).collect(),
            };
            let list = div().id("backups").max_h(px(256.)).overflow_y_scroll().rounded_lg().border_1();
            self.sights.around(0, list.border_color(color(colors.border)).children(rows).scrolled_by("bar", self.seen.scroll()))
        });
        div().flex().flex_col().gap_2().child(div().flex().child(button)).children(list)
    }
}
