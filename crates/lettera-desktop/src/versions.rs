//! The versions of the documents of the vault, in the same folder as today's app, and the panel to
//! look at them and to take one back.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, FontWeight, Global, KeyDownEvent, Role, ScrollStrategy, SharedString,
    Task, UniformListScrollHandle, Window, div, prelude::*, px, rgba, uniform_list,
};
use jiff::Zoned;
use lettera_project::date::DateTime;
use lettera_project::history::{
    CHANGE_THRESHOLD_CHARS, IDLE_BEFORE_VERSION_MS, changed_chars, history_dir, parse_version_name, version_name,
    versions_to_purge,
};
use lettera_workspace::vault;

use crate::backup::IGNORE_CASE;
use crate::document::Document;
use crate::look::{self, color};
use crate::palette::Dismiss;
use crate::ui::button;
use crate::{Environment, time};

#[derive(Default)]
struct Kept {
    /// The text of the last version, by the folder of the versions of the document.
    last: HashMap<PathBuf, String>,
    /// The versions that wait for the writer to pause.
    waiting: HashMap<PathBuf, Task<()>>,
}

impl Global for Kept {}

/// Where the versions of a file are; `None` if it has none, out of the vault or with no history.
fn folder_of(file: &str, cx: &App) -> Option<PathBuf> {
    let settings = &cx.global::<Environment>().settings;
    let vault = settings.version_history.then_some(settings.vault_folder.as_str())?;
    let key = vault::key(vault, file, IGNORE_CASE)?;
    vault::path_of(vault, &history_dir(&key)?).map(PathBuf::from)
}

/// Keeps a version of a file that was just saved, now if it changed a lot, or after a pause.
pub fn record(file: &str, document: &Document, cx: &mut App) {
    let Some(folder) = folder_of(file, cx) else { return };
    let Ok(text) = document.to_text() else { return };
    let kept = cx.default_global::<Kept>();
    // The old wait was for a text that is not there any more.
    kept.waiting.remove(&folder);
    let last = kept.last.entry(folder.clone()).or_insert_with(|| {
        list(&folder).first().and_then(|(_, path)| std::fs::read_to_string(path).ok()).unwrap_or_default()
    });
    let distance = changed_chars(last, &text);
    if distance == 0 {
        return;
    }
    let wait = if distance >= CHANGE_THRESHOLD_CHARS { 0 } else { IDLE_BEFORE_VERSION_MS.unsigned_abs() };
    let task = cx.spawn({
        let folder = folder.clone();
        async move |cx| {
            cx.background_executor().timer(Duration::from_millis(wait)).await;
            let written = cx.background_spawn({
                let (folder, text) = (folder.clone(), text.clone());
                async move { write(&folder, &text) }
            });
            match written.await {
                Ok(()) => cx.update(|cx| {
                    cx.default_global::<Kept>().last.insert(folder, text);
                }),
                Err(error) => eprintln!("a version was not kept: {error}"),
            }
        }
    });
    cx.default_global::<Kept>().waiting.insert(folder, task);
}

/// Writes a version, and takes away those that are too many.
fn write(folder: &Path, text: &str) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let mut at = Zoned::now();
    let mut path = folder.join(version_name(&time::local(&at)));
    // Two in one second are two.
    while path.exists() {
        at = at.checked_add(jiff::SignedDuration::from_secs(1)).map_err(|error| error.to_string())?;
        path = folder.join(version_name(&time::local(&at)));
    }
    lettera_disk::atomic_write(&path, text.as_bytes())?;
    let names: Vec<String> = list(folder).into_iter().filter_map(|(_, path)| Some(path.file_name()?.to_str()?.to_owned())).collect();
    for old in versions_to_purge(&names, time::now_ms(), time::epoch) {
        std::fs::remove_file(folder.join(old)).ok();
    }
    Ok(())
}

/// The versions in a folder, from the newest.
fn list(folder: &Path) -> Vec<(DateTime, PathBuf)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten();
    let mut versions: Vec<_> = files
        .filter(|file| file.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|file| Some((parse_version_name(file.file_name().to_str()?)?, file.path())))
        .collect();
    versions.sort_by(|a, b| b.1.cmp(&a.1));
    versions
}

/// The first lines that only one of two texts has: those of `past`, and those of `now`.
fn compare(past: &str, now: &str) -> (Vec<SharedString>, Vec<SharedString>) {
    let lines = |text: &str| text.lines().map(|line| line.trim().to_owned()).filter(|line| !line.is_empty()).collect::<Vec<_>>();
    let (past, now) = (lines(past), lines(now));
    let only = |these: &[String], others: &[String]| {
        let others: HashSet<_> = others.iter().collect();
        these.iter().filter(|line| !others.contains(line)).take(12).map(|line| line.clone().into()).collect()
    };
    (only(&past, &now), only(&now, &past))
}

/// Puts the text of now among the versions, and gives that of the version to take back.
pub async fn take_back(version: PathBuf, now: String) -> Result<String, String> {
    let text = std::fs::read_to_string(&version).map_err(|error| error.to_string())?;
    if let Some(folder) = version.parent() {
        write(folder, &now)?;
    }
    Ok(text)
}

/// What the user did in the panel.
pub enum Chosen {
    Nothing,
    /// The file of a version, and its date.
    Version(PathBuf, SharedString),
}

pub struct VersionsPanel {
    versions: Vec<(DateTime, PathBuf)>,
    /// Why there is none, if there is none.
    empty: &'static str,
    /// The text of the document.
    now: String,
    selected: usize,
    /// The lines that are only in the chosen version, and only in the document.
    changes: (Vec<SharedString>, Vec<SharedString>),
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<Chosen> for VersionsPanel {}

impl Focusable for VersionsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl VersionsPanel {
    pub fn new(file: Option<&str>, document: Option<&Document>, cx: &mut App) -> gpui::Entity<Self> {
        let settings = &cx.global::<Environment>().settings;
        let empty = if !settings.version_history && !settings.vault_folder.is_empty() {
            "versions.disabled"
        } else if file.is_some_and(|file| folder_of(file, cx).is_some()) {
            "versions.empty"
        } else {
            "versions.needsVault"
        };
        let versions = file.and_then(|file| folder_of(file, cx)).map(|folder| list(&folder)).unwrap_or_default();
        let now = document.and_then(|document| document.to_text().ok()).unwrap_or_default();
        cx.new(|cx| {
            let mut this = Self {
                versions,
                empty,
                now,
                selected: 0,
                changes: Default::default(),
                focus: cx.focus_handle(),
                scroll: UniformListScrollHandle::new(),
            };
            this.select(0, cx);
            this
        })
    }

    fn select(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some((_, path)) = self.versions.get(at) else { return };
        self.selected = at;
        self.changes = std::fs::read_to_string(path).map(|past| compare(&past, &self.now)).unwrap_or_default();
        self.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn choose(&self, cx: &mut Context<Self>) {
        if let Some((at, path)) = self.versions.get(self.selected) {
            let date = cx.global::<Environment>().texts.date(at);
            cx.emit(Chosen::Version(path.clone(), date));
        }
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let last = self.versions.len().saturating_sub(1);
        match event.keystroke.key.as_str() {
            "down" => self.select((self.selected + 1).min(last), cx),
            "up" => self.select(self.selected.saturating_sub(1), cx),
            "home" => self.select(0, cx),
            "end" => self.select(last, cx),
            "enter" => self.choose(cx),
            // The keys stay here.
            "tab" => {}
            _ => return,
        }
        cx.stop_propagation();
    }

    #[cfg(test)]
    pub fn shown(&self) -> (usize, Vec<SharedString>, Vec<SharedString>) {
        (self.versions.len(), self.changes.0.clone(), self.changes.1.clone())
    }
}

impl Render for VersionsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let texts = &cx.global::<Environment>().texts;
        let (title, restore) = (texts.get("versions.title"), texts.get("versions.restore"));
        let quiet = color(colors.muted_foreground);
        let body = if self.versions.is_empty() {
            let message = texts.get(self.empty);
            div().id("versions-none").role(Role::Status).aria_label(message.clone()).p_6().text_color(quiet).child(message)
        } else {
            let count = self.versions.len();
            let list = uniform_list(
                "versions-list",
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    let row = |at: usize| {
                        let date = cx.global::<Environment>().texts.date(&this.versions[at].0);
                        let selected = at == this.selected;
                        button(("version", at), date.clone(), &colors)
                            .role(Role::ListBoxOption)
                            .aria_selected(selected)
                            .aria_position_in_set(at + 1)
                            .aria_size_of_set(count)
                            .tab_stop(false)
                            .w_full()
                            .h(px(28.))
                            .justify_start()
                            .when(selected, |row| {
                                row.aria_active_descendant()
                                    .bg(color(colors.primary.with_alpha(0.12)))
                                    .text_color(color(colors.primary))
                            })
                            .child(date)
                            .on_click(cx.listener(move |this, _, _, cx| this.select(at, cx)))
                    };
                    range.map(row).collect::<Vec<_>>()
                }),
            );
            let (gone, new) = &self.changes;
            let line = |sign: &str, text: &SharedString| div().child(format!("{sign} {text}"));
            let same = (gone.is_empty() && new.is_empty()).then(|| texts.get("versions.identical"));
            let spoken = gone.iter().map(|line| format!("− {line}")).chain(new.iter().map(|line| format!("+ {line}")));
            let spoken = same.clone().unwrap_or_else(|| spoken.collect::<Vec<_>>().join("\n").into());
            div()
                .id("versions-body")
                .flex()
                .h(px(340.))
                .child(
                    div()
                        .id("versions-dates")
                        .role(Role::ListBox)
                        .aria_label(title.clone())
                        .track_focus(&self.focus)
                        .on_key_down(cx.listener(|this, event, _, cx| this.key(event, cx)))
                        .w(px(190.))
                        .p_2()
                        .border_r_1()
                        .border_color(color(colors.border))
                        .child(list.track_scroll(&self.scroll).size_full()),
                )
                .child(
                    div()
                        .id("versions-changes")
                        .role(Role::Status)
                        .aria_label(spoken)
                        .flex_1()
                        .min_w_0()
                        .overflow_y_scroll()
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .text_size(px(12.))
                        .children(same.map(|text| div().text_color(quiet).child(text)))
                        .children(gone.iter().map(|text| line("−", text)))
                        .children(new.iter().map(|text| line("+", text).text_color(color(colors.primary)))),
                )
        };
        let foot = (!self.versions.is_empty()).then(|| {
            let action = button("versions-restore", restore.clone(), &colors)
                .debug_selector(|| "versions-restore".to_owned())
                .border_1()
                .border_color(color(colors.border))
                .child(restore)
                .on_click(cx.listener(|this, _, _, cx| this.choose(cx)));
            div().flex().justify_end().px_4().py_2().border_t_1().border_color(color(colors.border)).child(action)
        });
        div()
            .key_context("Overlay")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Chosen::Nothing)))
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000033))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Chosen::Nothing)))
            .child(
                div()
                    .id("versions")
                    .role(Role::Dialog)
                    .aria_label(title.clone())
                    // With no version there is nothing else for the keys.
                    .when(self.versions.is_empty(), |panel| panel.track_focus(&self.focus))
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .w(px(640.))
                    .max_w(gpui::relative(0.96))
                    .overflow_hidden()
                    .rounded_xl()
                    .shadow_xl()
                    .bg(color(colors.background))
                    .border_1()
                    .border_color(color(colors.border))
                    .child(
                        div().px_4().py_2p5().border_b_1().border_color(color(colors.border)).font_weight(FontWeight::MEDIUM).child(title),
                    )
                    .child(body)
                    .children(foot),
            )
    }
}
