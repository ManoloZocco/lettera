//! The versions of the documents of the vault, in the same folder as today's app, and the panel of
//! the sidebar to look at them and to take one back.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gpui::{AnyElement, App, Context, Global, Role, SharedString, Subscription, Task, Window, div, prelude::*, px};
use jiff::Zoned;
use lettera_project::date::DateTime;
use lettera_project::history::{
    CHANGE_THRESHOLD_CHARS, IDLE_BEFORE_VERSION_MS, changed_chars, history_dir, parse_version_name, version_name,
    versions_to_purge,
};
use lettera_theme::Palette;
use lettera_workspace::panes::TabId;
use lettera_workspace::vault;

use crate::scrollbar::Scrolls as _;
use crate::notices::Mood;
use crate::ui::Spoken as _;
use crate::backup::IGNORE_CASE;
use crate::document::Document;
use crate::look::color;
use crate::side::Panel;
use crate::ui::{SCROLL_BAR, caption, ghost_button, nothing, small_icon_button};
use crate::window::LetteraWindow;
use crate::{Environment, time};

#[derive(Default)]
struct Kept {
    /// The text of the last version, by the folder of the versions of the document.
    last: HashMap<PathBuf, Arc<str>>,
    /// The versions that wait for the writer to pause.
    waiting: HashMap<PathBuf, Task<()>>,
}

impl Global for Kept {}

/// Where the versions of a file are; `None` if it has none, out of the vault or with no history.
pub(crate) fn folder_of(file: &str, cx: &App) -> Option<PathBuf> {
    let settings = &cx.global::<Environment>().settings;
    let vault = settings.version_history.then_some(settings.vault_folder.as_str())?;
    let key = vault::key(vault, file, IGNORE_CASE)?;
    vault::path_of(vault, &history_dir(&key)?).map(PathBuf::from)
}

/// Keeps a version of a file that was just saved, now if it changed a lot, or after a pause. The text
/// is made and compared out of the way of who is typing.
pub fn record(file: &str, document: &Document, cx: &mut App) {
    let Some(folder) = folder_of(file, cx) else { return };
    let kept = cx.default_global::<Kept>();
    let (last, document) = (kept.last.get(&folder).cloned(), document.clone());
    let task = cx.spawn({
        let folder = folder.clone();
        async move |cx| {
            let compared = cx.background_spawn({
                let folder = folder.clone();
                async move {
                    let text: Arc<str> = document.to_text().ok()?.into();
                    let last = last.unwrap_or_else(|| {
                        let last = list(&folder).first().and_then(|(_, path)| std::fs::read_to_string(path).ok());
                        last.unwrap_or_default().into()
                    });
                    let distance = changed_chars(&last, &text);
                    Some((last, text, distance))
                }
            });
            let Some((last, text, distance)) = compared.await else { return };
            cx.update(|cx| cx.default_global::<Kept>().last.insert(folder.clone(), last));
            if distance == 0 {
                return;
            }
            let wait = if distance >= CHANGE_THRESHOLD_CHARS { 0 } else { IDLE_BEFORE_VERSION_MS.unsigned_abs() };
            cx.background_executor().timer(Duration::from_millis(wait)).await;
            let written = cx.background_spawn({
                let (folder, text) = (folder.clone(), text.clone());
                async move { write(&folder, &text) }
            });
            match written.await {
                Ok(()) => cx.update(|cx| {
                    cx.default_global::<Kept>().last.insert(folder, text);
                }),
                Err(error) => crate::report::complain!("a version was not kept: {error}"),
            }
        }
    });
    // The old wait was for a text that is not there any more.
    cx.default_global::<Kept>().waiting.insert(folder, task);
}

/// Writes a version, and takes away those that are too many.
pub(crate) fn write(folder: &Path, text: &str) -> Result<(), String> {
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

/// The versions in the sidebar.
#[derive(Default)]
pub struct Versions {
    /// The document they are of; `None` if they have to be read again.
    of: Option<String>,
    /// From the newest.
    all: Vec<(DateTime, PathBuf)>,
    /// The one that is open, with the lines that only it has, and those that only the document has.
    open: Option<(PathBuf, Changes)>,
}

type Changes = (Vec<SharedString>, Vec<SharedString>);

impl Versions {
    pub(crate) fn read_again(&mut self) {
        self.of = None;
    }

    #[cfg(test)]
    pub fn shown(&self) -> (usize, Vec<SharedString>, Vec<SharedString>) {
        let (gone, new) = self.open.as_ref().map(|(_, changes)| changes.clone()).unwrap_or_default();
        (self.all.len(), gone, new)
    }
}

/// When a version is written, the panel has one more.
pub fn follow(cx: &mut Context<LetteraWindow>) -> Subscription {
    cx.observe_global::<Kept>(|this, cx| {
        this.versions.read_again();
        cx.notify();
    })
}

impl LetteraWindow {
    /// The file of the active document, and the tab where it is written.
    fn versions_of(&self) -> Option<(TabId, String)> {
        let tab = self.panes.active()?;
        Some((self.written_in(tab.id()), tab.path.clone()?))
    }

    /// If the active document can have versions.
    pub(crate) fn has_versions(&self, cx: &App) -> bool {
        self.versions_of().is_some_and(|(_, file)| folder_of(&file, cx).is_some())
    }

    /// Opens the versions of the active document.
    pub fn show_versions(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.versions.read_again();
        self.open_panel(Panel::Versions, cx);
    }

    fn read_versions(&mut self, cx: &mut Context<Self>) {
        let file = self.versions_of().map(|(_, file)| file).unwrap_or_default();
        if self.versions.of.as_ref() == Some(&file) {
            return;
        }
        let all = folder_of(&file, cx).map(|folder| list(&folder)).unwrap_or_default();
        let is_there = |path: &PathBuf| all.iter().any(|(_, version)| version == path);
        let open = self.versions.open.take().filter(|(path, _)| is_there(path));
        self.versions = Versions { of: Some(file), all, open };
    }

    fn open_version(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        cx.notify();
        if self.versions.open.take_if(|(open, _)| *open == path).is_some() {
            return;
        }
        let Some((id, _)) = self.versions_of() else { return };
        let now = self.panes.tab(id).and_then(|tab| tab.content.to_text().ok()).unwrap_or_default();
        match std::fs::read_to_string(&path) {
            Ok(past) => self.versions.open = Some((path, compare(&past, &now))),
            Err(error) => {
                let text = self.texts(cx).get("versions.readFailed");
                self.notify(Mood::Bad, "versions", text, Some(error.to_string().into()), None, cx);
            }
        }
    }

    pub(crate) fn versions_panel(&mut self, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        self.read_versions(cx);
        let texts = self.texts(cx);
        if self.versions.all.is_empty() {
            let settings = &cx.global::<Environment>().settings;
            let text = match () {
                _ if !settings.version_history && !settings.vault_folder.is_empty() => "versions.disabled",
                _ if self.has_versions(cx) => "versions.empty",
                _ => "versions.needsVault",
            };
            return nothing("versions-none", Some("history"), texts.get(text), colors).flex_1().into_any_element();
        }
        let (restore, same) = (texts.get("versions.restore"), texts.get("versions.identical"));
        let quiet = color(colors.muted_foreground);
        let changes = |(gone, new): &Changes| {
            let line = |sign: &str, text: &SharedString| div().line_clamp(2).text_ellipsis().child(format!("{sign} {text}"));
            let is_same = gone.is_empty() && new.is_empty();
            let spoken = gone.iter().map(|line| format!("− {line}")).chain(new.iter().map(|line| format!("+ {line}")));
            let spoken = if is_same { same.clone() } else { spoken.collect::<Vec<_>>().join("\n").into() };
            div()
                .id("versions-changes")
                .role(Role::Status)
                .spoken()
                .aria_label(spoken)
                .mx_2()
                .mt_1()
                .mb_2()
                .p_2()
                .flex()
                .flex_col()
                .gap_1()
                .rounded_lg()
                .border_1()
                .border_color(color(colors.border).opacity(0.6))
                .text_size(px(11.))
                .line_height(px(16.5))
                .when(is_same, |all| all.child(div().text_color(quiet).child(same.clone())))
                .children(gone.iter().map(|text| line("−", text).text_color(color(colors.destructive))))
                .children(new.iter().map(|text| line("+", text).text_color(color(colors.success))))
        };
        let rows = self.versions.all.iter().enumerate().map(|(ix, (at, path))| {
            let (name, date) = (texts.moment(at), texts.date(at));
            let open = self.versions.open.as_ref().filter(|(open, _)| open == path);
            let (shown, back) = (path.clone(), path.clone());
            let row = div()
                .flex()
                .items_center()
                .gap_1()
                .child(
                    ghost_button(("version", ix), date.clone(), colors)
                        .debug_selector(|| format!("version-{ix}"))
                        .aria_expanded(open.is_some())
                        .flex_1()
                        .h(px(28.))
                        .px_2()
                        .text_size(px(12.))
                        .child(name)
                        .on_click(cx.listener(move |this, _, _, cx| this.open_version(shown.clone(), cx))),
                )
                .child(
                    small_icon_button(("version-restore", ix), ("rotate-ccw", 12.), restore.clone(), colors)
                        .debug_selector(|| format!("version-restore-{ix}"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            if let Some((id, _)) = this.versions_of() {
                                this.give_keys(window, cx);
                                this.take_back(id, back.clone(), &date, window, cx);
                            }
                        })),
                );
            div().child(row).children(open.map(|(_, found)| changes(found)))
        });
        let rows: Vec<_> = rows.collect();
        div()
            .id("versions")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pl_2()
            .pr(px(SCROLL_BAR + 8.))
            .pb_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(caption(texts.get("versions.title"), colors).px_1().pt_1().pb_1())
            .children(rows)
            .scrolled("bar")
            .hides()
            .into_any_element()
    }
}
