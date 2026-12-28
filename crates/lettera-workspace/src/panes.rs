//! The panes of a window and their tabs, and the preview of a Markdown source beside it.
//!
//! The same document can be open twice, once in each pane: the two tabs are twins, and what is
//! written in one belongs to the other. A source and its rich text are not twins: each has a text of
//! its own, although the file is the same.

use crate::files::is_markdown;
use crate::paths::{file_name, is_in, moved, title_of, UNTITLED};

/// A tab, for as long as it is open. It stays the same when the tab goes from rich text to source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(u64);

/// What a tab shows. The workspace carries it around, and asks it two things only.
pub trait Content: Clone {
    /// If closing it without saving loses nothing.
    fn is_blank(&self) -> bool;
    /// The rich text of this source.
    fn to_rich(&self, path: Option<&str>) -> Self;

    /// The same, with what it is now, for a source that ends its preview. `None` if it has to stay a source.
    fn end_source(&self, path: Option<&str>) -> Option<(Kind, Self)> {
        Some((Kind::Rich, self.to_rich(path)))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Rich,
    Cards,
    Code,
    Image,
    /// What the source in another tab looks like.
    Preview(TabId),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tab<T> {
    id: TabId,
    /// Which document it is, for those that have no file yet.
    document: u64,
    /// `None` for a document that was never saved.
    pub path: Option<String>,
    pub title: String,
    pub unsaved: bool,
    pub kind: Kind,
    pub content: T,
}

impl<T> Tab<T> {
    pub fn id(&self) -> TabId {
        self.id
    }

    /// No file has what is written here any more: it goes on as the document without a file `document`.
    fn leave_file(&mut self, document: u64) {
        let path = self.path.take();
        if let (Some(path), Kind::Code) = (path, self.kind) {
            // A script keeps its whole name: what it is called says what it is.
            self.title = file_name(&path).into();
        }
        self.document = document;
    }

    /// If they show the same document, each in its own way.
    pub fn is_same_document(&self, other: &Self) -> bool {
        match (&self.path, &other.path) {
            (None, None) => self.document == other.document,
            (mine, its) => mine == its,
        }
    }

    pub fn is_twin(&self, other: &Self) -> bool {
        self.kind == other.kind && self.is_same_document(other)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pane<T> {
    tabs: Vec<Tab<T>>,
    active: Option<TabId>,
}

impl<T> Pane<T> {
    const EMPTY: Self = Self { tabs: Vec::new(), active: None };

    pub fn tabs(&self) -> &[Tab<T>] {
        &self.tabs
    }

    pub fn active(&self) -> Option<&Tab<T>> {
        self.tabs.iter().find(|tab| Some(tab.id) == self.active)
    }

    fn position(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|tab| tab.id == id)
    }

    /// Adds a tab at the end, and shows it.
    fn push(&mut self, tab: Tab<T>) {
        self.active = Some(tab.id);
        self.tabs.push(tab);
    }

    /// Takes a tab away. If it was the active one, that after it takes its place, or the last.
    fn remove(&mut self, id: TabId) -> Option<Tab<T>> {
        let at = self.position(id)?;
        let tab = self.tabs.remove(at);
        if self.active == Some(id) {
            self.active = self.tabs.get(at).or(self.tabs.last()).map(|tab| tab.id);
        }
        Some(tab)
    }

    /// Takes away what does not pass; the active tab, if it goes, is the first one then.
    fn retain(&mut self, keep: impl Fn(&Tab<T>) -> bool) {
        self.tabs.retain(keep);
        if self.active().is_none() {
            self.active = self.tabs.first().map(|tab| tab.id);
        }
    }
}

/// How the second pane is placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    Horizontal,
    Vertical,
}

/// What the preview button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PreviewStatus {
    Unavailable,
    /// The active tab can have a preview.
    Available,
    /// The active tab is a source with its preview, or that preview.
    Active { source: TabId, preview: TabId },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Panes<T> {
    panes: [Pane<T>; 2],
    /// The pane with the focus: 0 or 1.
    focused: usize,
    split: Option<Split>,
    /// The share of the first pane.
    ratio: f32,
    next: u64,
}

impl<T: Content> Default for Panes<T> {
    fn default() -> Self {
        Self { panes: [Pane::EMPTY, Pane::EMPTY], focused: 0, split: None, ratio: 0.5, next: 0 }
    }
}

impl<T: Content> Panes<T> {
    pub fn panes(&self) -> &[Pane<T>; 2] {
        &self.panes
    }

    pub fn focused(&self) -> usize {
        self.focused
    }

    pub fn split(&self) -> Option<Split> {
        self.split
    }

    pub fn ratio(&self) -> f32 {
        self.ratio
    }

    /// The tab where the user is.
    pub fn active(&self) -> Option<&Tab<T>> {
        self.panes[self.focused].active()
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab<T>> {
        self.tabs().find(|tab| tab.id == id)
    }

    /// All the tabs, those of the first pane first.
    pub fn tabs(&self) -> impl Iterator<Item = &Tab<T>> {
        self.panes.iter().flat_map(|pane| &pane.tabs)
    }

    fn tabs_mut(&mut self) -> impl Iterator<Item = &mut Tab<T>> {
        self.panes.iter_mut().flat_map(|pane| &mut pane.tabs)
    }

    pub fn pane_of(&self, id: TabId) -> Option<usize> {
        self.panes.iter().position(|pane| pane.position(id).is_some())
    }

    fn new_id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    // Opening.

    /// Opens a new document in the pane with the focus.
    pub fn open_new(&mut self, title: Option<&str>, content: T) -> TabId {
        self.push(self.focused, None, title.unwrap_or(UNTITLED).into(), Kind::Rich, content)
    }

    /// Opens a file that was read, unless meanwhile that pane has it: a double click asks twice.
    pub fn open(&mut self, pane: usize, path: &str, kind: Kind, content: T) -> TabId {
        let pane = pane.min(1);
        match self.show(pane, path) {
            Some(open) => open,
            None => self.push(pane, Some(path.into()), title_of(path).into(), kind, content),
        }
    }

    /// Shows a file in a pane without reading it, if it can: the pane has it, or the other one has
    /// it with changes that are not in the file.
    pub fn show(&mut self, pane: usize, path: &str) -> Option<TabId> {
        let pane = pane.min(1);
        let has_path = |tab: &&Tab<T>| tab.path.as_deref() == Some(path);
        if let Some(id) = self.panes[pane].tabs.iter().find(has_path).map(|tab| tab.id) {
            self.panes[pane].active = Some(id);
            return Some(id);
        }
        let edited = |tab: &&Tab<T>| has_path(tab) && tab.unsaved && matches!(tab.kind, Kind::Rich | Kind::Cards);
        let id = self.panes[1 - pane].tabs.iter().find(edited)?.id;
        self.open_twin(id)
    }

    fn push(&mut self, pane: usize, path: Option<String>, title: String, kind: Kind, content: T) -> TabId {
        let id = TabId(self.new_id());
        let document = self.new_id();
        self.panes[pane].push(Tab { id, document, path, title, unsaved: false, kind, content });
        id
    }

    /// Shows in the other pane the document of a tab, and gives back its tab there.
    pub fn open_twin(&mut self, id: TabId) -> Option<TabId> {
        let from = self.pane_of(id)?;
        let tab = self.tab(id)?.clone();
        let there = self.panes[1 - from].tabs.iter().find(|other| other.is_twin(&tab)).map(|tab| tab.id);
        if there.is_some() {
            self.panes[1 - from].active = there;
            return there;
        }
        let twin = Tab { id: TabId(self.new_id()), ..tab };
        let id = twin.id;
        self.panes[1 - from].push(twin);
        Some(id)
    }

    // Moving around.

    /// Shows a tab in its pane. The focus stays where it is.
    pub fn activate(&mut self, id: TabId) {
        if let Some(pane) = self.pane_of(id) {
            self.panes[pane].active = Some(id);
        }
    }

    pub fn focus(&mut self, pane: usize) {
        self.focused = pane.min(1);
    }

    /// Moves a tab to another place of its pane.
    pub fn reorder(&mut self, pane: usize, from: usize, to: usize) {
        let tabs = &mut self.panes[pane.min(1)].tabs;
        if from < tabs.len() {
            let tab = tabs.remove(from);
            tabs.insert(to.min(tabs.len()), tab);
        }
    }

    /// Moves a tab to the other pane. The focus follows it only if its pane is left empty.
    pub fn move_to_other_pane(&mut self, id: TabId) {
        let Some(from) = self.pane_of(id).filter(|_| self.split.is_some()) else { return };
        if let Some(tab) = self.panes[from].remove(id) {
            self.panes[1 - from].push(tab);
        }
        if self.panes[from].tabs.is_empty() {
            self.focused = 1 - from;
        }
    }

    // The split.

    /// Opens the second pane, with the active document in it, or closes it.
    pub fn toggle_split(&mut self) {
        if self.split.is_some() {
            return self.close_split();
        }
        self.split = Some(Split::Horizontal);
        if let Some(id) = self.panes[0].active {
            self.open_twin(id);
        }
    }

    /// Brings the tabs of the second pane into the first. Previews end: they exist only beside
    /// their source.
    pub fn close_split(&mut self) {
        let previewed = self.previewed();
        // If a preview was in front, its source is now.
        let front = self.panes[0].active().map(|tab| match tab.kind {
            Kind::Preview(source) => source,
            _ => tab.id,
        });
        for pane in &mut self.panes {
            pane.retain(|tab| !matches!(tab.kind, Kind::Preview(_)));
        }
        self.end_previews(&previewed);

        let second = std::mem::replace(&mut self.panes[1], Pane::EMPTY);
        let first = &mut self.panes[0];
        let already = first.tabs.len();
        for tab in second.tabs {
            // The same document once, but never at the price of changes that only this tab has.
            let has = |other: &Tab<T>| {
                other.is_same_document(&tab) && (!tab.unsaved || (other.unsaved && other.is_twin(&tab)))
            };
            if !first.tabs[..already].iter().any(has) {
                first.tabs.push(tab);
            }
        }
        first.active = front.filter(|id| first.position(*id).is_some()).or(first.tabs.first().map(|tab| tab.id));
        self.split = None;
        self.focused = 0;
    }

    pub fn toggle_orientation(&mut self) {
        self.split = self.split.map(|split| match split {
            Split::Horizontal => Split::Vertical,
            Split::Vertical => Split::Horizontal,
        });
    }

    /// Exchanges the two panes, with their widths. The focus follows its tab.
    pub fn swap(&mut self) {
        if self.split.is_some() {
            self.panes.swap(0, 1);
            self.focused = 1 - self.focused;
            self.ratio = 1.0 - self.ratio;
        }
    }

    pub fn set_ratio(&mut self, ratio: f32) {
        self.ratio = ratio.clamp(0.2, 0.8);
    }

    // Closing.

    /// If closing a tab would lose something, and so the user has to be asked. A saved file that was
    /// emptied counts: deleting its text is a change like any other.
    pub fn needs_confirmation(&self, id: TabId) -> bool {
        self.tab(id).is_some_and(|tab| {
            let blank_draft = tab.path.is_none() && tab.kind != Kind::Cards && tab.content.is_blank();
            tab.unsaved && !blank_draft
        })
    }

    /// Closes a tab, with the previews of it. A pane left empty closes the split.
    pub fn close(&mut self, id: TabId) {
        let previewed = self.previewed();
        let previews = self.tabs().filter(|tab| tab.kind == Kind::Preview(id)).map(|tab| tab.id);
        for id in [id].into_iter().chain(previews.collect::<Vec<_>>()) {
            self.remove(id);
        }
        self.end_previews(&previewed);
    }

    fn remove(&mut self, id: TabId) {
        let Some(pane) = self.pane_of(id) else { return };
        self.panes[pane].remove(id);
        if self.panes[pane].tabs.is_empty() && self.split.is_some() {
            self.collapse(1 - pane);
        }
    }

    /// Leaves one pane only.
    fn collapse(&mut self, kept: usize) {
        self.panes.swap(0, kept);
        self.panes[1] = Pane::EMPTY;
        self.split = None;
        self.focused = 0;
    }

    /// Closes the other tabs of a pane. Of a source and its preview, in two panes, both stay, alone.
    pub fn close_others(&mut self, id: TabId) {
        let Some(pane) = self.pane_of(id) else { return };
        let previewed = self.previewed();
        let source = match self.tab(id).map(|tab| tab.kind) {
            Some(Kind::Preview(source)) => self.pane_of(source).map(|pane| (source, pane)),
            _ => None,
        };
        let kept = source.map_or(id, |(source, _)| source);
        if source.is_some_and(|(_, other)| other != pane) {
            for pane in &mut self.panes {
                pane.retain(|tab| tab.id == id || tab.id == kept);
            }
        } else {
            self.panes[pane].retain(|tab| tab.id == kept);
        }
        self.end_previews(&previewed);
    }

    // What is in the tabs.

    /// Changes a tab, and its twin too if `twins`.
    pub fn update(&mut self, id: TabId, twins: bool, change: impl Fn(&mut Tab<T>)) {
        let Some(tab) = self.tab(id) else { return };
        let changed: Vec<TabId> =
            self.tabs().filter(|other| other.id == id || (twins && other.is_twin(tab))).map(|tab| tab.id).collect();
        self.tabs_mut().filter(|tab| changed.contains(&tab.id)).for_each(change);
    }

    /// A document was saved under another name: `change` is what is new in its tab, besides the path.
    /// A document that had no file takes the name in both panes; one that had it leaves its twin
    /// there. Whoever had the new file open sees what was written over it, once in a pane. If they
    /// had changes, though, no file has them any more: they go on as a document without a file.
    pub fn saved_as(&mut self, id: TabId, path: &str, change: impl Fn(&mut Tab<T>)) {
        let Some(source) = self.tab(id).cloned() else { return };
        let is_mine = |tab: &Tab<T>| tab.id == id || source.path.is_none() && tab.is_twin(&source);
        let is_other = |tab: &Tab<T>| tab.path.as_deref() == Some(path) && source.path.as_deref() != Some(path);
        let others: Vec<TabId> = self.tabs().filter(|tab| is_other(tab)).map(|tab| tab.id).collect();
        for tab in self.tabs_mut().filter(|tab| is_mine(tab)) {
            tab.path = Some(path.into());
            tab.title = title_of(path).into();
            change(tab);
        }
        for tab in self.tabs_mut().filter(|tab| tab.kind == Kind::Preview(id)) {
            tab.path = Some(path.into());
            tab.title = title_of(path).into();
        }
        let Some(saved) = self.tab(id).cloned() else { return };

        let edited: Vec<TabId> =
            self.tabs().filter(|tab| tab.unsaved && others.contains(&tab.id)).map(|tab| tab.id).collect();
        let document = self.new_id();
        let mut copies = [TabId(self.new_id()), TabId(self.new_id())].into_iter();
        for pane in &mut self.panes {
            let mut shown = pane.tabs.iter().find(|tab| !others.contains(&tab.id) && tab.is_same_document(&saved)).map(|tab| tab.id);
            for mut tab in std::mem::take(&mut pane.tabs) {
                let source = if let Kind::Preview(source) = tab.kind { source } else { tab.id };
                if edited.contains(&tab.id) || edited.contains(&source) {
                    tab.leave_file(document);
                } else if others.contains(&tab.id) {
                    let was = tab.id;
                    let copy = shown.is_none().then(|| copies.next()).flatten();
                    shown = shown.or(copy);
                    if pane.active == Some(was) {
                        pane.active = shown;
                    }
                    let Some(id) = copy else { continue };
                    // Not the same tab: its editor has another text.
                    tab = Tab { id, ..saved.clone() };
                }
                pane.tabs.push(tab);
            }
        }
    }

    /// A file, or a folder with files in it, is gone: gives the tabs to close. The ones with changes go
    /// on as documents without a file, or the next save would make it again.
    pub fn deleted(&mut self, path: &str) -> Vec<TabId> {
        let gone = |tab: &Tab<T>| tab.path.as_deref().is_some_and(|file| is_in(file, path));
        let edited: Vec<String> = self.tabs().filter(|tab| tab.unsaved && gone(tab)).filter_map(|tab| tab.path.clone()).collect();
        for file in edited {
            let document = self.new_id();
            // Also the twin and the preview.
            for tab in self.tabs_mut().filter(|tab| tab.path.as_deref() == Some(&file)) {
                tab.leave_file(document);
            }
        }
        self.tabs().filter(|tab| gone(tab)).map(|tab| tab.id).collect()
    }

    /// Follows a file, or a folder with files in it, that has a new path.
    pub fn rename(&mut self, old: &str, new: &str) {
        for tab in self.tabs_mut() {
            if let Some(path) = tab.path.as_deref().and_then(|path| moved(path, old, new)) {
                tab.title = title_of(&path).into();
                tab.path = Some(path);
            }
        }
    }

    // The preview.

    pub fn preview_status(&self) -> PreviewStatus {
        let Some(active) = self.active() else { return PreviewStatus::Unavailable };
        let pair = match active.kind {
            Kind::Preview(source) => self.tab(source).map(|source| (source.id, active.id)),
            Kind::Code => {
                self.tabs().find(|tab| tab.kind == Kind::Preview(active.id)).map(|preview| (active.id, preview.id))
            }
            _ => None,
        };
        if let Some((source, preview)) = pair {
            return PreviewStatus::Active { source, preview };
        }
        let is_markdown = active.path.as_deref().map_or(active.kind == Kind::Rich, is_markdown);
        match active.kind {
            Kind::Rich | Kind::Code if is_markdown => PreviewStatus::Available,
            _ => PreviewStatus::Unavailable,
        }
    }

    /// Turns the active tab into its source, given by `source`, with the preview in the other pane.
    /// A tab that is already a source only gets the preview. False if it cannot have one, or if the
    /// user has gone to another tab while the file was read.
    pub fn enter_preview(&mut self, id: TabId, source: impl FnOnce(&Tab<T>) -> T) -> bool {
        if self.preview_status() != PreviewStatus::Available {
            return false;
        }
        let Some(tab) = self.active().filter(|tab| tab.id == id).cloned() else { return false };
        let from = self.focused;
        // The other pane has no other copy of the document, except one with changes of its own.
        self.panes[1 - from].retain(|other| {
            !other.is_same_document(&tab) || (other.unsaved && (tab.kind == Kind::Code || other.kind != tab.kind))
        });
        if tab.kind != Kind::Code {
            let content = source(&tab);
            self.update(id, false, |tab| {
                tab.kind = Kind::Code;
                tab.content = content.clone();
            });
        }
        let preview = Tab { id: TabId(self.new_id()), unsaved: false, kind: Kind::Preview(id), ..tab };
        self.panes[1 - from].push(preview);
        self.split = self.split.or(Some(Split::Horizontal));
        true
    }

    /// Ends the active preview: its source becomes rich text again. `unsaved` says if the file has
    /// not all of the text; a document without a file always has something to save.
    pub fn leave_preview(&mut self, unsaved: bool) {
        let PreviewStatus::Active { source, preview } = self.preview_status() else { return };
        self.update(source, false, |tab| {
            tab.unsaved = unsaved || tab.path.is_none();
            make_rich(tab);
        });
        if let Some(pane) = self.pane_of(preview) {
            self.panes[pane].remove(preview);
        }
        if let Some(pane) = self.pane_of(source) {
            self.panes[pane].active = Some(source);
            self.focused = pane;
            if self.panes[1 - pane].tabs.is_empty() {
                self.collapse(pane);
            }
        }
    }

    /// The sources that have a preview.
    fn previewed(&self) -> Vec<TabId> {
        let source = |tab: &Tab<T>| match tab.kind {
            Kind::Preview(source) => Some(source),
            _ => None,
        };
        self.tabs().filter_map(source).collect()
    }

    /// Makes rich text of the sources that have lost their preview. Not of a file with changes to
    /// save: its text would be rewritten, and nobody asked for that.
    fn end_previews(&mut self, before: &[TabId]) {
        let still = self.previewed();
        for tab in self.tabs_mut() {
            let lost = before.contains(&tab.id) && !still.contains(&tab.id);
            if lost && tab.kind == Kind::Code && (!tab.unsaved || tab.path.is_none()) {
                make_rich(tab);
            }
        }
    }
}

fn make_rich<T: Content>(tab: &mut Tab<T>) {
    if let Some((kind, content)) = tab.content.end_source(tab.path.as_deref()) {
        (tab.kind, tab.content) = (kind, content);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    impl Content for String {
        fn is_blank(&self) -> bool {
            self.is_empty()
        }

        fn to_rich(&self, _path: Option<&str>) -> Self {
            format!("rich {self}")
        }
    }

    /// Opens files, named by their letters, in the two panes; the first of each is active.
    fn panes(first: &str, second: &str) -> Panes<String> {
        let mut panes = Panes::default();
        for (pane, names) in [first, second].into_iter().enumerate() {
            for name in names.chars() {
                panes.open(pane, &format!("/{name}.md"), Kind::Rich, format!("text {name}"));
            }
            panes.panes[pane].active = panes.panes[pane].tabs.first().map(|tab| tab.id);
        }
        panes.split = (!second.is_empty()).then_some(Split::Horizontal);
        panes
    }

    /// The titles of a pane, with a sign after the active one: "a* b".
    fn shown(panes: &Panes<String>, pane: usize) -> String {
        let pane = &panes.panes[pane];
        let titles = pane.tabs.iter().map(|tab| {
            let preview = if matches!(tab.kind, Kind::Preview(_)) { "preview of " } else { "" };
            let code = if tab.kind == Kind::Code { "code of " } else { "" };
            let sign = if pane.active == Some(tab.id) { "*" } else { "" };
            format!("{preview}{code}{}{sign}", tab.title)
        });
        titles.collect::<Vec<_>>().join(" ")
    }

    #[track_caller]
    fn check(panes: &Panes<String>, first: &str, second: &str, focused: usize) {
        assert_eq!([&*shown(panes, 0), &*shown(panes, 1)], [first, second]);
        assert_eq!(panes.focused, focused);
        let mut ids: Vec<u64> = panes.tabs().map(|tab| tab.id.0).collect();
        ids.sort_unstable();
        assert!(ids.windows(2).all(|pair| pair[0] != pair[1]), "{ids:?}");
    }

    fn id(panes: &Panes<String>, pane: usize, at: usize) -> TabId {
        panes.panes[pane].tabs[at].id
    }

    fn write(panes: &mut Panes<String>, id: TabId, text: &str) {
        panes.update(id, true, |tab| {
            tab.content = text.into();
            tab.unsaved = true;
        });
    }

    /// The source of `/a.md` in the first pane, with its preview in the second after `others`.
    fn preview(others: &str) -> Panes<String> {
        let mut panes = panes("a", others);
        assert!(panes.enter_preview(id(&panes, 0, 0), |_| "# A".into()));
        panes
    }

    #[test]
    fn a_split_shows_the_active_document_twice() {
        let mut panes = panes("a", "");
        panes.toggle_split();
        assert_eq!(panes.split(), Some(Split::Horizontal));
        check(&panes, "a*", "a*", 0);
        panes.toggle_split();
        assert_eq!(panes.split(), None);
        check(&panes, "a*", "", 0);

        let mut empty = Panes::<String>::default();
        empty.toggle_split();
        assert_eq!(empty.split(), Some(Split::Horizontal));
        check(&empty, "", "", 0);
    }

    #[test]
    fn closing_the_split_brings_every_document_into_one_pane() {
        let mut both = panes("ab", "ca");
        both.close_split();
        check(&both, "a* b c", "", 0);
        assert_eq!(both.active().unwrap().content, "text a");

        // Documents without a file are the same only when one is the copy of the other.
        let mut drafts = Panes::default();
        drafts.open_new(Some("A"), "a".to_string());
        drafts.toggle_split();
        drafts.focus(1);
        drafts.open_new(Some("B"), "b".into());
        drafts.close_split();
        check(&drafts, "A* B", "", 0);
    }

    #[test]
    fn closing_the_split_never_loses_changes() {
        let mut panes = panes("a", "a");
        let source = id(&panes, 0, 0);
        panes.update(source, false, |tab| tab.kind = Kind::Code);
        let rich = id(&panes, 1, 0);
        write(&mut panes, rich, "changed");
        panes.close_split();
        check(&panes, "code of a* a", "", 0);
        assert_eq!(panes.tab(rich).unwrap().content, "changed");

        // The source had a preview, and becomes rich text like the other: it still has not its text.
        let mut panes = preview("");
        panes.open(1, "/b.md", Kind::Rich, String::new());
        let source = id(&panes, 0, 0);
        let mut other = panes.tab(source).unwrap().clone();
        other.id = TabId(100);
        other.kind = Kind::Rich;
        other.unsaved = true;
        panes.panes[1].push(other);
        panes.close_split();
        check(&panes, "a* b a", "", 0);
    }

    #[test]
    fn the_split_turns_and_its_share_has_limits() {
        let mut panes = panes("a", "b");
        panes.toggle_orientation();
        assert_eq!(panes.split(), Some(Split::Vertical));
        panes.toggle_orientation();
        assert_eq!(panes.split(), Some(Split::Horizontal));
        for (wanted, found) in [(0.7, 0.7), (0.05, 0.2), (0.95, 0.8)] {
            panes.set_ratio(wanted);
            assert_eq!(panes.ratio(), found);
        }
        let mut one = self::panes("a", "");
        one.toggle_orientation();
        assert_eq!(one.split(), None);
    }

    #[test]
    fn the_panes_exchange_their_places() {
        let mut panes = panes("a", "b");
        panes.set_ratio(0.6);
        panes.swap();
        check(&panes, "b*", "a*", 1);
        assert!((panes.ratio() - 0.4).abs() < 1e-6);
        let mut one = self::panes("a", "");
        one.swap();
        check(&one, "a*", "", 0);
    }

    #[test]
    fn the_focus_and_the_active_tabs() {
        let mut panes = panes("ab", "cd");
        panes.focus(1);
        assert_eq!(panes.active().unwrap().title, "c");
        panes.focus(0);
        // In a pane without the focus.
        panes.activate(id(&panes, 1, 1));
        check(&panes, "a* b", "c d*", 0);
        assert_eq!(panes.active().unwrap().title, "a");
        panes.activate(id(&panes, 0, 1));
        assert_eq!(panes.active().unwrap().title, "b");
        panes.activate(TabId(1000));
        check(&panes, "a b*", "c d*", 0);

        let mut empty = self::panes("a", "");
        empty.focus(1);
        assert_eq!(empty.active(), None);
    }

    #[test]
    fn a_tab_moves_to_the_other_pane() {
        let mut panes = panes("ab", "c");
        panes.move_to_other_pane(id(&panes, 0, 1));
        check(&panes, "a*", "c b*", 0);
        panes.move_to_other_pane(TabId(1000));
        check(&panes, "a*", "c b*", 0);
        // The pane stays, empty, and the focus goes with the tab.
        panes.move_to_other_pane(id(&panes, 0, 0));
        check(&panes, "", "c b a*", 1);
        assert!(panes.split().is_some());

        let mut active = self::panes("ab", "c");
        active.move_to_other_pane(id(&active, 0, 0));
        check(&active, "b*", "c a*", 0);

        let mut one = self::panes("a", "");
        one.move_to_other_pane(id(&one, 0, 0));
        check(&one, "a*", "", 0);
    }

    #[test]
    fn tabs_change_their_order() {
        let mut panes = panes("abc", "de");
        panes.reorder(0, 0, 2);
        panes.reorder(1, 0, 1);
        check(&panes, "b c a*", "e d*", 0);
        panes.reorder(0, 7, 0);
        panes.reorder(0, 0, 7);
        check(&panes, "c a* b", "e d*", 0);
    }

    #[test]
    fn closing_the_last_tab_of_a_pane_closes_the_split() {
        for (pane, focused) in [(1, 1), (1, 0), (0, 0)] {
            let mut panes = panes("a", "b");
            panes.focus(focused);
            panes.close(id(&panes, pane, 0));
            assert_eq!(panes.split(), None);
            check(&panes, if pane == 1 { "a*" } else { "b*" }, "", 0);
        }
        let mut panes = panes("abc", "d");
        panes.activate(id(&panes, 0, 1));
        panes.close(id(&panes, 0, 1));
        check(&panes, "a c*", "d*", 0);
        panes.close(id(&panes, 0, 1));
        check(&panes, "a*", "d*", 0);
        assert!(panes.split().is_some());
    }

    #[test]
    fn only_what_would_be_lost_is_asked_about() {
        let mut panes = Panes::default();
        let draft = panes.open_new(None, String::new());
        let file = panes.open(0, "/a.md", Kind::Rich, "text".into());
        assert!(!panes.needs_confirmation(file));
        write(&mut panes, draft, "");
        write(&mut panes, file, "");
        // An emptied file is a change to save, an emptied draft is nothing.
        assert!(panes.needs_confirmation(file) && !panes.needs_confirmation(draft));
        write(&mut panes, draft, "bozza");
        assert!(panes.needs_confirmation(draft));
        assert!(!panes.needs_confirmation(TabId(1000)));
    }

    #[test]
    fn a_file_opens_once_in_a_pane() {
        let mut panes = panes("ab", "");
        let b = panes.open(0, "/b.md", Kind::Rich, "read again".into());
        check(&panes, "a b*", "", 0);
        assert_eq!(panes.tab(b).unwrap().content, "text b");
        assert_eq!(panes.show(0, "/c.md"), None);
        // The other pane has not it, and reads it.
        assert_eq!(panes.show(1, "/a.md"), None);
        // With changes, the text comes from the tab and not from the file.
        write(&mut panes, b, "changed");
        let twin = panes.show(1, "/b.md").unwrap();
        assert_ne!(twin, b);
        assert_eq!(panes.tab(twin).unwrap().content, "changed");
    }

    #[test]
    fn new_documents_have_their_own_text() {
        let mut panes = Panes::default();
        panes.open_new(None, String::new());
        panes.open_new(Some("Relazione"), "importato".into());
        check(&panes, "Untitled Relazione*", "", 0);
        let imported = panes.active().unwrap();
        assert!(!imported.unsaved && imported.path.is_none());
        assert_eq!(panes.panes[0].tabs[0].content, "");
    }

    #[test]
    fn twins_have_the_same_text() {
        let mut panes = Panes::default();
        let draft = panes.open_new(None, "ciao".to_string());
        let other = panes.open_new(None, "altro".into());
        panes.activate(draft);
        panes.toggle_split();
        write(&mut panes, draft, "ciao, come stai?");
        assert_eq!(panes.panes[1].tabs[0].content, "ciao, come stai?");
        assert_eq!(panes.tab(other).unwrap().content, "altro");
        assert!(!panes.tab(other).unwrap().is_twin(panes.tab(draft).unwrap()));

        // A source and the rich text of its file have one each; two sources have the same.
        let mut panes = self::panes("a", "a");
        let source = id(&panes, 0, 0);
        panes.update(source, false, |tab| tab.kind = Kind::Code);
        write(&mut panes, source, "# New");
        assert_eq!(panes.panes[1].tabs[0].content, "text a");
        panes.update(id(&panes, 1, 0), false, |tab| tab.kind = Kind::Code);
        write(&mut panes, source, "# Newer");
        assert_eq!(panes.panes[1].tabs[0].content, "# Newer");
    }

    #[test]
    fn tabs_follow_their_file() {
        let mut panes = panes("ab", "a");
        panes.rename("/a.md", "/docs/alpha.md");
        check(&panes, "alpha* b", "alpha*", 0);
        assert_eq!(panes.active().unwrap().path.as_deref(), Some("/docs/alpha.md"));
        panes.rename("/docs", "/archive");
        assert_eq!(panes.panes[1].tabs[0].path.as_deref(), Some("/archive/alpha.md"));
        assert_eq!(panes.panes[0].tabs[1].path.as_deref(), Some("/b.md"));
        // From the tab itself, with its twin.
        panes.update(id(&panes, 0, 0), true, |tab| tab.title = "Renamed".into());
        check(&panes, "Renamed* b", "Renamed*", 0);
    }

    #[test]
    fn saving_over_an_open_file() {
        let mut panes = panes("ab", "b");
        let (a, old) = (id(&panes, 0, 0), id(&panes, 1, 0));
        write(&mut panes, a, "nuovo");
        panes.saved_as(a, "/b.md", |tab| tab.unsaved = false);
        let seen = |panes: &Panes<String>, pane: usize| -> Vec<_> {
            let of = |tab: &Tab<String>| (tab.path.clone(), tab.content.clone(), tab.unsaved);
            panes.panes()[pane].tabs().iter().map(of).collect()
        };
        let b = (Some("/b.md".to_owned()), "nuovo".to_owned(), false);
        assert_eq!((seen(&panes, 0), seen(&panes, 1)), (vec![b.clone()], vec![b.clone()]));
        assert_ne!(id(&panes, 1, 0), old);
        assert_eq!(panes.panes()[1].active().map(Tab::id), Some(id(&panes, 1, 0)));

        // Changes that only a tab has stay, and in both panes they are one document.
        let mut panes = self::panes("ab", "b");
        let (a, first) = (id(&panes, 0, 0), id(&panes, 0, 1));
        write(&mut panes, first, "mio");
        panes.saved_as(a, "/b.md", |_| {});
        let mine = (None, "mio".to_owned(), true);
        assert_eq!((seen(&panes, 0)[1].clone(), seen(&panes, 1)), (mine.clone(), vec![mine]));
        assert!(panes.panes()[0].tabs()[1].is_twin(&panes.panes()[1].tabs()[0]));
    }

    #[test]
    fn scripts_keep_their_whole_name_and_previews_follow() {
        let mut panes: Panes<String> = Panes::default();
        let note = panes.open(0, "/a.md", Kind::Code, "x".into());
        let script = panes.open(0, "/b.py", Kind::Code, "y".into());
        panes.update(script, false, |tab| tab.unsaved = true);
        panes.activate(note);
        assert!(panes.enter_preview(note, |tab| tab.content.clone()));
        let preview = panes.tabs().find(|tab| tab.kind == Kind::Preview(note)).unwrap().id();
        panes.saved_as(note, "/b.py", |_| {});
        let seen = |id| panes.tab(id).map(|tab| (tab.path.as_deref(), tab.title.as_str())).unwrap();
        assert_eq!(seen(script), (None, "b.py"));
        assert_eq!(seen(preview), (Some("/b.py"), "b"));
    }

    #[test]
    fn a_new_document_takes_its_name_in_both_panes() {
        let mut panes: Panes<String> = Panes::default();
        let id = panes.open_new(None, "x".into());
        panes.toggle_split();
        panes.saved_as(id, "/n.md", |_| {});
        assert!(panes.tabs().count() == 2 && panes.tabs().all(|tab| tab.path.as_deref() == Some("/n.md")));
        panes.saved_as(id, "/m.md", |_| {});
        let paths: Vec<_> = panes.tabs().filter_map(|tab| tab.path.as_deref()).collect();
        assert_eq!(paths, ["/m.md", "/n.md"], "one with a file leaves its twin there");
        let before = panes.clone();
        panes.saved_as(id, "/m.md", |_| {});
        assert_eq!(panes.tabs().collect::<Vec<_>>(), before.tabs().collect::<Vec<_>>(), "over itself nothing changes");
    }

    #[test]
    fn what_can_have_a_preview() {
        let status = |path: Option<&str>, kind| {
            let mut panes = Panes::default();
            match path {
                Some(path) => panes.open(0, path, kind, String::new()),
                None => panes.open_new(None, String::new()),
            };
            panes.preview_status()
        };
        for (path, kind) in [(Some("/a.md"), Kind::Rich), (None, Kind::Rich), (Some("/a.md"), Kind::Code)] {
            assert_eq!(status(path, kind), PreviewStatus::Available, "{path:?} {kind:?}");
        }
        for (path, kind) in
            [("/a.txt", Kind::Rich), ("/a.txt", Kind::Code), ("/a.md", Kind::Cards), ("/a.png", Kind::Image)]
        {
            assert_eq!(status(Some(path), kind), PreviewStatus::Unavailable, "{path} {kind:?}");
        }
        assert_eq!(status(Some("/a.md"), Kind::Preview(TabId(1000))), PreviewStatus::Unavailable);
        assert_eq!(Panes::<String>::default().preview_status(), PreviewStatus::Unavailable);
    }

    #[test]
    fn the_preview_goes_beside_its_source() {
        let mut panes = preview("");
        assert_eq!(panes.split(), Some(Split::Horizontal));
        check(&panes, "code of a*", "preview of a*", 0);
        assert_eq!(panes.active().unwrap().content, "# A");
        // The pair is the same from both sides.
        let pair = PreviewStatus::Active { source: id(&panes, 0, 0), preview: id(&panes, 1, 0) };
        assert_eq!(panes.preview_status(), pair);
        panes.focus(1);
        assert_eq!(panes.preview_status(), pair);
        // Only once.
        assert!(!panes.enter_preview(id(&panes, 0, 0), |_| unreachable!()));

        // The other pane loses its copy of the document, and nothing else.
        check(&preview("ab"), "code of a*", "b preview of a*", 0);
    }

    #[test]
    fn a_source_only_gets_the_preview() {
        let mut panes = panes("a", "a");
        let source = id(&panes, 0, 0);
        panes.update(source, false, |tab| {
            tab.kind = Kind::Code;
            tab.unsaved = true;
        });
        let rich = id(&panes, 1, 0);
        panes.update(rich, false, |tab| tab.unsaved = true);
        assert!(panes.enter_preview(source, |_| unreachable!()));
        // The changes of the rich text are not in the source: it stays.
        check(&panes, "code of a*", "a preview of a*", 0);
        assert!(panes.tab(source).unwrap().unsaved);
    }

    #[test]
    fn a_preview_does_not_throw_away_an_unsaved_source() {
        let mut panes = panes("a", "a");
        let source = id(&panes, 1, 0);
        panes.update(source, false, |tab| {
            tab.kind = Kind::Code;
            tab.unsaved = true;
            tab.content = "# Mine".into();
        });
        assert!(panes.enter_preview(id(&panes, 0, 0), |_| "# A".into()));
        check(&panes, "code of a*", "code of a preview of a*", 0);
        assert_eq!(panes.tab(source).unwrap().content, "# Mine");
    }

    #[test]
    fn whoever_went_to_another_tab_is_left_there() {
        let mut panes = panes("ab", "");
        let a = id(&panes, 0, 0);
        panes.activate(id(&panes, 0, 1));
        assert!(!panes.enter_preview(a, |_| "# A".into()));
        check(&panes, "a b*", "", 0);
    }

    #[test]
    fn leaving_the_preview_brings_the_rich_text_back() {
        let mut panes = preview("");
        let source = id(&panes, 0, 0);
        write(&mut panes, source, "# New");
        panes.focus(1);
        panes.leave_preview(false);
        check(&panes, "a*", "", 0);
        assert_eq!(panes.split(), None);
        let rich = panes.active().unwrap();
        assert_eq!((&*rich.content, rich.unsaved), ("rich # New", false));
        assert_eq!(panes.preview_status(), PreviewStatus::Available);
        // And in again. Now more is written while the file is saved.
        assert!(panes.enter_preview(source, |_| "# New".into()));
        panes.leave_preview(true);
        assert!(panes.active().unwrap().unsaved);

        // With other tabs beside the preview, the split stays.
        let mut panes = preview("b");
        panes.focus(1);
        panes.leave_preview(false);
        check(&panes, "a*", "b*", 0);
        assert!(panes.split().is_some());

        // From the second pane, what is left goes to the first.
        let mut panes = preview("");
        panes.swap();
        panes.leave_preview(false);
        check(&panes, "a*", "", 0);
    }

    #[test]
    fn a_document_without_a_file_has_a_preview_too() {
        let mut panes = Panes::default();
        let draft = panes.open_new(None, "text".to_string());
        panes.update(draft, false, |tab| tab.unsaved = true);
        panes.toggle_split();
        panes.focus(1);
        panes.open_new(Some("Other"), String::new());
        panes.focus(0);
        assert!(panes.enter_preview(draft, |tab| format!("# {}", tab.content)));
        check(&panes, "code of Untitled*", "Other preview of Untitled*", 0);
        assert!(panes.active().unwrap().unsaved);
        panes.leave_preview(false);
        assert!(panes.active().unwrap().unsaved);
        assert_eq!(panes.active().unwrap().content, "rich # text");
    }

    #[test]
    fn closing_the_preview_brings_the_rich_text_back() {
        let mut panes = preview("");
        panes.close(id(&panes, 1, 0));
        check(&panes, "a*", "", 0);
        assert_eq!(panes.active().unwrap().content, "rich # A");

        let mut panes = preview("b");
        panes.close(id(&panes, 1, 1));
        check(&panes, "a*", "b*", 0);

        // A file with changes to save stays a source: it can have the preview again.
        let mut panes = preview("");
        let source = id(&panes, 0, 0);
        write(&mut panes, source, "# New");
        panes.close(id(&panes, 1, 0));
        check(&panes, "code of a*", "", 0);
        assert_eq!(panes.preview_status(), PreviewStatus::Available);

        // Not a document without a file, which is unsaved in any case.
        let mut panes = Panes::default();
        let draft = panes.open_new(None, "text".to_string());
        panes.enter_preview(draft, |_| "# New".into());
        write(&mut panes, draft, "# New");
        panes.close(id(&panes, 1, 0));
        check(&panes, "Untitled*", "", 0);
        assert!(panes.active().unwrap().unsaved);
    }

    #[test]
    fn closing_the_source_closes_its_preview() {
        let mut panes = preview("");
        panes.close(id(&panes, 0, 0));
        check(&panes, "", "", 0);
        assert_eq!(panes.split(), None);

        let mut panes = preview("b");
        panes.close(id(&panes, 0, 0));
        check(&panes, "b*", "", 0);
    }

    #[test]
    fn closing_the_split_ends_the_preview() {
        let mut panes = preview("b");
        panes.close_split();
        check(&panes, "a* b", "", 0);

        let mut panes = preview("");
        let source = id(&panes, 0, 0);
        write(&mut panes, source, "# New");
        panes.close_split();
        check(&panes, "code of a*", "", 0);
        assert_eq!(panes.active().unwrap().content, "# New");

        // The preview in front leaves its place to the source.
        let mut panes = preview("b");
        panes.swap();
        panes.activate(id(&panes, 0, 1));
        panes.close_split();
        check(&panes, "b a*", "", 0);
    }

    #[test]
    fn closing_the_other_tabs() {
        let mut panes = preview("b");
        panes.focus(1);
        panes.close_others(id(&panes, 1, 0));
        check(&panes, "a*", "b*", 1);

        // The source, or the preview: the pair stays.
        for of_preview in [false, true] {
            let mut panes = preview("b");
            panes.open(0, "/c.md", Kind::Rich, String::new());
            let kept = if of_preview { id(&panes, 1, 1) } else { id(&panes, 0, 0) };
            panes.close_others(kept);
            check(&panes, "code of a*", if of_preview { "preview of a*" } else { "b preview of a*" }, 0);
        }
    }
}
