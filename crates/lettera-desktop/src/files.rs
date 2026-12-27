//! The files of the folder in the sidebar: to open them, and to make, name, move and throw them away.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::rc::Rc;

use gpui::{
    AnyElement, App, AppContext, BoxShadow, Context, Div, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, Modifiers,
    MouseButton, MouseDownEvent, PathPromptOptions, Pixels, Point, PromptButton, PromptLevel, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Transformation, Window, canvas, div, point, prelude::*, px, radians,
};
use lettera_config::settings::SidebarFileView;
use lettera_disk::{FileEntry, NO_TRASH, free_name, preview, read_folder};
use lettera_editor::{EditorEvent, EditorView};
use lettera_theme::Palette;
use lettera_workspace::files::{self, Icon, is_searched, new_in_tree, renamed_in_tree};
use lettera_workspace::paths::{self, file_name, folder};

use crate::capitals::capitals;
use crate::shade::{Shade, Shaded as _};
use crate::icons::sized;
use crate::look::{self, color};
use crate::manuscript;
use crate::menus::RenameTab;
use crate::notices::{Mood, Remedy};
use crate::palette::{Dismiss, field_style};
use crate::popup::{self, Item, Place, Popup};
use crate::status_bar::Spot;
use crate::scrollbar::Scrolls as _;
use crate::ui::{SCROLL_BAR, Seen, ghost_button, hint, list_row, lit, nothing, quiet_button, ring, search_box, small_icon_button};
use crate::window::LetteraWindow;
use crate::{Environment, recent, sync, time};

/// How deep the folder is read at once: what is deeper, when it opens.
const LEVELS: usize = 3;
/// How many of the last files are in the sidebar.
const RECENT: usize = 6;
/// How tall a row of the tree is.
const ROW: f32 = 24.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    NameBack,
    Newest,
    Oldest,
    Largest,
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
    /// The name of the project, if the open folder is of one.
    project: Option<SharedString>,
    /// If the folder was just opened: what is in it is shown with its own folders open.
    pub(crate) is_new: bool,
    /// The first lines of the files, by their path, for the cards.
    previews: HashMap<String, SharedString>,
    are_recents_closed: bool,
    pub(crate) focus: FocusHandle,
    scroll: ScrollHandle,
    seen: Seen,
    /// How tall the cards are, by the path of their file.
    heights: Heights,
    naming: Option<(Naming, Entity<EditorView>, [Subscription; 2])>,
    /// Where the name is written, if it is not in the row: by the menu that it was asked from.
    naming_at: Option<Point<Pixels>>,
    sort_button: Spot,
    pub(crate) menu: Option<(Entity<Popup<Act>>, Subscription)>,
}

type Heights = Rc<RefCell<HashMap<String, f32>>>;

/// How tall the card of a folder is, and that of a file that was never shown.
const FOLDER_CARD: f32 = 26.;
const FILE_CARD: f32 = 74.;

/// The room of a card that is out of the screen.
fn empty(height: f32) -> AnyElement {
    div().flex_none().h(px(height)).into_any_element()
}

impl Tree {
    pub fn new(cx: &mut App) -> Self {
        let scroll = ScrollHandle::new();
        Self {
            seen: Seen::new(scroll.clone(), cx),
            heights: Heights::default(),
            sort: Sort::default(),
            filter: None,
            wanted: String::new(),
            shown: Rc::default(),
            at: None,
            chosen: HashSet::new(),
            anchor: None,
            project: None,
            is_new: false,
            previews: HashMap::new(),
            are_recents_closed: false,
            focus: cx.focus_handle(),
            scroll,
            naming: None,
            naming_at: None,
            sort_button: Spot::default(),
            menu: None,
        }
    }

    /// What is being named in the place of its row.
    fn named_in_row(&self) -> Option<&Naming> {
        self.naming.as_ref().filter(|_| self.naming_at.is_none()).map(|(naming, ..)| naming)
    }

    /// There is something in it that Escape closes.
    pub fn is_busy(&self) -> bool {
        self.naming.is_some() || self.menu.is_some()
    }

    #[cfg(test)]
    pub fn filter_focus(&self, cx: &App) -> Option<FocusHandle> {
        self.filter.as_ref().map(|(field, _)| field.focus_handle(cx))
    }

    #[cfg(test)]
    pub fn previews(&self) -> Vec<String> {
        let mut previews: Vec<_> = self.previews.values().map(ToString::to_string).collect();
        previews.sort();
        previews
    }

    #[cfg(test)]
    pub fn title(&self) -> Option<SharedString> {
        self.project.clone()
    }

    /// Scrolls until a row is on the screen.
    fn show_row(&self, at: usize) {
        let (offset, height) = (self.scroll.offset(), self.scroll.bounds().size.height);
        let top = self.seen.top() + px(ROW * at as f32);
        let least = height - top - px(ROW);
        self.scroll.set_offset(point(offset.x, offset.y.min(least).max(-top)));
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
            .rounded_lg()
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

/// The first lines of the files that can be seen: the texts, in the folders that are open.
fn read_previews(files: &[FileEntry], open: &HashSet<String>, previews: &mut HashMap<String, SharedString>) {
    for file in files {
        if open.contains(&file.path) {
            read_previews(file.children.as_deref().unwrap_or_default(), open, previews);
        } else if !file.is_directory && is_searched(&file.path) && let Some(text) = preview(Path::new(&file.path)) {
            previews.insert(file.path.clone(), text.replace('\n', " ").into());
        }
    }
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
            Sort::Largest => b.size.cmp(&a.size).then_with(|| name(a).cmp(&name(b))),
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

/// How the system calls the program with the files.
pub(crate) fn reveal_name() -> &'static str {
    match () {
        _ if cfg!(target_os = "macos") => "sidebar.contextMenu.reveal",
        _ if cfg!(windows) => "sidebar.contextMenu.revealWindows",
        _ => "sidebar.contextMenu.revealLinux",
    }
}

impl LetteraWindow {
    pub(crate) fn read_files(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else { return };
        let (mut open, by, is_new) = (self.expanded.clone(), self.tree.sort, self.tree.is_new);
        let has_cards = cx.global::<Environment>().settings.sidebar_file_view == SidebarFileView::Card;
        cx.spawn(async move |this, cx| {
            let path = folder.clone();
            let files = cx.background_spawn(async move {
                let mut files = read_tree(&path, &open);
                sort(&mut files, by);
                if is_new {
                    open.extend(files.iter().filter(|file| file.is_directory).map(|file| file.path.clone()));
                }
                let mut previews = HashMap::new();
                if has_cards {
                    read_previews(&files, &open, &mut previews);
                }
                let project = manuscript::project_of(&path).map(|project| manuscript::title(&project).into());
                (files, open, previews, project)
            });
            let (files, open, previews, project) = files.await;
            this.update(cx, |this, cx| {
                if this.folder == Some(folder) {
                    // Only the first time: later the user may have closed some.
                    if is_new && std::mem::take(&mut this.tree.is_new) {
                        this.expanded.extend(open);
                    }
                    (this.tree.project, this.tree.previews) = (project, previews);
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
            if matches!(this.tree.named_in_row(), Some(Naming::New { inside: here, .. }) if here == inside) {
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
        self.tree.show_row(to);
        cx.stop_propagation();
        cx.notify();
    }

    // What can be done to a file.

    fn popup(&mut self, items: Vec<Item<Act>>, at: impl Into<Place>, target: (String, bool), window: &mut Window, cx: &mut Context<Self>) {
        let label = self.texts(cx).get("sidebar.contextMenu.label");
        let at = at.into();
        let menu = cx.new(|cx| {
            let mut menu = Popup::new(label, items, at, window, cx);
            if matches!(at, Place::End(_)) {
                menu.min_width = 180.;
            }
            menu
        });
        popup::open(self, menu, |this| &mut this.tree.menu, |this, window, cx| window.focus(&this.tree.focus, cx), move |this, act, window, cx| {
            this.act(act, &target.0, target.1, window, cx);
            if let Place::At(at) = at
                && this.tree.naming.is_some()
            {
                this.tree.naming_at = Some(at);
            }
        }, window, cx);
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
            Item::new(trash, Act::TrashChosen).icon("trash2").red(),
            Item::new(texts.get("sidebar.contextMenu.pin"), Act::PinChosen).icon("pin"),
        ];
        self.tree.at = Some(path.clone());
        self.popup(items, at, (path, false), window, cx);
    }

    fn open_menu(&mut self, path: String, is_folder: bool, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let pinned = cx.global::<Environment>().settings.pinned_files.contains(&path);
        let is_root = self.folder.as_deref() == Some(path.as_str());
        let acts = [
            (Act::NewFile, "sidebar.contextMenu.newFile", "file-plus", true),
            (Act::NewFolder, "sidebar.contextMenu.newFolder", "folder-plus", true),
            (Act::Duplicate, "sidebar.contextMenu.duplicate", "copy", !is_folder),
            (Act::Reveal, reveal_name(), "external-link", true),
            (Act::Pin, if pinned { "sidebar.contextMenu.unpin" } else { "sidebar.contextMenu.pin" }, if pinned { "pin-off" } else { "pin" }, !is_folder),
            (Act::Move, "sidebar.contextMenu.moveTo", "folder-input", !is_root),
            (Act::Rename, "sidebar.contextMenu.rename", "pencil", !is_root),
        ];
        let texts = self.texts(cx);
        let items = acts.into_iter().filter(|(.., can)| *can).map(|(does, key, icon, _)| Item::new(texts.get(key), does).icon(icon));
        let trash = Item::new(texts.get("sidebar.contextMenu.delete"), Act::Trash).icon("trash2").red().apart(true);
        let items = items.chain((!is_root).then_some(trash)).collect();
        self.tree.at = Some(path.clone());
        self.popup(items, at, (path, is_folder), window, cx);
    }

    fn open_sort_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let ways = [
            (Sort::Name, "sidebar.sort.nameAsc"),
            (Sort::NameBack, "sidebar.sort.nameDesc"),
            (Sort::Newest, "sidebar.sort.modifiedDesc"),
            (Sort::Oldest, "sidebar.sort.modifiedAsc"),
            (Sort::Largest, "sidebar.sort.size"),
        ];
        let items = ways.map(|(by, key)| Item::new(texts.get(key), Act::Sort(by)).on(by == self.tree.sort));
        self.popup(items.into(), Place::End(self.tree.sort_button.get()), (String::new(), true), window, cx);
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
        self.notify(Mood::Bad, "files", text, Some(detail), None, cx);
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
                    this.notify(Mood::Good, "files", text, Some(detail), Some((label, Remedy::Move { from: new, to: old })), cx);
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
                        this.notify(Mood::Good, "files", text, only.map(Into::into), None, cx);
                    }
                    ([], _) => {}
                    ([(error, name)], Some(_)) => this.failed(Err(error.clone()), "fileMenu.deleteFailed", name, cx),
                    (failed, _) => {
                        let text = this.texts(cx).with("fileMenu.deleteSomeFailed", "count", &failed.len().to_string());
                        let names: Vec<&str> = failed.iter().map(|(_, name)| name.as_str()).collect();
                        this.notify(Mood::Bad, "files", text, Some(names.join(", ").into()), None, cx);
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
        // Who goes elsewhere from the row has written the name, and from the menu gave up.
        let blur = cx.on_blur(&focus, window, |this, window, cx| this.end_naming(this.tree.naming_at.is_none(), window, cx));
        self.tree.naming_at = None;
        self.tree.naming = Some((naming, field, [events, blur]));
        let files = self.tree.shown.clone();
        if let Some(at) = self.tree_rows(&files).iter().position(|(_, file)| file.is_none()) {
            self.tree.show_row(at);
        }
        cx.notify();
    }

    /// The user wrote the name, or gave up.
    fn end_naming(&mut self, wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((naming, field, events)) = self.tree.naming.take() else { return };
        let at = self.tree.naming_at.take();
        cx.notify();
        if field.focus_handle(cx).is_focused(window) {
            window.focus(&self.tree.focus, cx);
        }
        // «Cap. 1/2» is not a file «2» in the folder «Cap. 1».
        let name = field.read(cx).text().trim().replace(['/', '\\'], "-");
        if !wanted || name.is_empty() {
            return;
        }
        let (inside, is_folder) = match naming.clone() {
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
            if at.is_some() {
                // The name can be written again.
                window.focus(&field.focus_handle(cx), cx);
                (self.tree.naming, self.tree.naming_at) = (Some((naming, field, events)), at);
            }
            return self.failed(made, "fileMenu.createFailed", file_name(&path), cx);
        }
        self.read_files(cx);
        self.tree.at = Some(path.clone());
        if !is_folder {
            self.open(&path, None, window, cx).detach();
        }
    }

    // How it looks.

    /// The field for the name of a file, in the place of its row.
    fn name_field(&self, file: Option<&FileEntry>, level: usize, colors: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (naming, field, _) = self.tree.naming.as_ref()?;
        let is_folder = match naming {
            Naming::Old { is_folder, .. } | Naming::New { is_folder, .. } => *is_folder,
        };
        let name = file.map_or("a.md", |file| file.name.as_str());
        let field = div()
            .key_context("Overlay")
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.end_naming(false, window, cx)))
            .flex_1()
            .min_w_0()
            .h(px(20.))
            .px_1()
            .rounded_sm()
            .border_1()
            .border_color(color(colors.primary.with_alpha(0.4)))
            .bg(color(colors.background))
            .text_color(color(colors.foreground))
            .child(field.clone());
        let row = row_of(div().flex().items_center().w_full(), level).children(marks(name, is_folder, false, None, colors)).child(field);
        Some(row.into_any_element())
    }

    /// The field for the name of a file, by the menu that it was asked from.
    pub(crate) fn name_box(&self, colors: &Palette, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (at, (_, field, _)) = (self.tree.naming_at?, self.tree.naming.as_ref()?);
        let label = field.read(cx).label()?;
        let field = div()
            .w(px(160.))
            .h(px(26.))
            .px_2()
            .py(px(4.))
            .shadow(vec![BoxShadow::new(px(0.), px(0.), color(colors.ring)).spread_radius(px(2.))])
            .rounded_sm()
            .border_1()
            .border_color(color(colors.primary))
            .bg(color(colors.secondary))
            .text_color(color(colors.foreground))
            .child(field.clone());
        let title = div().mb(px(5.5)).text_size(px(11.)).line_height(px(16.5)).text_color(color(colors.muted_foreground)).child(label.clone());
        let name_box = div()
            .id("name-box")
            .debug_selector(|| "name-box".into())
            .key_context("Overlay")
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.end_naming(false, window, cx)))
            .role(Role::Dialog)
            .aria_label(label)
            .occlude()
            .p_2()
            .rounded_xl()
            .border_1()
            .border_color(color(colors.border))
            .bg(color(colors.background))
            .shade(Shade::Large)
            .child(title)
            .child(field);
        Some(gpui::deferred(gpui::anchored().position(at).snap_to_window_with_margin(px(8.)).child(name_box)).with_priority(1))
    }

    fn is_unsaved(&self, path: &str) -> bool {
        self.panes.tabs().any(|tab| tab.unsaved && tab.path.as_deref() == Some(path))
    }

    /// If it is the file in front.
    fn is_front(&self, path: &str) -> bool {
        self.panes.active().and_then(|tab| tab.path.as_deref()) == Some(path)
    }

    /// What a row and a card do: they can be dragged, get what is dragged, and have a menu.
    fn with_file(&self, row: Stateful<Div>, file: &FileEntry, colors: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let (path, is_folder) = (file.path.clone(), file.is_directory);
        let (over, line) = (color(colors.primary.with_alpha(0.05)), color(colors.primary.with_alpha(0.4)));
        let line = vec![BoxShadow::new(px(0.), px(0.), line).spread_radius(px(1.)).inset()];
        row.on_drag(Dragged { path: path.clone(), colors: *colors }, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .when(is_folder, |row| row.drag_over::<Dragged>(move |s, _, _, _| s.bg(over).shadow(line.clone())))
            .on_drop(cx.listener({
                // On a file, it goes beside it.
                let to = if is_folder { path.clone() } else { folder(&path).to_owned() };
                move |this, dragged: &Dragged, window, cx| {
                    cx.stop_propagation();
                    this.move_into(&dragged.path, &to, window, cx);
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                // The row would take the keys from the menu.
                window.prevent_default();
                this.open_row_menu(path.clone(), is_folder, event.position, window, cx);
            }))
    }

    fn file_row(&self, (level, file): Row, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let Some(file) = file else { return self.name_field(None, level, colors, cx) };
        if matches!(self.tree.named_in_row(), Some(Naming::Old { path, .. }) if *path == file.path) {
            return self.name_field(Some(file), level, colors, cx);
        }
        let (open, is_folder, is_front) = (self.is_open(file), file.is_directory, self.is_front(&file.path));
        let several = self.tree.chosen.len() > 1;
        let is_chosen = several && self.tree.chosen.contains(&file.path);
        let selected = if several { is_chosen } else { is_front };
        let at = self.tree.focus.is_focused(window) && self.tree.at.as_ref() == Some(&file.path);
        let unsaved = self.is_unsaved(&file.path);
        let label = if unsaved { format!("{}, {}", file.name, self.texts(cx).get("tabs.unsaved")) } else { file.name.clone() };
        let ink = is_front.then(|| color(colors.primary)).or(is_chosen.then(|| color(colors.foreground)));
        let row = list_row(SharedString::from(file.path.clone()), is_front, colors)
            .debug_selector(|| format!("file-{}", file.name))
            .role(Role::TreeItem)
            .aria_label(label)
            .aria_level(level + 1)
            .aria_selected(selected)
            .when(is_folder, |row| row.aria_expanded(open))
            .when(at, |row| row.aria_active_descendant().shadow(ring(colors)))
            .when(is_chosen && !is_front, |row| row.bg(color(colors.foreground.with_alpha(0.06))).text_color(color(colors.foreground)))
            .tooltip(hint(file.name.clone()));
        let row = row_of(row, level)
            .children(marks(&file.name, is_folder, open, ink, colors))
            .when(unsaved, |row| row.child(div().size(px(6.)).flex_none().rounded_full().bg(color(colors.primary))))
            .child(div().flex_1().min_w_0().truncate().child(file.name.clone()));
        let path = file.path.clone();
        let row = self.with_file(row, file, colors, cx).on_click(cx.listener(move |this, event: &gpui::ClickEvent, window, cx| {
            this.click_row(&path, is_folder, event.modifiers(), window, cx);
        }));
        Some(row.into_any_element())
    }

    /// The files as cards, with their first lines.
    fn file_cards(&self, inside: &str, files: &[FileEntry], at: &mut f32, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let is_new = matches!(self.tree.named_in_row(), Some(Naming::New { inside: here, .. }) if here == inside);
        let mut cards: Vec<AnyElement> = is_new.then(|| self.name_field(None, 0, colors, cx)).flatten().into_iter().collect();
        let view = self.tree.seen.view(window, cx);
        if !cards.is_empty() {
            *at += ROW;
        }
        for (ix, file) in files.iter().enumerate() {
            let from = *at;
            let tall = if file.is_directory { FOLDER_CARD } else { self.tree.heights.borrow().get(&file.path).copied().unwrap_or(FILE_CARD) };
            *at += tall;
            let is_seen = *at > view.start && from < view.end;
            if matches!(self.tree.named_in_row(), Some(Naming::Old { path, .. }) if *path == file.path) {
                cards.extend(self.name_field(Some(file), 0, colors, cx));
                continue;
            }
            if file.is_directory {
                let open = self.is_open(file);
                cards.push(if is_seen { self.folder_card(file, open, colors, cx) } else { empty(tall) });
                if open {
                    cards.extend(self.file_cards(&file.path, file.children.as_deref().unwrap_or_default(), at, colors, window, cx));
                }
            } else if !is_seen {
                cards.push(empty(tall));
            } else {
                cards.push(self.file_card(file, ix + 1 == files.len(), colors, cx));
            }
        }
        cards
    }

    fn folder_card(&self, file: &FileEntry, open: bool, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let card = quiet_button(SharedString::from(file.path.clone()), file.name.clone().into(), colors)
            .debug_selector(|| format!("file-{}", file.name))
            .aria_expanded(open)
            .rounded_none()
            .justify_start()
            .gap_1()
            .w_full()
            .px_3()
            .h(px(26.))
            .text_size(px(12.))
            .child(lit(if open { "chevron-down" } else { "chevron-right" }, 12., colors))
            .child(lit("folder", 14., colors))
            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(file.name.clone()));
        let path = file.path.clone();
        self.with_file(card, file, colors, cx)
            .on_click(cx.listener(move |this, _, window, cx| this.open_row(&path, true, window, cx)))
            .into_any_element()
    }

    fn file_card(&self, file: &FileEntry, is_last: bool, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts(cx);
        let title = paths::title_of(&file.name).to_owned();
        let kind = Path::new(&file.name).extension().map(|kind| format!(".{}", kind.to_string_lossy()).to_uppercase());
        let date = file.modified_at.map(|at| texts.changed_on(at, time::today())).unwrap_or_default();
        let preview = self.tree.previews.get(&file.path).cloned();
        let (is_front, unsaved) = (self.is_front(&file.path), self.is_unsaved(&file.path));
        let label = [Some(file.name.clone()), unsaved.then(|| texts.get("tabs.unsaved").to_string()), Some(date.to_string())];
        let label = label.into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(", ");
        let (hover, ring) = (color(colors.sidebar_accent), ring(colors));
        let quiet = color(colors.muted_foreground);
        let card = div()
            .id(SharedString::from(file.path.clone()))
            .debug_selector(|| format!("file-{}", file.name))
            .role(Role::Button)
            .aria_label(label)
            .aria_selected(is_front)
            .tab_index(0)
            .focus_visible(move |s| s.shadow(ring))
            .w_full()
            .px_3()
            .py(px(10.))
            .cursor_pointer()
            .border_color(color(colors.border))
            .when(!is_last, |card| card.border_b_1())
            .hover(move |s| s.bg(hover))
            .when(is_front, |card| {
                let line = div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(color(colors.primary));
                card.relative().bg(color(colors.primary.with_alpha(0.08))).child(line)
            })
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .mb(px(2.))
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .text_color(quiet)
                    .child(kind.unwrap_or_default())
                    .child(date),
            )
            .child(
                div()
                    .mb(px(2.))
                    .truncate()
                    .text_size(px(13.))
                    .line_height(px(17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title),
            )
            .children(preview.map(|text| div().text_size(px(11.)).line_height(px(15.4)).text_color(quiet).line_clamp(2).text_ellipsis().child(text)));
        let (path, heights, own) = (file.path.clone(), self.tree.heights.clone(), file.path.clone());
        let measure = canvas(
            move |bounds, _, _| {
                heights.borrow_mut().insert(own, bounds.size.height.into());
            },
            |_, (), _, _| {},
        );
        let card = self.with_file(card, file, colors, cx).on_click(cx.listener(move |this, _, window, cx| this.open_row(&path, false, window, cx)));
        div().relative().flex_none().child(card).child(measure.absolute().top_0().left_0().size_full()).into_any_element()
    }

    /// Some files of the settings, one below the other.
    fn shortcuts(&self, key: &'static str, files: Vec<String>, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let files = files.into_iter().enumerate().map(|(ix, path)| {
            let (name, is_front) = (SharedString::from(file_name(&path).to_owned()), self.is_front(&path));
            let (menu, ring) = (path.clone(), ring(colors));
            list_row((key, ix), is_front, colors)
                .debug_selector(|| format!("{key}-{ix}"))
                .role(Role::Button)
                .aria_label(name.clone())
                .tab_index(0)
                .focus_visible(move |s| s.shadow(ring))
                .h(px(24.5))
                .px_2()
                .text_size(px(11.))
                .when(is_front, |row| row.font_weight(FontWeight::MEDIUM))
                .tooltip(hint(path.clone()))
                .child(div().min_w_0().truncate().child(name))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    window.prevent_default();
                    this.open_menu(menu.clone(), false, event.position, window, cx);
                }))
                .on_click(cx.listener(move |this, _, window, cx| this.open(&path, None, window, cx).detach()))
        });
        div().flex().flex_col().gap_0p5().children(files.collect::<Vec<_>>())
    }

    /// The files that the user keeps at hand.
    fn pinned(&self, colors: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let files = cx.global::<Environment>().settings.pinned_files.clone();
        if files.is_empty() {
            return None;
        }
        let (name, quiet) = (self.texts(cx).get("sidebar.pinned"), color(colors.muted_foreground));
        let title = div()
            .flex()
            .items_center()
            .text_size(px(11.))
            .line_height(px(16.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(quiet)
            .gap_1p5()
            .px_2()
            .mb_1p5()
            .child(sized("pin", 10., quiet).with_transformation(Transformation::rotate(radians(std::f32::consts::FRAC_PI_4))))
            .child(capitals(&name));
        let rows = self.shortcuts("sidebar.pinned", files, colors, cx);
        Some(div().id("pinned").role(Role::Group).aria_label(name).px_2().mb_4().child(title).child(rows).into_any_element())
    }

    /// The last files, that the user can put away.
    fn recents(&self, colors: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let files: Vec<String> = cx.global::<Environment>().settings.recent_files.iter().take(RECENT).map(|file| file.path.clone()).collect();
        if files.is_empty() {
            return None;
        }
        let (name, open) = (self.texts(cx).get("sidebar.recent.title"), !self.tree.are_recents_closed);
        let title = quiet_button("recents", name.clone(), colors)
            .debug_selector(|| "recents".to_owned())
            .aria_expanded(open)
            .justify_start()
            .gap_1()
            .w_full()
            .px_1()
            .mb_1()
            .text_size(px(11.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(lit(if open { "chevron-down" } else { "chevron-right" }, 10., colors))
            .child(lit("clock", 10., colors))
            .child(capitals(&name))
            .on_click(cx.listener(|this, _, _, cx| {
                this.tree.are_recents_closed = !this.tree.are_recents_closed;
                cx.notify();
            }));
        let rows = open.then(|| self.shortcuts("sidebar.recent.title", files, colors, cx));
        Some(div().id("recent").role(Role::Group).aria_label(name).px_2().mb_3().child(title).children(rows).into_any_element())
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

    /// The button to show the files as cards, or as a tree.
    pub(crate) fn view_button(&self, colors: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let has_cards = cx.global::<Environment>().settings.sidebar_file_view == SidebarFileView::Card;
        let (picture, key) = if has_cards { ("list", "sidebar.treeView") } else { ("layout-list", "sidebar.cardView") };
        small_icon_button("files-view", (picture, 13.), self.texts(cx).get(key), colors)
            .debug_selector(|| "files-view".to_owned())
            .on_click(cx.listener(move |this, _, _, cx| {
                let view = if has_cards { SidebarFileView::Tree } else { SidebarFileView::Card };
                cx.global_mut::<Environment>().change(|settings| settings.sidebar_file_view = view);
                this.read_files(cx);
                cx.notify();
            }))
    }

    /// What can be done to the open folder.
    fn tools(&self, root: &str, has_cards: bool, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let texts = self.texts(cx);
        let [file, folder, sort, collapse] = ["newFile", "newFolder", "sort", "collapseAll"].map(|key| texts.get(&format!("sidebar.toolbar.{key}")));
        let tool = |id: &'static str, picture, label| small_icon_button(id, (picture, 14.), label, colors).debug_selector(|| id.to_owned());
        let act = |act: Act| {
            let root = root.to_owned();
            cx.listener(move |this, _: &gpui::ClickEvent, window, cx| this.act(act, &root, true, window, cx))
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_end()
            .gap_0p5()
            .px_2()
            .pb_1()
            .child(tool("tree-new-file", "file-plus", file).on_click(act(Act::NewFile)))
            .child(tool("tree-new-folder", "folder-plus", folder).on_click(act(Act::NewFolder)))
            .child(tool("tree-sort", "arrow-down-up", sort).child(self.tree.sort_button.mark()).on_click(cx.listener(|this, _, window, cx| this.open_sort_menu(window, cx))))
            .when(!has_cards, |tools| {
                tools.child(tool("tree-collapse", "chevrons-down-up", collapse).on_click(cx.listener(|this, _, _, cx| {
                    this.expanded.clear();
                    cx.notify();
                })))
            })
    }

    /// The rows of the tree. Only those that are on the screen are made.
    fn tree_part(&self, root: &str, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let files = self.tree.shown.clone();
        let rows = self.tree_rows(&files);
        let seen = self.tree.seen.rows(rows.len(), ROW, window);
        let made: Vec<_> = seen
            .clone()
            .map(|ix| {
                let row = self.file_row(rows[ix], colors, window, cx);
                div().absolute().left_0().right_0().top(px(ROW * ix as f32)).h(px(ROW)).children(row)
            })
            .collect();
        let root = root.to_owned();
        div()
            .id("tree")
            .role(Role::Tree)
            .aria_label(self.texts(cx).get("sidebar.treeLabel"))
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
            .relative()
            .h(px(ROW * rows.len() as f32))
            .child(self.tree.seen.look())
            .children(made)
    }

    /// The folder has nothing in it, or nothing with that name.
    fn no_files(&self, root: &str, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let texts = self.texts(cx);
        if !self.files.is_empty() {
            return div().py_6().child(nothing("no-files", None, texts.get("sidebar.noResults"), colors));
        }
        let (name, root) = (texts.get("sidebar.newFile"), root.to_owned());
        let new = ghost_button("empty-new-file", name.clone(), colors)
            .gap_1p5()
            .px_3()
            .h(px(28.))
            .rounded_xl()
            .text_size(px(12.))
            .child(lit("file-plus", 13., colors))
            .child(name)
            .on_click(cx.listener(move |this, _, window, cx| this.act(Act::NewFile, &root, true, window, cx)));
        let text = nothing("no-files", Some("folder-open"), texts.get("sidebar.emptyFolder"), colors);
        div().flex().flex_col().items_center().gap_3().py_8().child(text).child(new)
    }

    /// The files of the folder, or what to open when there is none.
    pub(crate) fn files_panel(&mut self, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let filter = self.folder.is_some().then(|| self.filter_field(window, cx)).flatten();
        let has_cards = cx.global::<Environment>().settings.sidebar_file_view == SidebarFileView::Card;
        let files = self.tree.shown.clone();
        let texts = self.texts(cx);
        let (open, kind) = (texts.get("sidebar.openFolder"), texts.get("sidebar.binderProject"));
        let scrolls = div()
            .id("files")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pl_1()
            .pr(px(SCROLL_BAR + 4.))
            .pb_2()
            .when(self.folder.is_none(), |all| all.pt_2())
            .children(self.pinned(colors, cx))
            .children(self.recents(colors, cx));
        let panel = div().flex().flex_col().flex_1().min_h_0();
        let menu = self.tree.menu.as_ref().map(|(menu, _)| menu.clone());
        let Some(root) = self.folder.clone() else {
            let button = ghost_button("open-folder", open.clone(), colors)
                .flex_col()
                .gap_2()
                .px_4()
                .py_3()
                .text_size(px(12.))
                .child(lit("folder-open", 28., colors).opacity(0.5))
                .child(open)
                .on_click(cx.listener(|this, _, window, cx| this.ask_folder(window, cx)));
            return panel.child(scrolls.scrolled_by("bar", &self.tree.scroll).hides()).child(div().flex().flex_none().justify_center().px_2().py_3().child(button)).children(menu);
        };
        let project = self.tree.project.clone().filter(|_| !has_cards).map(|title| {
            div()
                .child(div().p_2().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::MEDIUM).text_color(color(colors.primary)).child(title))
                .child(div().px_2().mb_2().text_size(px(12.)).line_height(px(16.)).italic().text_color(color(colors.muted_foreground)).child(kind))
        });
        let is_making = matches!(self.tree.named_in_row(), Some(Naming::New { .. }));
        let below = root.clone();
        let scrolls = scrolls
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                window.prevent_default();
                this.open_menu(below.clone(), true, event.position, window, cx);
            }))
            .children(project)
            .map(|all| match has_cards {
                true => {
                    let cards = self.file_cards(&root, &files, &mut 0., colors, window, cx);
                    all.child(self.tree.seen.hold().child(self.tree.seen.look()).children(cards))
                }
                false => all.child(self.tree_part(&root, colors, window, cx)),
            })
            .when(files.is_empty() && !is_making, |all| all.child(self.no_files(&root, colors, cx)));
        panel
            .children(filter.map(|field| div().flex_none().px_2().pt_2().pb_1().child(search_box(&field, colors, window, cx))))
            .child(self.tools(&root, has_cards, colors, cx))
            .child(scrolls.scrolled_by("bar", &self.tree.scroll).hides())
            .children(menu)
    }

    /// The button to make a manuscript of the folder, under all the panels.
    pub(crate) fn project_button(&self, colors: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.folder.as_ref()?;
        let texts = self.texts(cx);
        let creating = self.tree.project.is_none();
        let name = texts.get(if creating { "project.create.action" } else { "compile.title" });
        let button = ghost_button("project", name.clone(), colors)
            .debug_selector(|| "project".to_owned())
            .w_full()
            .h(px(28.))
            .gap_2()
            .px_3()
            .text_size(px(11.))
            .font_weight(FontWeight::MEDIUM)
            .when(creating, |button| button.tooltip(hint(texts.get("project.create.hint"))))
            .child(lit("book-open", 14., colors).opacity(0.6))
            .child(name)
            .on_click(cx.listener(move |this, _, window, cx| this.compile_project(creating, window, cx)));
        Some(div().flex_none().p_2().border_t_1().border_color(color(colors.border)).child(button).into_any_element())
    }
}

/// The place of a row of the tree.
fn row_of<E: Styled>(row: E, level: usize) -> E {
    row.h(px(ROW)).pl(px(6. + 12. * level as f32)).pr(px(6.)).gap_1().text_size(px(12.))
}

/// What is before the name of a file: if it is open, and what it is. Without an `ink` they follow the pointer.
fn marks(name: &str, is_folder: bool, open: bool, ink: Option<gpui::Hsla>, colors: &Palette) -> [AnyElement; 2] {
    let mark = |picture, size| ink.map_or_else(|| lit(picture, size, colors), |ink| sized(picture, size, ink)).into_any_element();
    if is_folder {
        return [mark(if open { "chevron-down" } else { "chevron-right" }, 12.), mark("folder", 14.)];
    }
    let picture = match files::icon(name) {
        Icon::Document => "file-text",
        Icon::Image => "file-image",
        Icon::Code => "file-code",
        Icon::Table => "file-spreadsheet",
        Icon::Other => "file",
    };
    [div().w(px(12.)).flex_none().into_any_element(), mark(picture, 14.)]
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
