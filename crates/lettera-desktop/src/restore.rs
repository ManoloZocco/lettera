//! The panel to look in the backups, and to take a file back.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Role, ScrollStrategy, SharedString,
    UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};
use lettera_project::backup::{MANIFEST_NAME, parse_snapshot_name};
use lettera_project::date::DateTime;

use crate::ui::Spoken as _;
use crate::Environment;
use crate::backup::{folders, manifest};
use crate::look::{self, color};
use crate::ui::{Keys, PANEL_WIDTH, button, choice, dialog};

/// A file that is in a backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct File {
    pub title: String,
    pub copy: PathBuf,
    /// Where it was; `None` for a document that had no file.
    pub original: Option<String>,
    pub size: Option<u64>,
}

/// What the user did in the panel.
pub enum Chosen {
    Nothing,
    /// A file, and the date of its backup.
    File(File, SharedString),
}

pub struct BackupsPanel {
    folder: PathBuf,
    /// From the newest, with the names of their folders.
    backups: Vec<(DateTime, String)>,
    /// The files of the chosen one.
    files: Rc<Vec<File>>,
    /// The backup and the file that are chosen.
    at: (usize, usize),
    /// If the keys are for the files.
    in_files: bool,
    focus: (FocusHandle, FocusHandle),
    scroll: (UniformListScrollHandle, UniformListScrollHandle),
}

impl EventEmitter<Chosen> for BackupsPanel {}

impl Focusable for BackupsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.in_files { self.focus.1.clone() } else { self.focus.0.clone() }
    }
}

/// The files of a backup that can go back to their place. The oldest ones do not say where that was, and
/// have none.
fn files(backup: &Path) -> Vec<File> {
    let entries = manifest(backup).map(|manifest| manifest.files).unwrap_or_default();
    let file = |entry: lettera_project::backup::ManifestFile| {
        let name = entry.name.filter(|name| name != MANIFEST_NAME)?;
        // It is a name, not a way to another folder.
        if Path::new(&name).components().any(|part| !matches!(part, std::path::Component::Normal(_))) {
            return None;
        }
        let loose = entry.is_scratch == Some(true);
        let original = entry.original_path.filter(|path| !loose && !path.is_empty());
        let title = match loose {
            true => name.strip_prefix("scratch_").unwrap_or(&name).trim_end_matches(".md").to_owned(),
            false => name.clone(),
        };
        (loose || original.is_some()).then(|| File { title, copy: backup.join(&name), original, size: entry.size.map(|size| size as u64) })
    };
    entries.into_iter().filter_map(file).collect()
}

impl BackupsPanel {
    pub fn new(cx: &mut App) -> Entity<Self> {
        let folder = PathBuf::from(&cx.global::<Environment>().settings.backup_folder).join("backup");
        let mut backups: Vec<_> = folders(&folder).into_iter().filter_map(|name| Some((parse_snapshot_name(&name)?, name))).collect();
        backups.sort_by(|a, b| b.1.cmp(&a.1));
        cx.new(|cx| {
            let mut this = Self {
                folder,
                backups,
                files: Rc::default(),
                at: (0, 0),
                in_files: false,
                focus: (cx.focus_handle(), cx.focus_handle()),
                scroll: Default::default(),
            };
            this.select(0, cx);
            this
        })
    }

    fn select(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some((_, name)) = self.backups.get(at) else { return };
        self.files = Rc::new(files(&self.folder.join(name)));
        (self.at, self.in_files) = ((at, 0), false);
        self.scroll.0.scroll_to_item(at, ScrollStrategy::Nearest);
        self.scroll.1.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    fn select_file(&mut self, at: usize, cx: &mut Context<Self>) {
        self.in_files = true;
        self.at.1 = at;
        self.scroll.1.scroll_to_item(at, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn choose(&self, cx: &mut Context<Self>) {
        if let (Some((at, _)), Some(file)) = (self.backups.get(self.at.0), self.files.get(self.at.1)) {
            let date = cx.global::<Environment>().texts.date(at);
            cx.emit(Chosen::File(file.clone(), date));
        }
    }

    fn other_list(&mut self, _next: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.in_files = !self.in_files;
        window.focus(&self.focus_handle(cx), cx);
    }

    /// A key for the list of the backups, or for the one of the files.
    fn key(&mut self, in_files: bool, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (at, count) = if in_files { (self.at.1, self.files.len()) } else { (self.at.0, self.backups.len()) };
        let last = count.saturating_sub(1);
        let to = match event.keystroke.key.as_str() {
            "down" => (at + 1).min(last),
            "up" => at.saturating_sub(1),
            "home" => 0,
            "end" => last,
            "enter" if in_files => {
                self.choose(cx);
                return cx.stop_propagation();
            }
            "enter" | "left" | "right" => {
                self.other_list(true, window, cx);
                return cx.stop_propagation();
            }
            _ => return,
        };
        if in_files {
            self.select_file(to, cx);
        } else {
            self.select(to, cx);
        }
        cx.stop_propagation();
    }
}

impl Render for BackupsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let border = color(colors.border);
        let texts = &cx.global::<Environment>().texts;
        let title: SharedString = texts.get("settings.saving.browseBackups").trim_end_matches('…').to_owned().into();
        let (restore, open) = (texts.get("settings.saving.restore"), texts.get("settings.saving.open"));
        let count = texts.with("settings.saving.snapshotFiles", "count", &texts.number(self.files.len()));
        let keys: Keys<Self> = (|cx| cx.emit(Chosen::Nothing), Self::other_list);
        if self.backups.is_empty() {
            let message = texts.get("settings.saving.noSnapshots");
            let quiet = color(colors.muted_foreground);
            let body = div().id("backups-none").role(Role::Status).spoken().aria_label(message.clone()).p_6().text_color(quiet).child(message);
            return dialog(("backups", title, PANEL_WIDTH), Some(&self.focus.0), keys, &colors, vec![body.into_any_element()], cx).into_any_element();
        }
        let dates = uniform_list(
            "backups-list",
            self.backups.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let row = |at: usize| {
                    let date = cx.global::<Environment>().texts.date(&this.backups[at].0);
                    choice("backup", at, this.backups.len(), at == this.at.0, date.clone(), &colors)
                        .child(date)
                        .on_click(cx.listener(move |this, _, _, cx| this.select(at, cx)))
                };
                range.map(row).collect::<Vec<_>>()
            }),
        );
        let files = uniform_list(
            "backup-files",
            self.files.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let count = this.files.len();
                let row = |at: usize| {
                    let file = &this.files[at];
                    let loose = file.original.is_none().then(|| cx.global::<Environment>().texts.get("settings.saving.scratchLabel"));
                    let label = loose.map_or_else(|| file.title.clone(), |loose| format!("{} ({loose})", file.title));
                    choice("backup-file", at, count, at == this.at.1, label.clone().into(), &colors)
                        .child(div().min_w_0().truncate().child(label))
                        .on_click(cx.listener(move |this, _, _, cx| this.select_file(at, cx)))
                };
                range.filter(|at| *at < count).map(row).collect::<Vec<_>>()
            }),
        );
        let list = |id: &'static str, label: SharedString, focus: &FocusHandle, in_files: bool, rows: AnyElement, cx: &mut Context<Self>| {
            div()
                .id(id)
                .role(Role::ListBox)
                .aria_label(label)
                .track_focus(focus)
                .on_key_down(cx.listener(move |this, event, window, cx| this.key(in_files, event, window, cx)))
                .h_full()
                .p_2()
                .child(rows)
        };
        let dates = dates.track_scroll(&self.scroll.0).size_full().into_any_element();
        let files = files.track_scroll(&self.scroll.1).size_full().into_any_element();
        let body = div()
            .flex()
            .h(px(340.))
            .child(list("backups-dates", title.clone(), &self.focus.0, false, dates, cx).w(px(190.)).border_r_1().border_color(border))
            .child(list("backups-files", count, &self.focus.1, true, files, cx).flex_1().min_w_0());
        let foot = self.files.get(self.at.1).map(|file| {
            let name = if file.original.is_some() { restore } else { open };
            let label = format!("{name}: {}", file.title).into();
            let action = button("backup-restore", label, &colors)
                .debug_selector(|| "backup-restore".to_owned())
                .border_1()
                .border_color(border)
                .child(name)
                .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
            div().flex().justify_end().px_4().py_2().border_t_1().border_color(border).child(action).into_any_element()
        });
        let content = [Some(body.into_any_element()), foot].into_iter().flatten().collect();
        dialog(("backups", title, PANEL_WIDTH), None, keys, &colors, content, cx).into_any_element()
    }
}
