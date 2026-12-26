//! The files of the folder in the sidebar: to open them, and to make, name, move and throw them away.

use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, Context, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, Modifiers, MouseButton,
    MouseDownEvent, PathPromptOptions, Pixels, Point, PromptButton, PromptLevel, Role, ScrollStrategy, SharedString, Subscription,
    UniformListScrollHandle, Window, div, point, prelude::*, px, uniform_list,
};
use lettera_disk::{FileEntry, NO_TRASH, free_name, read_folder};
use lettera_editor::{EditorEvent, EditorView};
use lettera_theme::Palette;
use lettera_workspace::files::{new_in_tree, renamed_in_tree};
use lettera_workspace::paths::{self, file_name, folder};

use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::manuscript;
use crate::menus::RenameTab;
use crate::notices::Remedy;
use crate::palette::{Dismiss, field_style};
use crate::popup::{Done, Item, Popup};
use crate::ui::button;
use crate::window::LetteraWindow;
use crate::{Environment, recent, sync};

/// How deep the folder is read at once: what is deeper, when it opens.
const LEVELS: usize = 3;
/// How many of the last files are in the sidebar.
const RECENT: usize = 6;
const ROW: f32 = 26.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    NameBack,
    Newest,
    Oldest,
}

/// What the menu of a file does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    NewFile,
    NewFolder,
    Duplicate,
    Reveal,
    Pin,
    /// All the chosen files.
    PinChosen,
    Move,
    Rename,
    Trash,
    /// All the chosen files.
    TrashChosen,
    Sort(Sort),
}

/// What gets a name in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Naming {
    /// A file, or a folder.
    Old { path: String, is_folder: bool },
    New { inside: String, is_folder: bool },
}

/// The tree, besides its files.
pub struct Tree {
    sort: Sort,
    filter: Option<(Entity<EditorView>, Subscription)>,
    /// What is in the filter, in lowercase.
    wanted: String,
    /// The files that pass the filter.
    shown: Rc<Vec<FileEntry>>,
    /// The row that the keys are at.
    at: Option<String>,
    /// The files that the user chose together, and the row where that began.
    chosen: HashSet<String>,
    anchor: Option<String>,
    /// If the open folder is a project.
    is_project: bool,
    pub(crate) focus: FocusHandle,
    scroll: UniformListScrollHandle,
    naming: Option<(Naming, Entity<EditorView>, [Subscription; 2])>,
    pub(crate) menu: Option<(Entity<Popup<Act>>, Subscription)>,
}

impl Tree {
    pub fn new(cx: &mut App) -> Self {
        Self {
            sort: Sort::default(),
            filter: None,
            wanted: String::new(),
            shown: Rc::default(),
            at: None,
            chosen: HashSet::new(),
            anchor: None,
            is_project: false,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
            naming: None,
            menu: None,
        }
    }

    /// There is something in it that Escape closes.
    pub fn is_busy(&self) -> bool {
        self.naming.is_some() || self.menu.is_some()
    }

    #[cfg(test)]
    pub fn filter_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.filter.as_ref().map(|(field, _)| field.focus_handle(cx))
    }

    pub fn restyle(&mut self, window: &Window, cx: &mut App) {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        if let Some((field, _)) = &self.filter {
            field.update(cx, |field, cx| field.set_style(style, cx));
        }
    }
}

/// A row of the tree. `None` is for the name of something new.
type Row<'a> = (usize, Option<&'a FileEntry>);

/// A file that the user is dragging.
#[derive(Clone)]
struct Dragged {
    path: String,
    colors: Palette,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .text_size(px(12.))
            .bg(color(self.colors.background))
            .text_color(color(self.colors.foreground))
            .border_1()
            .border_color(color(self.colors.border))
            .child(file_name(&self.path).to_owned())
    }
}

/// Reads the folder, and those inside it that are open, however deep.
pub fn read_tree(folder: &str, open: &HashSet<String>) -> Vec<FileEntry> {
    fn fill(files: &mut [FileEntry], open: &HashSet<String>) {
        for file in files.iter_mut().filter(|file| file.is_directory && open.contains(&file.path)) {
            let children = file.children.get_or_insert_with(|| read_folder(Path::new(&file.path), LEVELS).unwrap_or_default());
            fill(children, open);
        }
    }
    let mut files = read_folder(Path::new(folder), LEVELS).unwrap_or_default();
    fill(&mut files, open);
    files
}

/// Only the files with `wanted` in the name, and the folders that have some.
fn filtered(files: &[FileEntry], wanted: &str) -> Vec<FileEntry> {
    let keep = |file: &FileEntry| {
        if !file.is_directory {
            return file.name.to_lowercase().contains(wanted).then(|| file.clone());
        }
        let children = filtered(file.children.as_deref().unwrap_or_default(), wanted);
        (!children.is_empty()).then(|| FileEntry { children: Some(children), ..file.clone() })
    };
    files.iter().filter_map(keep).collect()
}

/// The folders stay first, as they were read.
fn sort(files: &mut [FileEntry], by: Sort) {
    files.sort_by(|a, b| {
        let name = |file: &FileEntry| file.name.to_lowercase();
        let order = match by {
            Sort::Name => name(a).cmp(&name(b)),
            Sort::NameBack => name(b).cmp(&name(a)),
            // The folders have no date.
            Sort::Newest => b.modified_at.cmp(&a.modified_at).then_with(|| name(a).cmp(&name(b))),
            Sort::Oldest => a.modified_at.cmp(&b.modified_at).then_with(|| name(a).cmp(&name(b))),
        };
        b.is_directory.cmp(&a.is_directory).then(order)
    });
    for file in files {
        sort(file.children.as_deref_mut().unwrap_or_default(), by);
    }
}

/// Throws a file away. The tests have a trash of their own.
pub(crate) fn move_to_trash(path: &Path) -> Result<(), String> {
    if cfg!(test) {
        let trash = std::env::temp_dir().join(format!("lettera-trash-{}", std::process::id()));
        std::fs::create_dir_all(&trash).map_err(|error| error.to_string())?;
        let place = free_name(&trash.join(path.file_name().unwrap_or_default()), |name, copies| format!("{name} {copies}"));
        return if path.to_string_lossy().contains("senza cestino") {
            Err(NO_TRASH.to_owned())
        } else {
            std::fs::rename(path, place).map_err(|error| error.to_string())
        };
    }
    lettera_disk::move_to_trash(path)
}

/// Copies a file next to it, with a name that is free. The names are those of the first copy and of the ones after.
pub(crate) fn copy_beside(path: &Path, names: &(SharedString, SharedString)) -> Result<std::path::PathBuf, String> {
    let name = |stem: &str, copies: usize| {
        let name = if copies == 0 { &names.0 } else { &names.1 };
        name.replace("{{n}}", &(copies + 1).to_string()).replace("{{name}}", stem)
    };
    let copy = free_name(path, name);
    lettera_disk::copy(path, &copy).map(|_| copy)
}

fn remove(path: &Path) -> Result<(), String> {
    let removed = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
    removed.map_err(|error| error.to_string())
}

impl LetteraWindow {
    pub(crate) fn read_files(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else { return };
        let (open, by) = (self.expanded.clone(), self.tree.sort);
        cx.spawn(async move |this, cx| {
            let path = folder.clone();
            let files = cx.background_spawn(async move {
                let mut files = read_tree(&path, &open);
                sort(&mut files, by);
                (files, manuscript::project_of(&path).is_some())
            });
            let (files, is_project) = files.await;
            this.update(cx, |this, cx| {
                if this.folder == Some(folder) {
                    this.tree.is_project = is_project;
                    this.set_files(files, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// The rows that can be seen, among some files.
    fn tree_rows<'a>(&self, files: &'a [FileEntry]) -> Vec<Row<'a>> {
        fn add<'a>(this: &LetteraWindow, inside: &str, files: &'a [FileEntry], level: usize, rows: &mut Vec<Row<'a>>) {
            if matches!(&this.tree.naming, Some((Naming::New { inside: here, .. }, ..)) if here == inside) {
                rows.push((level, None));
            }
            for file in files {
                rows.push((level, Some(file)));
                if this.is_open(file) {
                    add(this, &file.path, file.children.as_deref().unwrap_or_default(), level + 1, rows);
                }
            }
        }
        let mut rows = Vec::new();
        add(self, self.folder.as_deref().unwrap_or_default(), files, 0, &mut rows);
        rows
    }

    fn is_open(&self, file: &FileEntry) -> bool {
        // Who looks for a file wants to see where it is.
        file.is_directory && (!self.tree.wanted.is_empty() || self.expanded.contains(&file.path))
    }

    pub(crate) fn set_files(&mut self, files: Vec<FileEntry>, cx: &mut Context<Self>) {
        self.files = Rc::new(files);
        self.filter_files(cx);
    }

    /// Once for each change, and not each time that the window is drawn.
    fn filter_files(&mut self, cx: &mut Context<Self>) {
        self.tree.shown = if self.tree.wanted.is_empty() { self.files.clone() } else { Rc::new(filtered(&self.files, &self.tree.wanted)) };
        cx.notify();
    }

    /// The files chosen together with this one, if they are more than one. Only those that can be
    /// seen: the user would not expect the others to go.
    fn chosen_with(&self, path: &str) -> Vec<String> {
        if self.tree.chosen.len() < 2 || !self.tree.chosen.contains(path) {
            return Vec::new();
        }
        let files = self.tree_rows(&self.tree.shown).into_iter().filter_map(|(_, file)| file);
        let chosen: Vec<String> = files.map(|file| &file.path).filter(|path| self.tree.chosen.contains(*path)).cloned().collect();
        if chosen.len() > 1 { chosen } else { Vec::new() }
    }

    /// Chooses the files between the row where the choice began and this one.
    fn choose_up_to(&mut self, path: &str, cx: &mut Context<Self>) {
        let files = self.tree.shown.clone();
        let rows: Vec<&FileEntry> = self.tree_rows(&files).into_iter().filter_map(|(_, file)| file).collect();
        let place = |path: &str| rows.iter().position(|file| file.path == path);
        let Some(to) = place(path) else { return };
        let from = self.tree.anchor.as_deref().and_then(place).unwrap_or(to);
        let between = rows[from.min(to)..=from.max(to)].iter().filter(|file| !file.is_directory);
        self.tree.chosen = between.map(|file| file.path.clone()).collect();
        self.tree.anchor = Some(rows[from].path.clone());
        self.tree.at = Some(path.to_owned());
        cx.notify();
    }

    fn click_row(&mut self, path: &str, is_folder: bool, modifiers: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        if is_folder || !(modifiers.secondary(cx) || modifiers.shift) {
            return self.open_row(path, is_folder, window, cx);
        }
        window.focus(&self.tree.focus, cx);
        if !modifiers.secondary(cx) {
            return self.choose_up_to(path, cx);
        }
        if !self.tree.chosen.remove(path) {
            self.tree.chosen.insert(path.to_owned());
        }
        self.tree.anchor = Some(path.to_owned());
        self.tree.at = Some(path.to_owned());
        cx.notify();
    }

    fn open_row(&mut self, path: &str, is_folder: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.tree.at = Some(path.to_owned());
        self.tree.anchor = Some(path.to_owned());
        self.tree.chosen = if is_folder { HashSet::new() } else { [path.to_owned()].into() };
        if !is_folder {
            return self.open(path, None, window, cx).detach();
        }
        if !self.expanded.remove(path) {
            self.expanded.insert(path.to_owned());
            // It may be too deep to have been read.
            self.read_files(cx);
        }
        cx.notify();
    }

    fn tree_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let files = self.tree.shown.clone();
        let rows: Vec<(usize, &FileEntry)> = self.tree_rows(&files).into_iter().filter_map(|(level, file)| Some((level, file?))).collect();
        let Some(last) = rows.len().checked_sub(1) else { return };
        let at = rows.iter().position(|(_, file)| Some(&file.path) == self.tree.at.as_ref());
        let now = at.unwrap_or(0);
        let (level, file) = rows[now];
        let (path, is_folder) = (file.path.clone(), file.is_directory);
        let to = match event.keystroke.key.as_str() {
            "down" => at.map_or(0, |at| last.min(at + 1)),
            "up" => now.saturating_sub(1),
            "home" => 0,
            "end" => last,
            "right" if is_folder && !self.is_open(file) => {
                self.open_row(&path, true, window, cx);
                now
            }
            "right" if rows.get(now + 1).is_some_and(|(next, _)| *next > level) => now + 1,
            "left" if is_folder && self.expanded.contains(&path) && self.tree.wanted.is_empty() => {
                self.open_row(&path, true, window, cx);
                now
            }
            "left" => rows[..now].iter().rposition(|(above, _)| *above < level).unwrap_or(now),
            "enter" | "space" if at.is_some() => {
                self.open_row(&path, is_folder, window, cx);
                now
            }
            "backspace" | "delete" if at.is_some() && (event.keystroke.key == "delete" || event.keystroke.modifiers.secondary(cx)) => {
                let act = if self.chosen_with(&path).is_empty() { Act::Trash } else { Act::TrashChosen };
                self.act(act, &path, is_folder, window, cx);
                now
            }
            "menu" | "f10" if at.is_some() && (event.keystroke.key == "menu" || event.keystroke.modifiers.shift) => {
                self.open_row_menu(path, is_folder, point(px(40.), px(120.)), window, cx);
                now
            }
            _ => return,
        };
        let there = rows[to].1.path.clone();
        if to != now && event.keystroke.modifiers.shift {
            if self.tree.anchor.is_none() {
                self.tree.anchor = Some(rows[now].1.path.clone());
            }
            self.choose_up_to(&there, cx);
        } else if to != now {
            self.tree.chosen.clear();
            self.tree.anchor = None;
        }
        self.tree.at = Some(there);
        self.tree.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
        cx.stop_propagation();
        cx.notify();
    }

    // What can be done to a file.

    fn popup(&mut self, items: Vec<Item<Act>>, at: Point<Pixels>, target: (String, bool), window: &mut Window, cx: &mut Context<Self>) {
        let label = self.texts(cx).get("sidebar.contextMenu.label");
        let menu = cx.new(|cx| Popup::new(label, items, at, window, cx));
        let events = cx.subscribe_in(&menu, window, move |this, menu, Done(act), window, cx| {
            // A menu that closes loses the keys, and says it again.
            if this.tree.menu.as_ref().is_none_or(|(now, _)| now != menu) {
                return;
            }
            this.tree.menu = None;
            // Not if the user went on somewhere else.
            if menu.focus_handle(cx).is_focused(window) {
                window.focus(&this.tree.focus, cx);
            }
            if let Some(act) = *act {
                this.act(act, &target.0, target.1, window, cx);
            }
            cx.notify();
        });
        self.tree.menu = Some((menu, events));
        cx.notify();
    }

    /// The menu of a row: of all the chosen files, if it is one of them.
    fn open_row_menu(&mut self, path: String, is_folder: bool, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.chosen_with(&path).len();
        if count == 0 {
            return self.open_menu(path, is_folder, at, window, cx);
        }
        let texts = self.texts(cx);
        let trash = format!("{} ({count})", texts.get("sidebar.contextMenu.delete")).into();
        let items = vec![
            Item { label: trash, does: Act::TrashChosen, apart: false, on: None },
            Item { label: texts.get("sidebar.contextMenu.pin"), does: Act::PinChosen, apart: false, on: None },
        ];
        self.tree.at = Some(path.clone());
        self.popup(items, at, (path, false), window, cx);
    }

    fn open_menu(&mut self, path: String, is_folder: bool, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let pinned = cx.global::<Environment>().settings.pinned_files.contains(&path);
        let is_root = self.folder.as_deref() == Some(path.as_str());
        let reveal = match () {
            _ if cfg!(target_os = "macos") => "sidebar.contextMenu.reveal",
            _ if cfg!(windows) => "sidebar.contextMenu.revealWindows",
            _ => "sidebar.contextMenu.revealLinux",
        };
        let acts = [
            (Act::NewFile, "sidebar.contextMenu.newFile", true),
            (Act::NewFolder, "sidebar.contextMenu.newFolder", true),
            (Act::Duplicate, "sidebar.contextMenu.duplicate", !is_folder),
            (Act::Reveal, reveal, true),
            (Act::Pin, if pinned { "sidebar.contextMenu.unpin" } else { "sidebar.contextMenu.pin" }, !is_folder),
            (Act::Move, "sidebar.contextMenu.moveTo", !is_root),
            (Act::Rename, "sidebar.contextMenu.rename", !is_root),
            (Act::Trash, "sidebar.contextMenu.delete", !is_root),
        ];
        let texts = self.texts(cx);
        let items = acts.into_iter().filter(|(.., can)| *can).map(|(does, key, _)| Item { label: texts.get(key), does, apart: false, on: None });
        let items = items.collect();
        self.tree.at = Some(path.clone());
        self.popup(items, at, (path, is_folder), window, cx);
    }

    fn open_sort_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let ways = [
            (Sort::Name, "sidebar.sort.nameAsc"),
            (Sort::NameBack, "sidebar.sort.nameDesc"),
            (Sort::Newest, "sidebar.sort.modifiedDesc"),
            (Sort::Oldest, "sidebar.sort.modifiedAsc"),
        ];
        let items = ways.map(|(by, key)| Item { label: texts.get(key), does: Act::Sort(by), apart: false, on: Some(by == self.tree.sort) });
        self.popup(items.into(), at, (String::new(), true), window, cx);
    }

    pub(crate) fn act(&mut self, act: Act, path: &str, is_folder: bool, window: &mut Window, cx: &mut Context<Self>) {
        let inside = || if is_folder { path.to_owned() } else { folder(path).to_owned() };
        match act {
            Act::NewFile => self.start_naming(Naming::New { inside: inside(), is_folder: false }, window, cx),
            Act::NewFolder => self.start_naming(Naming::New { inside: inside(), is_folder: true }, window, cx),
            Act::Rename => self.start_naming(Naming::Old { path: path.to_owned(), is_folder }, window, cx),
            Act::Duplicate => self.duplicate(path.to_owned(), cx),
            Act::Reveal => cx.reveal_path(Path::new(path)),
            Act::Pin => cx.global_mut::<Environment>().change(|settings| {
                let pinned = &mut settings.pinned_files;
                match pinned.iter().position(|pinned| pinned == path) {
                    Some(at) => drop(pinned.remove(at)),
                    None => pinned.push(path.to_owned()),
                }
            }),
            Act::PinChosen => {
                let chosen = self.chosen_with(path);
                cx.global_mut::<Environment>().change(|settings| {
                    let pinned = &mut settings.pinned_files;
                    let new: Vec<String> = chosen.into_iter().filter(|path| !pinned.contains(path)).collect();
                    pinned.extend(new);
                });
            }
            Act::Move => self.ask_where(path.to_owned(), window, cx),
            Act::Trash => self.throw_away(vec![path.to_owned()], window, cx),
            Act::TrashChosen => {
                let chosen = self.chosen_with(path);
                // They may have gone while the menu was open.
                if !chosen.is_empty() {
                    self.throw_away(chosen, window, cx);
                }
            }
            Act::Sort(by) => {
                self.tree.sort = by;
                let mut files = self.files.to_vec();
                sort(&mut files, by);
                self.set_files(files, cx);
            }
        }
        cx.notify();
    }

    fn duplicate(&mut self, path: String, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let names = (texts.get("fileMenu.copyName"), texts.get("fileMenu.copyNameN"));
        cx.spawn(async move |this, cx| {
            let copied = cx.background_spawn({
                let path = path.clone();
                async move { copy_beside(Path::new(&path), &names) }
            });
            let copied = copied.await;
            this.update(cx, |this, cx| {
                let copied = copied.map(|copy| sync::saved(&copy.to_string_lossy(), cx));
                this.failed(copied, "fileMenu.duplicateFailed", file_name(&path), cx);
                this.read_files(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Tells the user of something that could not be done.
    fn failed(&mut self, done: Result<(), String>, key: &str, name: &str, cx: &mut Context<Self>) {
        let Err(error) = done else { return };
        let texts = self.texts(cx);
        let detail = if error == lettera_disk::FILE_EXISTS { texts.get("fileMenu.nameTaken") } else { error.into() };
        let text = texts.with(key, "name", name);
        self.notify("files", text, Some(detail), None, cx);
    }

    fn ask_where(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let prompt = self.texts(cx).with("sidebar.contextMenu.moveToTitle", "name", file_name(&path));
        let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some(prompt) };
        let paths = cx.prompt_for_paths(options);
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(to) = paths.first().map(|path| path.to_string_lossy().into_owned()) else { return };
            this.update_in(cx, |this, window, cx| this.move_into(&path, &to, window, cx)).ok();
        })
        .detach();
    }

    /// Moves a file or a folder into another folder. It can be undone.
    pub(crate) fn move_into(&mut self, path: &str, to: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Already there, or into itself: nothing to move.
        if folder(path) == to || paths::is_in(to, path) {
            return;
        }
        let new = Path::new(to).join(file_name(path)).to_string_lossy().into_owned();
        self.relocate(path.to_owned(), new, ("fileMenu.moveFailed", file_name(path).to_owned()), true, window, cx);
    }

    /// Gives a file or a folder another path, also for the tabs and the settings that have it.
    pub(crate) fn relocate(&mut self, old: String, new: String, failed: (&'static str, String), undo: bool, window: &mut Window, cx: &mut Context<Self>) {
        let turn = self.turn.clone();
        cx.spawn_in(window, async move |this, cx| {
            // A save that has started writes to the old name: it ends first.
            let _turn = turn.lock().await;
            let renamed = cx.background_spawn({
                let (old, new) = (old.clone(), new.clone());
                async move { lettera_disk::rename(Path::new(&old), Path::new(&new)) }
            });
            let renamed = renamed.await;
            this.update_in(cx, |this, window, cx| {
                if renamed.is_err() {
                    return this.failed(renamed, failed.0, &failed.1, cx);
                }
                sync::renamed(&old, &new, cx);
                this.tree.at = Some(new.clone());
                this.has_moved(&old, &new, window, cx);
                if undo {
                    let texts = this.texts(cx);
                    let (text, label) = (texts.with("fileMenu.moved", "name", file_name(&new)), texts.get("common.undo"));
                    let detail = file_name(folder(&new)).to_owned().into();
                    this.notify("files", text, Some(detail), Some((label, Remedy::Move { from: new, to: old })), cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// A file or a folder has another path: the tabs and the settings that have it follow.
    pub(crate) fn has_moved(&mut self, old: &str, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.panes.rename(old, new);
        cx.global_mut::<Environment>().change(|settings| recent::rename(settings, old, new));
        self.expanded = self.expanded.drain().map(|path| paths::moved(&path, old, new).unwrap_or(path)).collect();
        self.read_files(cx);
        // The keys stay where they are: the user may be writing by now.
        self.names_changed(window, cx);
    }

    /// Moves some files to the trash, after asking.
    fn throw_away(&mut self, paths: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let ask = |paths: &[String], [one, many]: [&str; 2], yes: &str, window: &mut Window, cx: &mut Context<Self>| {
            let texts = &cx.global::<Environment>().texts;
            let question = match paths {
                [path] => texts.with(one, "name", file_name(path)),
                _ => texts.with(many, "count", &paths.len().to_string()),
            };
            let buttons = [PromptButton::ok(texts.get(yes)), PromptButton::cancel(texts.get("common.cancel"))];
            window.prompt(PromptLevel::Warning, &question, None, &buttons, cx)
        };
        let answer = ask(&paths, ["fileMenu.trashConfirm", "fileMenu.trashConfirmMulti"], "fileMenu.moveToTrash", window, cx);
        let turn = self.turn.clone();
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            // A save that has started would make them again.
            let mut held = turn.lock().await;
            let background = cx.background_executor().clone();
            let each = |paths: Vec<String>, run: fn(&Path) -> Result<(), String>| {
                background.spawn(async move { paths.into_iter().map(|path| (run(Path::new(&path)), path)).collect::<Vec<_>>() })
            };
            let done = each(paths, move_to_trash).await;
            let tell = |done: &[(Result<(), String>, String)], cx: &gpui::App| {
                done.iter().filter(|(done, _)| done.is_ok()).for_each(|(_, path)| sync::deleted(path, cx));
            };
            let (without, mut done): (Vec<_>, Vec<_>) = done.into_iter().partition(|(done, _)| done.as_ref().is_err_and(|error| error == NO_TRASH));
            let without: Vec<String> = without.into_iter().map(|(_, path)| path).collect();
            let trashed = done.iter().any(|(done, _)| done.is_ok());
            // Before another question: a tab of a file that is gone would write it again.
            this.update_in(cx, |this, window, cx| {
                tell(&done, cx);
                this.are_gone(&done, window, cx);
            })
            .ok();
            if !without.is_empty() {
                // The other files are saved while the user thinks.
                drop(held);
                let keys = ["fileMenu.noTrashConfirm", "fileMenu.noTrashConfirmMulti"];
                let answer = this.update_in(cx, |_, window, cx| ask(&without, keys, "fileMenu.deleteForever", window, cx));
                let Ok(answer) = answer else { return };
                let forever = answer.await == Ok(0);
                held = turn.lock().await;
                if forever {
                    let removed = each(without, remove).await;
                    this.update_in(cx, |this, window, cx| {
                        tell(&removed, cx);
                        this.are_gone(&removed, window, cx);
                    })
                    .ok();
                    done.extend(removed);
                }
            }
            this.update_in(cx, |this, _, cx| {
                let count = done.len();
                let mut names = done.iter().map(|(_, path)| file_name(path).to_owned());
                let only = names.next().filter(|_| count == 1);
                let failed: Vec<_> = done.into_iter().filter_map(|(done, path)| Some((done.err()?, file_name(&path).to_owned()))).collect();
                match (failed.as_slice(), only) {
                    ([], only) if trashed => {
                        let text = this.texts(cx).get("fileMenu.movedToTrash");
                        this.notify("files", text, only.map(Into::into), None, cx);
                    }
                    ([], _) => {}
                    ([(error, name)], Some(_)) => this.failed(Err(error.clone()), "fileMenu.deleteFailed", name, cx),
                    (failed, _) => {
                        let text = this.texts(cx).with("fileMenu.deleteSomeFailed", "count", &failed.len().to_string());
                        let names: Vec<&str> = failed.iter().map(|(_, name)| name.as_str()).collect();
                        this.notify("files", text, Some(names.join(", ").into()), None, cx);
                    }
                }
                this.read_files(cx);
            })
            .ok();
            // Until here: a save that waited must find the tabs without those files.
            drop(held);
        })
        .detach();
    }

    /// Closes the tabs of the files that were thrown away.
    pub(crate) fn are_gone(&mut self, done: &[(Result<(), String>, String)], window: &mut Window, cx: &mut Context<Self>) {
        for (_, path) in done.iter().filter(|(done, _)| done.is_ok()) {
            for id in self.panes.deleted(path) {
                self.close(id, window, cx);
            }
            cx.global_mut::<Environment>().change(|settings| recent::forget(settings, path));
        }
        self.names_changed(window, cx);
    }

    // The names.

    fn start_naming(&mut self, naming: Naming, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let (name, label) = match &naming {
            Naming::Old { path, is_folder: true } => (file_name(path).to_owned(), "sidebar.contextMenu.renameLabel"),
            // The extension stays by itself.
            Naming::Old { path, .. } => (paths::title_of(path).to_owned(), "sidebar.contextMenu.renameLabel"),
            Naming::New { is_folder: true, .. } => (texts.get("sidebar.defaultFolderName").to_string(), "sidebar.contextMenu.newFolderName"),
            Naming::New { .. } => (texts.get("sidebar.defaultFileName").to_string(), "sidebar.contextMenu.newFileName"),
        };
        let label = texts.get(label);
        if let Naming::New { inside, .. } = &naming
            && self.folder.as_ref() != Some(inside)
            && self.expanded.insert(inside.clone())
        {
            self.read_files(cx);
        }
        let Ok(doc) = lettera_doc::plain::document(&name) else { return };
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let field = cx.new(|cx| EditorView::field(doc, label, "", style, window, cx));
        field.update(cx, |field, cx| field.select_text(window, cx));
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| {
            if matches!(event, EditorEvent::Submitted) {
                this.end_naming(true, window, cx);
            }
        });
        let focus = field.focus_handle(cx);
        window.focus(&focus, cx);
        let blur = cx.on_blur(&focus, window, |this, window, cx| this.end_naming(true, window, cx));
        self.tree.naming = Some((naming, field, [events, blur]));
        let files = self.tree.shown.clone();
        if let Some(at) = self.tree_rows(&files).iter().position(|(_, file)| file.is_none()) {
            self.tree.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        }
        cx.notify();
    }

    /// The user wrote the name, or gave up.
    fn end_naming(&mut self, wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((naming, field, _)) = self.tree.naming.take() else { return };
        cx.notify();
        if field.focus_handle(cx).is_focused(window) {
            window.focus(&self.tree.focus, cx);
        }
        // «Cap. 1/2» is not a file «2» in the folder «Cap. 1».
        let name = field.read(cx).text().trim().replace(['/', '\\'], "-");
        if !wanted || name.is_empty() {
            return;
        }
        let (inside, is_folder) = match naming {
            Naming::Old { path, is_folder } => {
                let new = if is_folder {
                    Path::new(folder(&path)).join(&name).to_string_lossy().into_owned()
                } else {
                    renamed_in_tree(&path, &name)
                };
                if new != path {
                    self.relocate(path, new, ("fileMenu.renameFailed", name), false, window, cx);
                }
                return;
            }
            Naming::New { inside, is_folder } => (inside, is_folder),
        };
        let path = if is_folder { Path::new(&inside).join(name) } else { new_in_tree(&inside, &name).into() };
        let made = if is_folder { std::fs::create_dir(&path) } else { std::fs::File::create_new(&path).map(drop) };
        let made = made.map_err(|error| match error.kind() {
            std::io::ErrorKind::AlreadyExists => lettera_disk::FILE_EXISTS.to_owned(),
            _ => error.to_string(),
        });
        let path = path.to_string_lossy().into_owned();
        if made.is_err() {
            return self.failed(made, "fileMenu.createFailed", file_name(&path), cx);
        }
        self.read_files(cx);
        self.tree.at = Some(path.clone());
        if !is_folder {
            self.open(&path, None, window, cx).detach();
        }
    }

    // How it looks.

    fn name_field(&self, level: usize, colors: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, field, _) = self.tree.naming.as_ref()?;
        let field = div()
            .key_context("Overlay")
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.end_naming(false, window, cx)))
            .ml(px(20. + 14. * level as f32))
            .h(px(ROW))
            .px_1()
            .py(px(3.))
            .rounded_md()
            .border_1()
            .border_color(color(colors.primary))
            .bg(color(colors.background))
            .child(field.clone());
        Some(field.into_any_element())
    }

    fn file_row(&self, (level, file): Row, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(file) = file else { return self.name_field(level, colors, cx) };
        if matches!(&self.tree.naming, Some((Naming::Old { path, .. }, ..)) if *path == file.path) {
            return self.name_field(level, colors, cx);
        }
        let open = self.is_open(file);
        let mark = if !file.is_directory { "" } else if open { "▾" } else { "▸" };
        let (path, is_folder, hover) = (file.path.clone(), file.is_directory, color(colors.sidebar_accent));
        let several = self.tree.chosen.len() > 1;
        let selected = match several {
            true => self.tree.chosen.contains(&file.path),
            false => self.panes.active().and_then(|tab| tab.path.as_deref()) == Some(file.path.as_str()),
        };
        let at = self.tree.focus.is_focused(window) && self.tree.at.as_ref() == Some(&file.path);
        let unsaved = self.panes.tabs().any(|tab| tab.unsaved && tab.path.as_deref() == Some(file.path.as_str()));
        let label = if unsaved { format!("{}, {}", file.name, self.texts(cx).get("tabs.unsaved")) } else { file.name.clone() };
        let row = div()
            .id(SharedString::from(file.path.clone()))
            .debug_selector(|| format!("file-{}", file.name))
            .role(Role::TreeItem)
            .aria_label(label)
            .aria_level(level + 1)
            .aria_selected(selected)
            .when(is_folder, |row| row.aria_expanded(open))
            .when(at, |row| row.aria_active_descendant())
            .flex()
            .items_center()
            .w_full()
            .h(px(ROW))
            .pl(px(8. + 14. * level as f32))
            .pr_2()
            .rounded_md()
            .border_1()
            .border_color(if at { color(colors.primary) } else { gpui::transparent_black() })
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .when(selected, |row| row.bg(hover))
            .child(div().w(px(16.)).flex_none().child(mark))
            .child(div().flex_1().truncate().child(file.name.clone()))
            .when(unsaved, |row| row.child(div().size(px(6.)).flex_none().rounded_full().bg(color(colors.primary))))
            .on_drag(Dragged { path: path.clone(), colors: *colors }, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .when(is_folder, |row| row.drag_over::<Dragged>(move |s, _, _, _| s.bg(hover)))
            .on_drop(cx.listener({
                // On a file, it goes beside it.
                let to = if is_folder { path.clone() } else { folder(&path).to_owned() };
                move |this, dragged: &Dragged, window, cx| {
                    cx.stop_propagation();
                    this.move_into(&dragged.path, &to, window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener({
                let path = path.clone();
                move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.open_row_menu(path.clone(), is_folder, event.position, window, cx);
                }
            }))
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
                this.click_row(&path, is_folder, event.modifiers(), window, cx);
            }));
        Some(row.into_any_element())
    }

    /// Some files of the settings, with the name of the list.
    fn shortcuts(&self, key: &'static str, files: Vec<String>, colors: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        if files.is_empty() {
            return None;
        }
        let title = self.texts(cx).get(key);
        let quiet = color(colors.muted_foreground);
        let active = self.panes.active().and_then(|tab| tab.path.clone());
        let files = files.into_iter().enumerate().map(|(ix, path)| {
            let (name, selected) = (SharedString::from(file_name(&path).to_owned()), active.as_ref() == Some(&path));
            let menu = path.clone();
            button((key, ix), name.clone(), colors)
                .debug_selector(|| format!("{key}-{ix}"))
                .justify_start()
                .h(px(ROW))
                .when(selected, |row| row.bg(color(colors.sidebar_accent)))
                .child(div().truncate().child(name))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    this.open_menu(menu.clone(), false, event.position, window, cx);
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.open(&path, None, window, cx).detach()))
        });
        let list = div()
            .id(key)
            .role(Role::Group)
            .aria_label(title.clone())
            .flex_none()
            .child(div().px_2().py_1().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(quiet).child(title))
            .children(files.collect::<Vec<_>>());
        Some(list.into_any_element())
    }

    fn filter_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<EditorView>> {
        if self.tree.filter.is_none() {
            let doc = lettera_doc::plain::document("").ok()?;
            let texts = self.texts(cx);
            let (label, placeholder) = (texts.get("sidebar.filterLabel"), texts.get("sidebar.filterPlaceholder"));
            let style = field_style(&look::palette(window, cx), px(12.), cx);
            let field = cx.new(|cx| EditorView::field(doc, label, placeholder, style, window, cx));
            let events = cx.subscribe(&field, |this, field, event, cx| {
                if matches!(event, EditorEvent::Changed) {
                    this.tree.wanted = field.read(cx).text().trim().to_lowercase();
                    this.filter_files(cx);
                }
            });
            self.tree.filter = Some((field, events));
        }
        self.tree.filter.as_ref().map(|(field, _)| field.clone())
    }

    /// The files of the folder.
    pub(crate) fn files_panel(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let filter = self.folder.is_some().then(|| self.filter_field(window, cx)).flatten();
        let settings = &cx.global::<Environment>().settings;
        let pinned = settings.pinned_files.clone();
        let last = settings.recent_files.iter().take(RECENT).map(|file| file.path.clone()).collect();
        let texts = self.texts(cx);
        let open = texts.get("start.openFolder");
        let hint = texts.get(match () {
            _ if self.folder.is_none() => "sidebar.openFolder",
            _ if self.files.is_empty() => "sidebar.emptyFolder",
            _ => "sidebar.noResults",
        });
        let tree = texts.get("sidebar.treeLabel");
        let files = self.tree.shown.clone();
        let count = self.tree_rows(&files).len();
        let colors_ = *colors;
        // Only those that are on the screen are made.
        let rows = uniform_list(
            "files",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                let files = this.tree.shown.clone();
                let rows = this.tree_rows(&files);
                let shown = rows.get(range).unwrap_or_default();
                shown.iter().map(|row| this.file_row(*row, &colors_, window, cx).unwrap_or_else(|| div().into_any_element())).collect::<Vec<_>>()
            }),
        );
        let bar = self.folder.clone().map(|root| {
            let texts = self.texts(cx);
            let names = ["newFile", "newFolder", "sort", "collapseAll"].map(|key| texts.get(&format!("sidebar.toolbar.{key}")));
            let [file, folder, sort, collapse] = names;
            let tool = |id: &'static str, sign: &'static str, label| {
                button(id, label, colors).debug_selector(|| id.to_owned()).px(px(6.)).text_color(color(colors.muted_foreground)).child(sign)
            };
            let act = |act: Act| {
                let root = root.clone();
                cx.listener(move |this, _: &gpui::ClickEvent, window, cx| this.act(act, &root, true, window, cx))
            };
            div()
                .flex()
                .flex_none()
                .items_center()
                .child(div().flex_1().min_w_0().px_2().truncate().font_weight(FontWeight::SEMIBOLD).child(file_name(&root).to_owned()))
                .child(tool("tree-new-file", "+", file).on_click(act(Act::NewFile)))
                .child(tool("tree-new-folder", "⊞", folder).on_click(act(Act::NewFolder)))
                .child(tool("tree-sort", "⇅", sort).on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| {
                    this.open_sort_menu(event.position(), window, cx);
                })))
                .child(tool("tree-collapse", "⊟", collapse).on_click(cx.listener(|this, _, _, cx| {
                    this.expanded.clear();
                    cx.notify();
                })))
        });
        let root = self.folder.clone().unwrap_or_default();
        // To make a manuscript of the folder.
        let project = self.folder.is_some().then(|| {
            let (key, creating) = if self.tree.is_project { ("compile.title", false) } else { ("project.create.action", true) };
            let name = self.texts(cx).get(key);
            button("project", name.clone(), colors)
                .debug_selector(|| "project".to_owned())
                .flex_none()
                .border_t_1()
                .border_color(color(colors.border))
                .child(name)
                .on_click(cx.listener(move |this, _, window, cx| this.compile_project(creating, window, cx)))
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap_1()
            .children(filter.map(|field| {
                div().flex_none().h(px(28.)).px_2().py_1().rounded_md().border_1().border_color(color(colors.border)).child(field)
            }))
            .children(self.shortcuts("sidebar.pinned", pinned, colors, cx))
            .children(self.shortcuts("sidebar.recent.title", last, colors, cx))
            .children(bar)
            .when(count == 0, |side| {
                side.child(div().id("no-files").role(Role::Status).spoken().aria_label(hint.clone()).px_2().text_color(color(colors.muted_foreground)).child(hint))
            })
            .when(self.folder.is_none(), |side| {
                side.child(button("open-folder", open.clone(), colors).child(open).on_click(cx.listener(|this, _, window, cx| {
                    this.ask_folder(window, cx);
                })))
            })
            .when(self.folder.is_some(), |side| {
                let menu = root.clone();
                side.child(
                    div()
                        .id("tree")
                        .role(Role::Tree)
                        .aria_label(tree)
                        .track_focus(&self.tree.focus)
                        .tab_index(0)
                        .on_key_down(cx.listener(|this, event, window, cx| {
                            // Not those of a name that is being written.
                            if this.tree.focus.is_focused(window) {
                                this.tree_key(event, window, cx);
                            }
                        }))
                        .on_action(cx.listener(|this, _: &RenameTab, window, cx| {
                            let path = this.tree.at.clone().filter(|path| Path::new(path).exists());
                            if let Some(path) = path {
                                let is_folder = Path::new(&path).is_dir();
                                this.act(Act::Rename, &path, is_folder, window, cx);
                            }
                        }))
                        .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| this.move_into(&dragged.path, &root, window, cx)))
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                            this.open_menu(menu.clone(), true, event.position, window, cx);
                        }))
                        .flex_1()
                        .min_h_0()
                        .child(rows.track_scroll(&self.tree.scroll).size_full()),
                )
            })
            .children(project)
            .children(self.tree.menu.as_ref().map(|(menu, _)| menu.clone()))
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_however_deep_is_read_when_it_is_open() {
        let folder = tempfile::tempdir().unwrap();
        let deep = ["a", "b", "c", "d", "e", "f"].iter().fold(folder.path().to_owned(), |path, name| path.join(name));
        std::fs::create_dir_all(&deep).unwrap();
        std::fs::write(deep.join("uno.md"), "").unwrap();
        let open = deep.ancestors().take(6).map(|path| path.to_string_lossy().into_owned()).collect();
        let files = read_tree(&folder.path().to_string_lossy(), &open);
        let found = filtered(&files, "uno");
        let mut last = &found[0];
        while let Some(next) = last.children.as_ref().and_then(|children| children.first()) {
            last = next;
        }
        assert_eq!(last.name, "uno.md");
        assert!(filtered(&files, "due").is_empty());
    }
}
