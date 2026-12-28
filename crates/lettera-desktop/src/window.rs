//! What a window does: its tabs, their files, the session. How it looks is in `ui.rs`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::lock::Mutex;
use gpui::{AnyWindowHandle, 
    AsyncWindowContext, Context, Entity, FocusHandle, Focusable, PathPromptOptions, PromptButton,
    PromptLevel, Resource, SharedString, Subscription, Task, WeakEntity, Window, prelude::*, px,
};
use lettera_config::settings::Settings;
use lettera_disk::{DAMAGED_COPY, FileEntry, READ_ONLY_FILE};
use lettera_doc::{Node, Typing};
use lettera_editor::{EditorEvent, EditorView};
use lettera_formats::import::Warning;
use lettera_lang::count::{self, Counts};
use lettera_lang::frequency::{self, Frequency};
use lettera_lang::language;
use lettera_model::Value;
use lettera_project::session::{self, PaneTabs, SplitMode, TabRef};
use lettera_theme::Palette;
use crate::ui::Seen;
use crate::motion::{Fading, Slide};
use crate::preview::Following;
use crate::versions::{self, Versions};
use lettera_workspace::files::{Language, OpenKind, open_kind};
use lettera_workspace::panes::{Kind, Panes, Split, Tab, TabId};
use lettera_workspace::paths::{self, extension, file_name, folder};

use crate::cards::CardsView;
use crate::document::{Document, modified};
use crate::export::{self, Format};
use crate::files::Tree;
use crate::find::{Closed, FindPanel};
use crate::look;
use crate::modes::{self, Modes};
use crate::news::{self, NewsPanel};
use crate::shortcuts_panel::{self, ShortcutsPanel};
use crate::templates::{self, Templates};
use crate::welcome::{self, Welcome};
use crate::notices::{self, Mood, Notice, Remedy};
use crate::palette::{self, Choice, CommandPalette, Entry};
use crate::recent;
use crate::recovery::{self, Kept};
use crate::compile::CompilePanel;
use crate::restore::{self, Was};
use crate::search::{Chosen as Place, SearchPanel};
use crate::side::{Heading, Panel, View, outline};
use crate::start_screen::{Chosen, StartScreen};
use crate::status_bar::Bar;
use crate::mixer::Mixer;
use crate::pomodoro::PomodoroPanel;
use crate::format_bar::FormatBar;
use crate::synonyms::SynonymsPanel;
use crate::texts::Texts;
use crate::{Environment, Start, print, snippets, sound, spelling, sync, web, writing};

/// The words before and after some edits.
fn counted((before, after): &(Node, Node)) -> (usize, usize) {
    (count::words(&before.to_model()), count::words(&after.to_model()))
}

/// Who writes without ever stopping is saved this often.
const LONGEST_WAIT: Duration = Duration::from_secs(30);
/// How long after a change the words are counted, and the session is written.
const PAUSE: Duration = Duration::from_millis(300);
/// How much of a document without a file a crash can take away.
const ASIDE: Duration = Duration::from_secs(2);
/// A save that failed is tried again this often: the disk can be back, and nobody types.
const AGAIN: Duration = Duration::from_secs(10);

/// The editor of a tab. The document is in the tab: an editor is made when the tab is shown.
pub(crate) struct Shown {
    pub(crate) view: Entity<EditorView>,
    _events: Subscription,
}

/// A save that waits for a pause in the typing.
struct Waiting {
    since: Instant,
    _save: Task<()>,
}

/// What the status bar says of the active document.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Status {
    pub counts: Option<Counts>,
    pub line: usize,
    pub column: usize,
    pub cursor: usize,
    /// The words and the characters that are selected.
    pub selected: (usize, usize),
}

pub struct LetteraWindow {
    pub(crate) panes: Panes<Document>,
    pub(crate) shown: HashMap<TabId, Shown>,
    /// Those of the tabs that are decks of cards: they have an editor for each card.
    pub(crate) decks: HashMap<TabId, (Entity<CardsView>, Subscription)>,
    waiting: HashMap<TabId, Waiting>,
    /// The tabs whose file could not be written the last time.
    failed: HashSet<TabId>,
    trying_again: Option<Task<()>>,
    pub(crate) previews: HashMap<TabId, Following>,
    /// A document is becoming its source, or the other way round.
    pub(crate) switching: bool,
    /// One save at a time, so that the last text is the last to be written.
    pub(crate) turn: Arc<Mutex<()>>,
    pub(crate) saving: usize,
    pub(crate) bar: Bar,
    /// The questions that are on the screen: a key pressed twice does not ask twice.
    asking: HashSet<Option<TabId>>,
    pub(crate) notices: Vec<Notice>,
    pub(crate) holds_notices: bool,
    pub(crate) folder: Option<String>,
    pub(crate) files: Rc<Vec<FileEntry>>,
    pub(crate) expanded: HashSet<String>,
    pub(crate) tree: Tree,
    pub(crate) sidebar_open: bool,
    pub(crate) slide: Slide,
    /// The panels over the window, and the one over the documents.
    pub(crate) fading: Fading,
    pub(crate) fading_find: Fading,
    pub(crate) modes: Modes,
    /// The files of another program that are over the window.
    pub(crate) dragged: Option<gpui::ExternalPaths>,
    pub(crate) panel: Panel,
    /// What the panel of the statistics shows.
    pub(crate) view: View,
    /// The panels and the views, for the arrows.
    /// If the last active document was a deck of cards.
    pub(crate) was_deck: bool,
    pub(crate) panel_focus: [FocusHandle; 7],
    pub(crate) view_focus: [FocusHandle; 4],
    pub(crate) search: Option<(Entity<SearchPanel>, Subscription)>,
    pub(crate) outline: Vec<Heading>,
    pub(crate) outline_seen: Seen,
    /// The headings whose parts are not shown.
    pub(crate) collapsed: HashSet<String>,
    pub(crate) frequency: Option<Frequency>,
    /// The documents before the words that are not counted yet, and with them.
    written: HashMap<TabId, (Node, Node)>,
    pub(crate) restoring: bool,
    /// The files to open when that is done.
    to_open: Vec<String>,
    pub(crate) status: Status,
    counting: Option<Task<()>>,
    remembering: Option<Task<()>>,
    /// The user threw away what is not saved, and the window is going: nothing is written any more.
    leaving: bool,
    /// The tabs for which the user is being asked whether to write over another file.
    overwriting: HashSet<TabId>,
    /// The copies of the documents without a file, that come back if the app ends without asking.
    recovered: Vec<PathBuf>,
    /// Which documents they are.
    aside: Vec<TabId>,
    putting_aside: Option<Task<()>>,
    /// The tabs that the keyboard can reach.
    pub(crate) tab_focus: HashMap<TabId, FocusHandle>,
    /// The tab that is getting another name, and the field for it.
    pub(crate) variable: Option<crate::variables::Field>,
    pub(crate) renaming: Option<(TabId, Entity<EditorView>, [Subscription; 2])>,
    start_screen: Option<(Entity<StartScreen>, Subscription)>,
    pub(crate) find: Option<(Entity<FindPanel>, Subscription)>,
    pub(crate) palette: Option<(Entity<CommandPalette>, Subscription)>,
    pub(crate) format: Entity<FormatBar>,
    pub(crate) synonyms: Option<(Entity<SynonymsPanel>, Subscription)>,
    pub(crate) mixer: Option<(Entity<Mixer>, Subscription)>,
    pub(crate) pomodoro: Option<(Entity<PomodoroPanel>, Subscription)>,
    /// What a screen reader hears of something that was done.
    pub(crate) said: SharedString,
    pub(crate) versions: Versions,
    pub(crate) news: Option<(Entity<NewsPanel>, Subscription)>,
    pub(crate) shortcuts: Option<(Entity<ShortcutsPanel>, Subscription)>,
    pub(crate) templates: Option<(Entity<Templates>, Subscription)>,
    pub(crate) welcome: Option<(Entity<Welcome>, Subscription)>,
    pub(crate) picture_dialog: Option<(Entity<crate::picture_dialog::PictureDialog>, Subscription)>,
    pub(crate) picture_fields: Option<crate::picture_edit::Fields>,
    /// The picture to cut, that is being read.
    pub(crate) picture_opening: Option<Task<()>>,
    pub(crate) compile: Option<(Entity<CompilePanel>, Subscription)>,
    /// The colors on the screen: at the hours of the user they change by themselves.
    palette_now: Palette,
    /// Where the keys go when there is no document.
    pub(crate) focus: FocusHandle,
    _watching: [Subscription; 3],
}

/// The answer to «there are changes that are not in the file».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answer {
    Save,
    Discard,
    Cancel,
}

impl Focusable for LetteraWindow {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl LetteraWindow {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.should_close(window, cx)).unwrap_or(true)
        });
        let active = cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                crate::spelling::ask_again(cx);
                this.look_at_the_disk(window, cx);
                // The user may come back from the settings of the system.
                let now = crate::abbreviations::of_the_system();
                if cx.global::<Environment>().abbreviations != now {
                    cx.global_mut::<Environment>().abbreviations = now;
                    this.restyle(window, cx);
                }
            } else {
                sound::forget_keys(cx);
                this.save_shown(window, cx);
                this.keep_statistics(cx);
            }
        });
        let light = cx.observe_window_appearance(window, |this, window, cx| this.restyle(window, cx));
        cx.observe_global::<crate::pomodoro::Timer>(|_, cx| cx.notify()).detach();
        versions::follow(cx).detach();
        let quit = cx.on_app_quit(|this, cx| {
            this.rescue(cx);
            std::future::ready(())
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(30)).await;
                let looked = this.update_in(cx, |this, window, cx| {
                    if look::palette(window, cx) != this.palette_now {
                        this.settings_changed(false, window, cx);
                    }
                });
                if looked.is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(60)).await;
                if this.update(cx, |this, cx| this.keep_statistics(cx)).is_err() {
                    return;
                }
            }
        })
        .detach();
        Self {
            panes: Panes::default(),
            shown: HashMap::new(),
            decks: HashMap::new(),
            waiting: HashMap::new(),
            failed: HashSet::new(),
            trying_again: None,
            previews: HashMap::new(),
            switching: false,
            turn: Arc::default(),
            saving: 0,
            bar: Bar::default(),
            asking: HashSet::new(),
            notices: Vec::new(),
            holds_notices: false,
            folder: None,
            files: Rc::default(),
            expanded: HashSet::new(),
            tree: Tree::new(cx),
            sidebar_open: false,
            slide: Slide::default(),
            fading: Fading::default(),
            fading_find: Fading::default(),
            modes: Modes::default(),
            dragged: None,
            panel: Panel::Files,
            was_deck: false,
            view: View::Today,
            panel_focus: std::array::from_fn(|_| cx.focus_handle()),
            view_focus: std::array::from_fn(|_| cx.focus_handle()),
            search: None,
            outline: Vec::new(),
            collapsed: HashSet::new(),
            outline_seen: Seen::new(gpui::ScrollHandle::new(), cx),
            frequency: None,
            written: HashMap::new(),
            restoring: false,
            to_open: Vec::new(),
            status: Status::default(),
            counting: None,
            remembering: None,
            leaving: false,
            overwriting: HashSet::new(),
            recovered: Vec::new(),
            aside: Vec::new(),
            putting_aside: None,
            tab_focus: HashMap::new(),
            variable: None,
            renaming: None,
            start_screen: None,
            find: None,
            palette: None,
            format: cx.new(FormatBar::new),
            synonyms: None,
            mixer: None,
            pomodoro: None,
            said: SharedString::default(),
            versions: Versions::default(),
            news: None,
            shortcuts: None,
            templates: None,
            welcome: None,
            picture_dialog: None,
            picture_fields: None,
            picture_opening: None,
            compile: None,
            palette_now: look::palette(window, cx),
            focus,
            _watching: [active, light, quit],
        }
    }

    pub(crate) fn texts<'a>(&self, cx: &'a Context<Self>) -> &'a Texts {
        &cx.global::<Environment>().texts
    }

    // The editors.

    /// The editor of a tab, made now if it is the first time that it is shown.
    pub(crate) fn view(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<EditorView>> {
        if let Some(shown) = self.shown.get(&id) {
            return Some(shown.view.clone());
        }
        if let Some(cards) = self.cards(id, window, cx) {
            return Some(cards.read(cx).view().clone());
        }
        let tab = self.panes.tab(id).filter(|tab| tab.kind != Kind::Image)?;
        let (doc, folder) = (tab.content.doc.clone(), home(tab).map(str::to_owned));
        let plain = tab.content.is_plain();
        let is_preview = matches!(tab.kind, Kind::Preview(_));
        let preview = is_preview.then(|| self.texts(cx).get("markdownPreview.label"));
        let syntax = syntax(tab);
        let style = self.page_style(plain, window, cx);
        let settings = &cx.global::<Environment>().settings;
        let (typing, split) = (typing(settings), settings.mermaid_split_view);
        let snippets = if plain || is_preview { Vec::new() } else { snippets::for_the_editor(cx) };
        let (hints, is_page) = (hints(cx), self.modes.is_page());
        let spelling = if plain || is_preview { None } else { spelling::for_the_editor(cx) };
        let view = cx.new(|cx| {
            if plain {
                let mut view = EditorView::plain(doc, "  ", style, window, cx);
                view.set_syntax(syntax, cx);
                return view;
            }
            let mut view = EditorView::new(doc, style, window, cx);
            view.set_typing(typing);
            view.set_slash(!is_preview);
            view.set_abbreviations(cx.global::<Environment>().abbreviations.clone());
            view.set_split_diagrams(split, cx);
            view.set_snippets(snippets);
            view.set_spelling(spelling, cx);
            view.set_hints(hints);
            view.set_grips((!is_page).then_some(crate::format_bar::paint_sign as lettera_editor::PaintSign), cx);
            show_pictures(&mut view, folder, cx);
            if let Some(label) = preview {
                view.set_read_only(label);
            }
            view
        });
        view.update(cx, |view, cx| self.modes.give(view, is_preview, cx));
        let events = cx.subscribe_in(&view, window, move |this, view, event, window, cx| match event {
            EditorEvent::Changed => {
                let doc = view.read(cx).editor().state().doc().clone();
                this.changed(id, doc, window, cx);
            }
            event => this.editor_asks(id, view, event, window, cx),
        });
        self.shown.insert(id, Shown { view: view.clone(), _events: events });
        Some(view)
    }

    /// What an editor needs from the window, besides keeping what is written.
    pub(crate) fn editor_asks(&mut self, id: TabId, view: &Entity<EditorView>, event: &EditorEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            EditorEvent::Selected => self.place(cx),
            EditorEvent::Formula(pos) => {
                let (pos, view) = (*pos, Some(view.clone()));
                self.format.update(cx, |bar, cx| {
                    bar.look_at(view, cx);
                    bar.edit_formula(pos, window, cx);
                });
            }
            EditorEvent::Variable(pos) => self.edit_variable(id, *pos, window, cx),
            EditorEvent::CodeCopied => {
                self.said = self.texts(cx).get("code.copied");
                cx.notify();
            }
            EditorEvent::LinkHovered => cx.notify(),
            EditorEvent::OpenLink(link) => self.open_link(id, link, window, cx),
            EditorEvent::Pictures(pictures, place) => self.add_pictures(id, pictures.clone(), *place, window, cx),
            EditorEvent::Slash(at) => {
                self.palette = None;
                self.open_palette("", Some(*at), window, cx);
            }
            // Who sees it does not need to be told.
            EditorEvent::BlockMoved(_) if !window.is_a11y_active() => {}
            EditorEvent::BlockMoved(place) => {
                let texts = &cx.global::<Environment>().texts;
                let text = match place {
                    Some((place, count)) => texts.get("blockHandle.moved").replace("{{position}}", &place.to_string()).replace("{{total}}", &count.to_string()).into(),
                    None => texts.get("blockHandle.cannotMove"),
                };
                self.notify(Mood::Plain, "block", text, None, None, cx);
            }
            EditorEvent::BlockMenu(at) => {
                let (at, view) = (*at, Some(view.clone()));
                self.format.update(cx, |bar, cx| {
                    bar.look_at(view, cx);
                    bar.turn_into(crate::popup::Place::Below(at), window, cx);
                });
            }
            EditorEvent::Changed | EditorEvent::Measured | EditorEvent::Submitted => {}
        }
    }

    fn page_style(&self, plain: bool, window: &Window, cx: &gpui::App) -> lettera_editor::Style {
        let colors = self.page_palette(window, cx);
        if self.modes.is_page() && !plain { look::page_style(&colors, cx) } else { look::style(plain, &colors, cx) }
    }

    pub(crate) fn give_modes(&self, cx: &mut Context<Self>) {
        for (id, shown) in &self.shown {
            let is_preview = self.panes.tab(*id).is_some_and(|tab| matches!(tab.kind, Kind::Preview(_)));
            shown.view.update(cx, |view, cx| self.modes.give(view, is_preview, cx));
        }
    }

    /// The editor of the tab in front.
    pub(crate) fn active_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<EditorView>> {
        let id = self.panes.active().map(Tab::id)?;
        self.view(id, window, cx)
    }

    /// The editor of a tab, if it was made.
    pub(crate) fn shown_view(&self, id: TabId, cx: &gpui::App) -> Option<Entity<EditorView>> {
        let card = || self.decks.get(&id).map(|(cards, _)| cards.read(cx).view().clone());
        self.shown.get(&id).map(|shown| shown.view.clone()).or_else(card)
    }

    /// The user changed the document of a tab.
    fn changed(&mut self, id: TabId, doc: Node, window: &mut Window, cx: &mut Context<Self>) {
        self.replaced(id, |tab| tab.content.doc = doc.clone(), &doc, window, cx);
    }

    /// `change` puts in a tab what the user wrote, and `doc` is the document then.
    pub(crate) fn replaced(
        &mut self,
        id: TabId,
        change: impl Fn(&mut Tab<Document>),
        doc: &Node,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(tab) = self.panes.tab(id).filter(|tab| !tab.content.is_plain()) {
            self.written.entry(id).or_insert_with(|| (tab.content.doc.clone(), doc.clone())).1 = doc.clone();
            writing::active(cx);
        }
        self.panes.update(id, true, |tab| {
            change(tab);
            tab.unsaved = true;
        });
        self.follow(Some(id), window, cx);
        self.render_previews(window, cx);
        self.unsaved_changed(window);
        self.save_later(id, window, cx);
        self.count(cx);
        self.place(cx);
    }

    /// Brings the editors up to date with the documents, except the one that is ahead.
    pub(crate) fn follow(&mut self, ahead: Option<TabId>, window: &mut Window, cx: &mut Context<Self>) {
        for (id, shown) in &self.shown {
            let Some(tab) = self.panes.tab(*id).filter(|_| Some(*id) != ahead) else { continue };
            if !shown.view.read(cx).editor().state().doc().is_same(&tab.content.doc) {
                shown.view.update(cx, |view, cx| view.follow(&tab.content.doc, window, cx));
            }
        }
        for (id, (cards, _)) in &self.decks {
            if let Some(deck) = self.panes.tab(*id).filter(|_| Some(*id) != ahead).and_then(|tab| tab.content.deck.as_ref()) {
                cards.update(cx, |cards, cx| cards.follow(deck, window, cx));
            }
        }
    }

    pub(crate) fn restyle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let colors = look::palette(window, cx);
        let styles = [false, true].map(|plain| self.page_style(plain, window, cx));
        // On the page alone there is only the text.
        let is_page = self.modes.is_page();
        for shown in self.shown.values() {
            shown.view.update(cx, |view, cx| {
                view.set_style(styles[usize::from(view.editor().is_plain())].clone(), cx);
                view.set_grips((!is_page).then_some(crate::format_bar::paint_sign as lettera_editor::PaintSign), cx);
            });
        }
        for (cards, _) in self.decks.values() {
            cards.update(cx, |cards, cx| cards.restyle(window, cx));
        }
        if let Some((find, _)) = &self.find {
            find.update(cx, |find, cx| find.restyle(window, cx));
        }
        if let Some((screen, _)) = &self.start_screen {
            screen.update(cx, |screen, cx| screen.restyle(window, cx));
        }
        if let Some((search, _)) = &self.search {
            search.update(cx, |search, cx| search.restyle(window, cx));
        }
        if let Some((compile, _)) = &self.compile {
            compile.update(cx, |compile, cx| compile.restyle(window, cx));
        }
        if let Some(fields) = &self.picture_fields {
            fields.restyle(window, cx);
        }
        self.tree.restyle(window, cx);
        self.palette_now = colors;
        cx.notify();
    }

    /// Someone changed the settings, here or in another window.
    pub(crate) fn settings_changed(&mut self, new_language: bool, window: &mut Window, cx: &mut Context<Self>) {
        if new_language {
            // They have some words of their own.
            (self.start_screen, self.search) = (None, None);
            self.tree = Tree::new(cx);
        }
        // The automatic save can be on again, or be sooner.
        self.waiting.clear();
        self.save_forgotten(window, cx);
        let settings = &cx.global::<Environment>().settings;
        let (typing, split) = (typing(settings), settings.mermaid_split_view);
        let (snippets, hints) = (snippets::for_the_editor(cx), hints(cx));
        let spelling = spelling::for_the_editor(cx);
        for shown in self.shown.values() {
            shown.view.update(cx, |view, cx| {
                view.set_typing(typing);
                view.set_abbreviations(cx.global::<Environment>().abbreviations.clone());
                view.set_split_diagrams(split, cx);
                if !view.editor().is_plain() {
                    view.set_snippets(snippets.clone());
                    view.set_spelling(spelling.clone().filter(|_| view.can_write()), cx);
                    view.set_hints(hints.clone());
                }
            });
        }
        for (cards, _) in self.decks.values() {
            cards.update(cx, |cards, cx| cards.equip(cx));
        }
        self.give_modes(cx);
        self.restyle(window, cx);
        if let Some((panel, _)) = &self.welcome {
            panel.update(cx, |panel, cx| panel.settings_changed(new_language, window, cx));
        }
    }

    /// Takes away the panels over the documents.
    fn uncover(&mut self) {
        (self.palette, self.compile, self.shortcuts) = (None, None, None);
        (self.news, self.welcome, self.templates) = (None, None, None);
    }

    /// Opens all the keys.
    pub fn show_shortcuts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover();
        let panel = ShortcutsPanel::new(cx);
        let events = cx.subscribe_in(&panel, window, |this, _, _: &shortcuts_panel::Closed, window, cx| {
            this.shortcuts = None;
            this.give_keys(window, cx);
            cx.notify();
        });
        self.shortcuts = Some((panel, events));
        self.give_keys(window, cx);
        cx.notify();
    }

    /// Opens the documents that one can start from.
    pub fn show_templates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover();
        let panel = Templates::new(cx);
        let events = cx.subscribe_in(&panel, window, |this, _, templates::Chosen(text), window, cx| {
            this.templates = None;
            if let Some(text) = text {
                this.new_document_with(text, window, cx);
            }
            this.give_keys(window, cx);
            cx.notify();
        });
        self.templates = Some((panel, events));
        self.give_keys(window, cx);
        cx.notify();
    }

    /// Opens what is new.
    pub fn show_news(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.uncover();
        let panel = NewsPanel::new(cx);
        let events = cx.subscribe_in(&panel, window, |this, _, _: &news::Closed, window, cx| {
            this.news = None;
            this.give_keys(window, cx);
            cx.notify();
        });
        self.news = Some((panel, events));
        self.give_keys(window, cx);
        cx.notify();
    }

    /// Opens the first settings, with a sheet to try them on.
    pub fn show_welcome(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(panel) = Welcome::new(window, cx) else { return };
        self.uncover();
        let events = cx.subscribe_in(&panel, window, |this, _, _: &welcome::Done, window, cx| {
            this.welcome = None;
            this.give_keys(window, cx);
            cx.notify();
        });
        self.welcome = Some((panel, events));
        self.give_keys(window, cx);
        cx.notify();
    }

    /// Puts back a file from a backup, after asking in the window that `asks`. A document that had no file opens as a new one.
    pub(crate) fn restore_file(&mut self, file: restore::File, date: &str, asks: AnyWindowHandle, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let Was::At(path) = file.was else {
            let read = std::fs::read_to_string(&file.copy).map_err(|error| error.to_string());
            let text = match read.and_then(|text| Document::parse(&text)) {
                Ok(document) => {
                    let id = self.panes.open_new(Some(&file.title), document);
                    self.panes.update(id, false, |tab| (tab.kind, tab.unsaved) = (tab.content.kind(), true));
                    self.tabs_changed(window, cx);
                    "settings.saving.scratchOpened"
                }
                Err(_) => "settings.saving.restoreFailed",
            };
            let mood = Mood::of(text == "settings.saving.scratchOpened");
            let text = self.texts(cx).get(text);
            crate::settings_panel::tell(text.clone(), cx);
            return self.notify(mood, "backups", text, Some(file.title.into()), None, cx);
        };
        let name = file_name(&path).to_owned();
        let question = texts.with("settings.saving.restoreConfirm", "name", &name).replace("{{date}}", date);
        let buttons = [PromptButton::ok(texts.get("settings.saving.restore")), PromptButton::cancel(texts.get("common.cancel"))];
        // The window of the documents can be the one that asks, that is busy.
        let answer = if asks == window.window_handle() {
            window.prompt(PromptLevel::Warning, &question, None, &buttons, cx)
        } else {
            let Ok(answer) = asks.update(cx, |_, window, cx| window.prompt(PromptLevel::Warning, &question, None, &buttons, cx)) else { return };
            answer
        };
        let turn = self.turn.clone();
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            // Not while a save writes the same file.
            let turn = turn.lock().await;
            let restored = cx.background_spawn({
                let path = path.clone();
                async move { lettera_disk::restore(&file.copy, Path::new(&path), file.size) }
            });
            let restored = restored.await;
            this.update_in(cx, |this, window, cx| {
                let texts = this.texts(cx);
                let (text, detail) = match &restored {
                    Ok(()) => ("settings.saving.restored", name.into()),
                    Err(error) if error == DAMAGED_COPY => ("settings.saving.restoreFailed", texts.get("settings.saving.damagedCopy")),
                    Err(error) if error == READ_ONLY_FILE => {
                        ("settings.saving.restoreFailed", texts.with("settings.saving.protectedFile", "name", &name))
                    }
                    Err(_) => ("settings.saving.restoreFailed", name.into()),
                };
                let text = texts.get(text);
                crate::settings_panel::tell(format!("{text}: {detail}").into(), cx);
                this.notify(Mood::of(restored.is_ok()), "backups", text, Some(detail), None, cx);
                if restored.is_ok() {
                    // A save that waits for its turn has nothing more to write.
                    for id in this.tabs_of(&path) {
                        this.panes.update(id, false, |tab| tab.unsaved = false);
                    }
                    sync::saved(&path, cx);
                    this.reload(path, true, window, cx);
                    this.read_files(cx);
                }
            })
            .ok();
            drop(turn);
        })
        .detach();
    }

    /// Puts a version in the document of a tab, after asking. The text of now becomes a version too.
    pub(crate) fn take_back(&mut self, id: TabId, version: PathBuf, date: &str, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let question = texts.with("versions.restoreConfirm", "date", date);
        let buttons = [PromptButton::ok(texts.get("versions.restore")), PromptButton::cancel(texts.get("common.cancel"))];
        let answer = window.prompt(PromptLevel::Warning, &question, None, &buttons, cx);
        cx.spawn_in(window, async move |this, cx| {
            if answer.await != Ok(0) {
                return;
            }
            let Ok(Some((path, now, plain))) = this.read_with(cx, |this, _| {
                let tab = this.panes.tab(id)?;
                Some((tab.path.clone()?, tab.content.to_text().ok()?, tab.content.is_plain()))
            }) else {
                return;
            };
            let text = cx.background_spawn(versions::take_back(version, now)).await;
            let document = text.and_then(|text| if plain { Document::plain(&text) } else { Document::of(&path, &text) });
            this.update_in(cx, |this, window, cx| {
                let shown = document.ok().filter(|document| this.put(id, document, window, cx));
                let texts = this.texts(cx);
                let (text, detail) = match shown {
                    Some(_) => (texts.get("versions.restored"), Some(texts.get("versions.restoredDesc"))),
                    None => (texts.get("versions.restoreFailed"), None),
                };
                this.notify(Mood::of(detail.is_some()), "versions", text, detail, None, cx);
            })
            .ok();
        })
        .detach();
    }

    /// Puts another text in a tab, as the user could: it can be undone, and is to be saved.
    pub(crate) fn put(&mut self, id: TabId, document: &Document, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if document.deck.is_some() || self.panes.tab(id).is_some_and(|tab| tab.content.deck.is_some()) {
            self.become_document(id, document, true, window, cx);
            return true;
        }
        let Some(view) = self.view(id, window, cx) else { return false };
        view.update(cx, |view, cx| view.replace_document(&document.doc, window, cx));
        let done = view.read(cx).editor().state().doc() == &document.doc;
        if done {
            self.panes.update(id, true, |tab| {
                tab.content.frontmatter.clone_from(&document.frontmatter);
                tab.unsaved = true;
            });
            self.save_later(id, window, cx);
            self.unsaved_changed(window);
        }
        done
    }

    /// After the tabs changed: forgets those that are gone, gives the keys to the active one.
    pub(crate) fn tabs_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.texts_changed(window, cx);
        self.give_keys(window, cx);
    }

    /// As [`Self::tabs_changed`], when it was not the user: the keys stay where they are.
    fn texts_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A document that became its source has another editor.
        self.shown.retain(|id, shown| {
            let plain = shown.view.read(cx).editor().is_plain();
            self.panes.tab(*id).is_some_and(|tab| tab.content.is_plain() == plain && tab.content.deck.is_none())
        });
        self.decks.retain(|id, _| self.panes.tab(*id).is_some_and(|tab| tab.content.deck.is_some()));
        self.waiting.retain(|id, _| self.panes.tab(*id).is_some());
        self.failed.retain(|id| self.panes.tab(*id).is_some());
        self.aside_changed(cx);
        self.follow_the_deck();
        self.tab_focus.retain(|id, _| self.panes.tab(*id).is_some());
        for id in self.panes.tabs().map(Tab::id) {
            self.tab_focus.entry(id).or_insert_with(|| cx.focus_handle());
        }
        self.renaming.take_if(|(id, ..)| self.panes.tab(*id).is_none());
        let active = self.panes.active().map(Tab::id);
        let view = active.and_then(|id| self.view(id, window, cx));
        if self.panes.active().is_some() {
            self.start_screen = None;
        }
        self.names_changed(window, cx);
        self.follow(None, window, cx);
        self.render_previews(window, cx);
        // After the editors have the text of now, that may come from the disk.
        if let Some((find, _)) = &self.find {
            find.update(cx, |find, cx| find.look_in(view, window, cx));
        }
        self.unsaved_changed(window);
        self.save_forgotten(window, cx);
        self.status = Status::default();
        (self.outline, self.frequency) = (Vec::new(), None);
        self.count(cx);
        self.place(cx);
    }

    /// Saves later the tabs whose wait went away, with a twin or with other settings.
    fn save_forgotten(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let forgotten: Vec<TabId> =
            self.panes.tabs().filter(|tab| tab.unsaved && !self.waiting.contains_key(&tab.id())).map(Tab::id).collect();
        for id in forgotten {
            self.save_later(id, window, cx);
        }
    }

    /// The keys go to what is in front.
    pub(crate) fn give_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.panes.active().and_then(|tab| self.shown_view(tab.id(), cx));
        let focus = if let Some((palette, _)) = &self.palette {
            palette.focus_handle(cx)
        } else if let Some((dialog, _)) = &self.picture_dialog {
            dialog.focus_handle(cx)
        } else if let Some((news, _)) = &self.news {
            news.focus_handle(cx)
        } else if let Some((shortcuts, _)) = &self.shortcuts {
            shortcuts.focus_handle(cx)
        } else if let Some((welcome, _)) = &self.welcome {
            welcome.focus_handle(cx)
        } else if let Some((templates, _)) = &self.templates {
            templates.focus_handle(cx)
        } else if let Some((compile, _)) = &self.compile {
            compile.focus_handle(cx)
        } else if let Some((cards, _)) = self.panes.active().and_then(|tab| self.decks.get(&tab.id())) {
            cards.focus_handle(cx)
        } else {
            shown.map_or_else(|| self.focus.clone(), |view| view.focus_handle(cx))
        };
        window.focus(&focus, cx);
    }

    /// If there is a panel over the documents: what is typed is not for them.
    pub(crate) fn is_covered(&self) -> bool {
        self.news.is_some() || self.shortcuts.is_some() || self.welcome.is_some() || self.templates.is_some() || self.compile.is_some() || self.picture_dialog.is_some()
    }

    /// Opens the panel to find, or goes back to it.
    pub fn open_find(&mut self, replacing: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        let Some(view) = self.panes.active().map(Tab::id).and_then(|id| self.view(id, window, cx)) else { return };
        if self.find.is_none()
            && let Some(find) = FindPanel::new(replacing, window, cx)
        {
            let events = cx.subscribe_in(&find, window, |this, _, _: &Closed, window, cx| {
                this.find = None;
                this.give_keys(window, cx);
                cx.notify();
            });
            self.find = Some((find, events));
        }
        if let Some((find, _)) = &self.find {
            find.update(cx, |find, cx| {
                find.look_in(Some(view), window, cx);
                find.open(replacing, window, cx);
            });
        }
        cx.notify();
    }

    // The palette.

    /// Opens the palette with a text in it, or closes it.
    pub fn toggle_palette(&mut self, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.open_palette(query, None, window, cx);
    }

    /// The same, beside the cursor if a slash in the text asked for it.
    fn open_palette(&mut self, query: &str, slash: Option<gpui::Bounds<gpui::Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette.take().is_none() {
            let entries = self.entries(window, cx);
            if let Some(palette) = CommandPalette::new(entries, query, slash, window, cx) {
                let events = cx.subscribe_in(&palette, window, |this, _, choice, window, cx| this.chosen(choice, window, cx));
                self.palette = Some((palette, events));
            }
        }
        self.give_keys(window, cx);
        cx.notify();
    }

    fn entries(&self, window: &Window, cx: &Context<Self>) -> Vec<Entry> {
        let active = self.panes.active();
        let rich = active.is_some_and(|tab| matches!(tab.kind, Kind::Rich | Kind::Cards));
        let texts = self.texts(cx);
        let shown = active.and_then(|tab| self.shown_view(tab.id(), cx));
        let in_table = rich && shown.is_some_and(|shown| crate::tables::table_of(shown.read(cx)).is_some());
        let there = (active.is_some(), self.panes.split().is_some(), in_table);
        let mut entries = palette::commands(rich, there, self.panes.preview_status(), texts, window);
        let category = texts.get("start.recent");
        let file = |label: String, keywords: Vec<String>, choice| Entry {
            icon: "file-text",
            label: label.into(),
            category: category.clone(),
            keywords,
            shortcut: None,
            choice,
        };
        let tabs = self.panes.panes()[self.panes.focused()].tabs();
        entries.extend(tabs.iter().map(|tab| {
            let path = tab.path.clone().unwrap_or_default();
            file(tab.title.clone(), vec![path, "tab".into(), "open".into()], Choice::Tab(tab.id()))
        }));
        let recent = cx.global::<Environment>().settings.recent_files.iter();
        entries.extend(recent.filter(|recent| tabs.iter().all(|tab| tab.path.as_ref() != Some(&recent.path))).map(|recent| {
            let name = recent.name.clone().unwrap_or_else(|| file_name(&recent.path).to_owned());
            file(name, vec![recent.path.clone(), "recent".into()], Choice::File(recent.path.clone()))
        }));
        entries
    }

    fn chosen(&mut self, choice: &Choice, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
        self.give_keys(window, cx);
        cx.notify();
        match choice {
            Choice::Command(action) => window.dispatch_action(action.boxed_clone(), cx),
            Choice::Tab(id) => self.activate(self.panes.focused(), *id, window, cx),
            Choice::File(path) => self.open(path, None, window, cx).detach(),
            Choice::Line(line) => {
                if let Some(shown) = self.panes.active().and_then(|tab| self.shown_view(tab.id(), cx)) {
                    shown.update(cx, |view, cx| view.go_to_line(*line, window, cx));
                }
            }
            Choice::Nothing => {}
        }
    }

    /// The dot in the red button of macOS.
    fn unsaved_changed(&self, window: &mut Window) {
        window.set_window_edited(!self.unsaved().is_empty());
    }

    /// The tabs that closing would lose.
    fn unsaved(&self) -> Vec<TabId> {
        self.panes.tabs().map(Tab::id).filter(|id| self.panes.needs_confirmation(*id)).collect()
    }

    /// The panel to search in the folder, made the first time that it is shown.
    pub(crate) fn search_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<SearchPanel>> {
        if self.search.is_none() {
            let panel = SearchPanel::new(window, cx)?;
            let events = cx.subscribe_in(&panel, window, |this, _, place: &Place, window, cx| {
                this.go_to_hit(place.clone(), window, cx);
            });
            self.search = Some((panel, events));
        }
        let (panel, _) = self.search.as_ref()?;
        panel.update(cx, |panel, cx| panel.look_in(self.folder.as_deref(), window, cx));
        Some(panel.clone())
    }

    /// Opens the search in the folder.
    pub fn search_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        self.open_panel(Panel::Search, cx);
        if let Some(panel) = self.search_panel(window, cx) {
            panel.update(cx, |panel, cx| panel.take_keys(window, cx));
        }
    }

    /// Opens the file of a hit, where the hit is.
    fn go_to_hit(&mut self, place: Place, window: &mut Window, cx: &mut Context<Self>) {
        let opened = self.open(&place.hit.path, None, window, cx);
        cx.spawn_in(window, async move |this, cx| {
            opened.await;
            this.update_in(cx, |this, window, cx| {
                let Some(tab) = this.panes.active().filter(|tab| tab.path.as_deref() == Some(place.hit.path.as_str())) else { return };
                let (id, doc) = (tab.id(), tab.content.doc.clone());
                let found = place.query.find_near(&doc, &place.hit.before, &place.hit.after, place.skip);
                if let Some((anchor, head)) = found {
                    this.select_in(id, anchor, head, window, cx);
                }
                this.give_keys(window, cx);
            })
            .ok();
        })
        .detach();
    }

    // The status bar.

    /// Counts the words, out of the way of who is typing.
    pub(crate) fn count(&mut self, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.active().filter(|tab| !tab.content.is_plain()) else { return };
        let (id, doc) = (tab.id(), tab.content.doc.clone());
        self.counting = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            let Ok((written, frequent)) = this.read_with(cx, |this, _| {
                (this.written.clone(), this.sidebar_open && (this.panel, this.view) == (Panel::Statistics, View::Words))
            }) else {
                return;
            };
            let (counts, headings, frequency, words, language) = cx
                .background_spawn(async move {
                    let model = doc.to_model();
                    let frequency = frequent.then(|| frequency::analyze(&frequency::plain_text(&model), 2));
                    let words: Vec<_> = written.into_iter().map(|(id, pair)| (id, counted(&pair), pair.1)).collect();
                    let language = language::detect(&language::document_sample(&model));
                    (count::document(&model), outline(&doc), frequency, words, language)
                })
                .await;
            this.update(cx, |this, cx| {
                for (id, (before, after), doc) in words {
                    writing::written(before, after, cx);
                    // What came in the meantime is for the next time.
                    if this.written.get_mut(&id).is_some_and(|pair| {
                        pair.0 = doc;
                        pair.0.is_same(&pair.1)
                    }) {
                        this.written.remove(&id);
                    }
                }
                if this.panes.active().is_some_and(|tab| tab.id() == id) {
                    this.status.counts = Some(counts);
                    (this.outline, this.frequency) = (headings, frequency);
                    if let Some(language) = language {
                        modes::detected(language, cx);
                    }
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    /// Puts what was written in the statistics of the day, and in their file.
    pub(crate) fn keep_statistics(&mut self, cx: &mut Context<Self>) {
        // The words that are being counted are among these.
        if self.counting.take().is_some() {
            self.count(cx);
        }
        for (_, pair) in self.written.drain() {
            let (before, after) = counted(&pair);
            writing::written(before, after, cx);
        }
        let file = self.panes.active().and_then(|tab| tab.path.clone());
        writing::keep(file.as_deref(), cx);
    }

    /// Finds the line and the column of the cursor.
    pub(crate) fn place(&mut self, cx: &mut Context<Self>) {
        let shown = self.panes.active().and_then(|tab| self.shown_view(tab.id(), cx));
        if let Some(shown) = shown {
            let state = shown.read(cx).editor().state();
            (self.status.line, self.status.column) = state.line_and_column();
            let (from, to) = state.selection().range(state.doc());
            let deck = self.panes.active().and_then(|tab| self.decks.get(&tab.id()));
            self.status.cursor = from + deck.map_or(0, |(cards, _)| cards.read(cx).start(cx));
            let words = |text: String| text.split_whitespace().count();
            self.status.selected = if from == to { (0, 0) } else { (words(state.doc().text_between(from, to, " ")), to - from) };
        }
        cx.notify();
    }

    // The messages.

    pub(crate) fn notify(
        &mut self,
        mood: Mood,
        key: &str,
        text: SharedString,
        detail: Option<SharedString>,
        button: Option<(SharedString, Remedy)>,
        cx: &mut Context<Self>,
    ) {
        self.dismiss(key, cx);
        let end = Self::end_of(key.to_owned(), notices::duration(mood, button.is_some()), cx);
        self.notices.push(Notice { mood, key: key.to_owned(), text, detail, button, other: None, end });
    }

    /// The same, with something to decide: it stays until the user chooses one of the two, or closes it.
    fn offer(&mut self, key: &str, (text, detail): (SharedString, SharedString), [button, other]: [(SharedString, Remedy); 2], cx: &mut Context<Self>) {
        self.dismiss(key, cx);
        let (button, other) = (Some(button), Some(other));
        self.notices.push(Notice { mood: Mood::Careful, key: key.to_owned(), text, detail: Some(detail), button, other, end: Task::ready(()) });
    }

    fn end_of(key: String, wait: Duration, cx: &Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| this.dismiss(&key, cx)).ok();
        })
    }

    /// Under the mouse the notices are all in sight, and none goes away.
    pub(crate) fn hold_notices(&mut self, hold: bool, cx: &mut Context<Self>) {
        self.holds_notices = hold;
        for notice in self.notices.iter_mut().filter(|notice| notice.other.is_none()) {
            let wait = notices::duration(notice.mood, notice.button.is_some());
            notice.end = if hold { Task::ready(()) } else { Self::end_of(notice.key.clone(), wait, cx) };
        }
        cx.notify();
    }

    pub(crate) fn dismiss(&mut self, key: &str, cx: &mut Context<Self>) {
        self.notices.retain(|notice| notice.key != key);
        // Without them, there is nothing that tells when the mouse leaves.
        self.holds_notices &= !self.notices.is_empty();
        cx.notify();
    }

    pub(crate) fn remedy(&mut self, key: &str, remedy: &Remedy, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss(key, cx);
        match remedy {
            Remedy::Reload(path) => self.reload(path.clone(), true, window, cx),
            Remedy::Keep(path) => {
                self.keep_what_is_there(path.clone(), cx).detach();
                self.know_the_date(path);
            }
            Remedy::CreateProject => self.compile_project(true, window, cx),
            Remedy::Repair(path) => self.write_repaired(path.clone(), window, cx),
            Remedy::Move { from, to } => {
                let failed = ("fileMenu.moveFailed", file_name(from).to_owned());
                self.relocate(from.clone(), to.clone(), failed, false, window, cx);
            },
        }
    }

    fn report(&mut self, error: &str, path: &str, cx: &mut Context<Self>) {
        let key = match error {
            READ_ONLY_FILE => "save.readOnly",
            "UNMAPPABLE_CHARACTER" => "code.unmappableCharacter",
            _ => "save.failed",
        };
        let encoding = self.panes.tabs().find(|tab| tab.path.as_deref() == Some(path));
        let encoding = encoding.and_then(|tab| tab.content.old_encoding()).unwrap_or("UTF-8");
        let text = self.texts(cx).with(key, "name", file_name(path)).replace("{{encoding}}", encoding).into();
        self.notify(Mood::Bad, &format!("save:{path}"), text, None, None, cx);
    }

    // The names.

    /// Lets the user write another name for a tab: the one with the keys, or the active one. A
    /// document with no file has none to change.
    pub fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_covered() {
            return;
        }
        let focused = self.tab_focus.iter().find(|(_, focus)| focus.is_focused(window)).map(|(id, _)| *id);
        if let Some(id) = focused.or(self.panes.active().map(Tab::id)) {
            self.rename_tab(id, window, cx);
        }
    }

    pub(crate) fn rename_tab(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.tab(id).filter(|tab| tab.path.is_some()) else { return };
        let Ok(doc) = lettera_doc::plain::document(&tab.title) else { return };
        let style = palette::field_style(&look::palette(window, cx), px(12.), cx);
        let label = self.texts(cx).get("tabs.renameLabel");
        let field = cx.new(|cx| EditorView::field(doc, label, "", style, window, cx));
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| {
            if matches!(event, EditorEvent::Submitted) {
                this.end_rename(true, window, cx);
            }
        });
        let focus = field.focus_handle(cx);
        window.focus(&focus, cx);
        let blur = cx.on_blur(&focus, window, |this, window, cx| this.end_rename(true, window, cx));
        self.renaming = Some((id, field, [events, blur]));
        cx.notify();
    }

    /// The user wrote the name, or gave up.
    pub(crate) fn end_rename(&mut self, wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, field, _)) = self.renaming.take() else { return };
        cx.notify();
        if field.focus_handle(cx).is_focused(window) {
            self.give_keys(window, cx);
        }
        let name = field.read(cx).text().trim().to_owned();
        let Some(tab) = self.panes.tab(id).filter(|tab| wanted && !name.is_empty() && name != tab.title) else { return };
        let Some(old) = tab.path.clone() else { return };
        let new = paths::renamed(&old, &name);
        self.relocate(old, new, ("fileMenu.renameFailed", name), false, window, cx);
    }

    /// What the window says of the document in front, outside of it.
    pub(crate) fn names_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (id, shown) in &self.shown {
            let tab = self.panes.tab(*id);
            let syntax = tab.filter(|tab| tab.content.is_plain()).and_then(syntax);
            shown.view.update(cx, |view, cx| {
                view.set_syntax(syntax, cx);
                view.set_name(tab.map_or(String::new(), |tab| tab.title.clone()));
            });
        }
        self.variables_changed(cx);
        let title = self.panes.active().map_or("Lettera".into(), |tab| format!("{} — Lettera", tab.title));
        window.set_window_title(&title);
        window.set_document_path(self.panes.active().and_then(|tab| tab.path.as_deref()).map(Path::new));
        self.remember_later(cx);
        cx.notify();
    }

    // Opening.

    /// The screen of a window with no documents.
    pub(crate) fn start_screen(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<StartScreen>> {
        if self.start_screen.is_none() {
            let screen = StartScreen::new(window, cx)?;
            let events = cx.subscribe_in(&screen, window, |this, _, Chosen(path), window, cx| {
                this.open(path, None, window, cx).detach();
            });
            self.start_screen = Some((screen, events));
        }
        self.start_screen.as_ref().map(|(screen, _)| screen.clone())
    }

    pub fn start(&mut self, start: Start, window: &mut Window, cx: &mut Context<Self>) {
        match start {
            Start::Session => {
                self.restore(window, cx);
                if !self.restoring && self.panes.active().is_none() {
                    self.blank_sheet(window, cx);
                }
            }
            Start::Empty => {}
            Start::New => self.new_document(window, cx),
            Start::Ask => self.ask_file(window, cx),
            // After those of the last time, or these would take the place of the one in front.
            Start::Files(files) if self.restoring => self.to_open.extend(files),
            Start::Files(files) => cx
                .spawn_in(window, async move |this, cx| {
                    for path in files {
                        let opened = this.update_in(cx, |this, window, cx| {
                            if Path::new(&path).is_dir() {
                                this.open_folder(path, cx);
                                return Task::ready(());
                            }
                            this.open(&path, None, window, cx)
                        });
                        if let Ok(opened) = opened {
                            opened.await;
                        }
                    }
                })
                .detach(),
        }
    }

    /// With nothing to show, some want to write at once.
    fn blank_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if cx.global::<Environment>().settings.skip_start_screen {
            self.new_document(window, cx);
        }
    }

    pub fn new_document(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.new_document_with("", window, cx);
    }

    /// A new document that has already some text, in Markdown.
    fn new_document_with(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Ok(document) = Document::parse(text) {
            let title = self.texts(cx).get("editor.untitled");
            self.panes.open_new(Some(&title), document);
            self.tabs_changed(window, cx);
        }
    }

    /// Opens a file in a pane, or in the one with the focus.
    pub fn open(&mut self, path: &str, pane: Option<usize>, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        let pane = pane.unwrap_or(self.panes.focused());
        if self.panes.show(pane, path).is_some() {
            self.panes.focus(pane);
            self.tabs_changed(window, cx);
            return Task::ready(());
        }
        let path = path.to_owned();
        if open_kind(&path) == OpenKind::Import {
            return self.import(path, pane, window, cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            let read = cx.background_spawn({
                let path = path.clone();
                async move { Document::read(&path).map(|document| (document, Document::repaired(&path).is_some())) }
            });
            let read = read.await;
            this.update_in(cx, |this, window, cx| match read {
                Ok((document, is_escaped)) => {
                    if is_escaped {
                        let texts = this.texts(cx);
                        let (text, about) = (texts.get("repair.detected"), texts.get("repair.detectedDesc"));
                        let button = (texts.get("repair.createClean"), Remedy::Repair(path.clone()));
                        this.notify(Mood::Careful, &format!("open:{path}"), text, Some(about), Some(button), cx);
                    }
                    this.panes.open(pane, &path, document.kind(), document);
                    this.panes.focus(pane);
                    cx.global_mut::<Environment>().change(|settings| recent::add(settings, &path, recent::now()));
                    // With a chapter comes its project.
                    if let Some(project) = crate::manuscript::project_of(folder(&path)).filter(|_| this.folder.is_none()) {
                        this.sidebar_open = true;
                        this.open_folder(project.to_string_lossy().into_owned(), cx);
                    }
                    this.tabs_changed(window, cx);
                }
                Err(error) => this.cannot_open(&path, &error, cx),
            })
            .ok();
        })
    }

    /// Writes a copy of a file without its unwanted escapes, next to it, and opens it.
    fn write_repaired(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let written = cx.background_spawn(async move {
                let text = Document::repaired(&path).ok_or("there is nothing to repair")?;
                let base = Path::new(folder(&path)).join(paths::title_of(&path));
                let base = base.to_string_lossy();
                // Not over an older one, that the user may have changed.
                let names = (1..).map(|n| if n == 1 { format!("{base}_clean.md") } else { format!("{base}_clean {n}.md") });
                let name = names.into_iter().find(|name| !Path::new(name).exists()).unwrap_or_default();
                lettera_disk::atomic_write(Path::new(&name), text.as_bytes())?;
                Ok::<_, String>(name)
            });
            let written = written.await;
            this.update_in(cx, |this, window, cx| {
                let key = if written.is_ok() { "repair.created" } else { "repair.failed" };
                let text = this.texts(cx).get(key);
                this.notify(Mood::of(written.is_ok()), "repair", text, written.as_ref().err().map(|error| error.clone().into()), None, cx);
                if let Ok(name) = written {
                    sync::saved(&name, cx);
                    this.read_files(cx);
                    this.open(&name, None, window, cx).detach();
                }
            })
            .ok();
        })
        .detach();
    }

    /// Opens a new document with what is in a file of another format.
    fn import(&mut self, path: String, pane: usize, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            let read = cx.background_spawn({
                let path = path.clone();
                async move { Document::import(&path) }
            });
            let read = read.await;
            this.update_in(cx, |this, window, cx| match read {
                Ok((document, warnings)) => {
                    this.panes.focus(pane);
                    this.panes.open_new(Some(paths::title_of(&path)), document);
                    let texts = this.texts(cx);
                    let lost: Vec<_> = warnings.iter().map(|warning| lost(warning, texts).to_string()).collect();
                    let text = match lost.is_empty() {
                        true => texts.get("import.success"),
                        false => texts.with("import.warnings", "list", &lost.join(", ")),
                    };
                    let mood = if lost.is_empty() { Mood::Good } else { Mood::Careful };
                    this.notify(mood, &format!("open:{path}"), text, Some(file_name(&path).to_owned().into()), None, cx);
                    this.tabs_changed(window, cx);
                    this.read_files(cx);
                }
                Err(error) => this.cannot_open(&path, &error, cx),
            })
            .ok();
        })
    }

    pub(crate) fn cannot_open(&mut self, path: &str, error: &str, cx: &mut Context<Self>) {
        let text = self.texts(cx).get(match error {
            "BINARY_FILE" => "code.binaryFile",
            "FILE_TOO_LARGE" => "import.fileTooLarge",
            "ENCRYPTED" => "import.encrypted",
            _ if open_kind(path) == OpenKind::Import => "import.error",
            _ => "code.openFailed",
        });
        self.notify(Mood::Bad, &format!("open:{path}"), text, Some(file_name(path).to_owned().into()), None, cx);
    }

    pub fn ask_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            for path in paths {
                let opened = this.update_in(cx, |this, window, cx| this.open(&path.to_string_lossy(), None, window, cx));
                if let Ok(opened) = opened {
                    opened.await;
                }
            }
        })
        .detach();
    }

    pub fn ask_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let Some(folder) = paths.first().map(|path| path.to_string_lossy().into_owned()) else { return };
            this.update(cx, |this, cx| {
                this.sidebar_open = true;
                this.open_folder(folder, cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn open_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        if self.folder.as_ref() != Some(&folder) {
            self.set_files(Vec::new(), cx);
            self.expanded.clear();
            self.tree.is_new = true;
        }
        self.folder = Some(folder);
        self.read_files(cx);
        self.remember_later(cx);
        cx.notify();
    }

    fn open_link(&mut self, id: TabId, link: &str, window: &mut Window, cx: &mut Context<Self>) {
        if ["https:", "http:", "mailto:"].iter().any(|scheme| link.starts_with(scheme)) {
            return cx.open_url(link);
        }
        // Another file, beside this one.
        let from = self.panes.tab(id).and_then(|tab| tab.path.as_deref()).map(folder);
        if let Some(path) = from.map(|from| Path::new(from).join(link)).filter(|path| path.is_file()) {
            self.open(&path.to_string_lossy(), None, window, cx).detach();
        }
    }

    // The tabs.

    pub fn activate(&mut self, pane: usize, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        self.panes.activate(id);
        self.panes.focus(pane);
        self.tabs_changed(window, cx);
    }

    /// The user went to a pane by clicking in it.
    pub(crate) fn focus_pane(&mut self, pane: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.panes.focused() != pane {
            self.panes.focus(pane);
            self.tabs_changed(window, cx);
        }
    }

    /// Goes to the tab after the active one, or before it with -1.
    pub fn step(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let pane = self.panes.focused();
        let tabs = self.panes.panes()[pane].tabs();
        let Some(at) = self.panes.active().and_then(|active| tabs.iter().position(|tab| tab.id() == active.id())) else {
            return;
        };
        let next = (at as isize + by).rem_euclid(tabs.len() as isize) as usize;
        self.activate(pane, tabs[next].id(), window, cx);
    }

    /// Closes a tab, after asking if something would be lost.
    pub fn close(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        // What the other pane shows too is not lost.
        let twin = self.panes.tab(id).is_some_and(|tab| self.panes.tabs().any(|t| t.id() != id && t.is_twin(tab)));
        if twin || !self.panes.needs_confirmation(id) {
            self.panes.close(id);
            return self.tabs_changed(window, cx);
        }
        if !self.asking.insert(Some(id)) {
            return;
        }
        let answer = self.ask("tabs.unsavedClosePrompt", "common.save", "tabs.discard", window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |this, _| this.asking.remove(&Some(id))).ok();
            let go = match answer {
                Answer::Cancel => false,
                Answer::Discard => true,
                Answer::Save => {
                    let save = this.update_in(cx, |this, window, cx| this.save_or_ask(id, window, cx));
                    match save {
                        Ok(save) => save.await,
                        Err(_) => false,
                    }
                }
            };
            if go {
                this.update_in(cx, |this, window, cx| {
                    this.panes.close(id);
                    this.tabs_changed(window, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    fn ask(&self, message: &str, save: &str, discard: &str, window: &mut Window, cx: &mut Context<Self>) -> Task<Answer> {
        let texts = self.texts(cx);
        let (message, save, discard) = (texts.get(message), texts.get(save), texts.get(discard));
        let buttons = [PromptButton::ok(save), PromptButton::new(discard), PromptButton::cancel(texts.get("common.cancel"))];
        let answer = window.prompt(PromptLevel::Warning, &message, None, &buttons, cx);
        cx.background_spawn(async move {
            match answer.await {
                Ok(0) => Answer::Save,
                Ok(1) => Answer::Discard,
                _ => Answer::Cancel,
            }
        })
    }

    /// The keys of a tab that has the focus: the arrows go around, and with Alt they move the tab.
    pub(crate) fn tab_key(&mut self, pane: usize, id: TabId, stroke: &gpui::Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let ids: Vec<TabId> = self.panes.panes()[pane].tabs().iter().map(Tab::id).collect();
        let Some(at) = ids.iter().position(|other| *other == id) else { return };
        let last = ids.len() - 1;
        let to = match (stroke.key.as_str(), stroke.modifiers.alt) {
            ("left", true) if at > 0 => return self.move_tab(pane, at, at - 1, window, cx),
            ("right", true) if at < last => return self.move_tab(pane, at, at + 1, window, cx),
            ("left", false) => at.checked_sub(1).unwrap_or(last),
            ("right", false) => (at + 1) % ids.len(),
            ("home", false) => 0,
            ("end", false) => last,
            ("delete", false) => return self.close(id, window, cx),
            _ => return,
        };
        if let Some(focus) = self.tab_focus.get(&ids[to]) {
            window.focus(focus, cx);
        }
        cx.stop_propagation();
        cx.notify();
    }

    /// Puts a tab in another place of its pane.
    pub(crate) fn move_tab(&mut self, pane: usize, from: usize, to: usize, _: &mut Window, cx: &mut Context<Self>) {
        self.panes.reorder(pane, from, to);
        self.remember_later(cx);
        cx.stop_propagation();
        cx.notify();
    }

    pub fn toggle_split(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panes.toggle_split();
        self.tabs_changed(window, cx);
    }

    pub fn toggle_orientation(&mut self, cx: &mut Context<Self>) {
        self.panes.toggle_orientation();
        self.remember_later(cx);
        cx.notify();
    }

    pub fn swap_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.panes.swap();
        self.tabs_changed(window, cx);
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_open = !self.sidebar_open;
        self.remember_later(cx);
        cx.notify();
    }

    // Saving.

    /// Saves when the typing pauses, as the settings say, and anyway every now and then.
    pub(crate) fn save_later(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let interval = cx.global::<Environment>().settings.auto_save_interval;
        let Some(tab) = self.panes.tab(id) else { return };
        if tab.path.is_none() || interval <= 0. {
            return self.put_aside_later(cx);
        }
        if self.leaving {
            return;
        }
        if self.failed.contains(&id) {
            self.put_aside_later(cx);
        }
        let interval = Duration::from_millis(interval as u64);
        let now = cx.background_executor().now();
        let since = self.waiting.get(&id).map_or(now, |waiting| waiting.since);
        let left = (since + LONGEST_WAIT.max(interval)).saturating_duration_since(now);
        let save = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(interval.min(left)).await;
            // The save goes on by itself: a key pressed now starts another wait, and must not stop it.
            this.update_in(cx, |this, window, cx| {
                this.waiting.remove(&id);
                this.save(id, window, cx).detach();
            })
            .ok();
        });
        self.waiting.insert(id, Waiting { since, _save: save });
    }

    /// Saves again, after a while, what could not be written.
    fn try_again_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Who saves by hand decides when.
        if self.trying_again.is_some() || self.leaving || cx.global::<Environment>().settings.auto_save_interval <= 0. {
            return;
        }
        self.trying_again = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(AGAIN).await;
            this.update_in(cx, |this, window, cx| {
                this.trying_again = None;
                for id in this.failed.clone() {
                    this.write(id, true, window, cx).detach();
                }
            })
            .ok();
        }));
    }

    /// The documents that are not saved and will not be by themselves, each once: those without a file or with one that
    /// cannot be written, and all of them if the user saves by hand.
    fn homeless(&self, cx: &gpui::App) -> Vec<TabId> {
        let by_hand = cx.global::<Environment>().settings.auto_save_interval <= 0.;
        let mut tabs: Vec<&Tab<Document>> = Vec::new();
        for tab in self.panes.tabs().filter(|tab| (by_hand || tab.path.is_none() || self.failed.contains(&tab.id())) && self.panes.needs_confirmation(tab.id())) {
            if !tabs.iter().any(|other| other.is_same_document(tab)) {
                tabs.push(tab);
            }
        }
        tabs.into_iter().map(Tab::id).collect()
    }

    fn aside_changed(&mut self, cx: &mut Context<Self>) {
        if self.homeless(cx) != self.aside {
            self.put_aside_later(cx);
        }
    }

    fn put_aside_later(&mut self, cx: &mut Context<Self>) {
        // A key pressed now does not start another wait: who never stops would have no copy.
        if self.putting_aside.is_none() && !self.leaving {
            self.putting_aside = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ASIDE).await;
                this.update(cx, |this, cx| {
                    this.putting_aside = None;
                    if !this.leaving {
                        this.put_aside(this.homeless(cx), cx);
                    }
                })
                .ok();
            }));
        }
    }

    /// Writes a copy of some documents, in the place of the copies that were there.
    fn put_aside(&mut self, ids: Vec<TabId>, cx: &Context<Self>) {
        let tabs = ids.iter().filter_map(|id| self.panes.tab(*id));
        let documents = tabs.map(|tab| {
            // Its pictures are beside the file.
            let mut document = tab.content.clone();
            document.home = home(tab).map(str::to_owned);
            (whole_name(tab).unwrap_or_else(|| tab.title.clone()), document)
        });
        let documents: Vec<_> = documents.collect();
        if let Some(files) = recovery::keep(&documents, cx) {
            recovery::forget(std::mem::replace(&mut self.recovered, files));
            self.aside = ids;
        }
    }

    /// The user has decided about each document: none has to come back.
    fn forget_recovered(&mut self) {
        recovery::forget(std::mem::take(&mut self.recovered));
        self.aside.clear();
        self.putting_aside = None;
    }

    /// The user went to another app: what they see is saved.
    fn save_shown(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = [0, 1].map(|pane| self.panes.panes()[pane].active().map(Tab::id));
        for id in shown.into_iter().flatten() {
            self.save(id, window, cx).detach();
        }
    }

    /// Writes a tab to its file. True if the file has all of the document then.
    pub fn save(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        self.write(id, false, window, cx)
    }

    /// `again` is a save that failed before: the user knows.
    fn write(&mut self, id: TabId, again: bool, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let turn = self.turn.clone();
        cx.spawn_in(window, async move |this, cx| {
            let mut _turn = turn.lock().await;
            let now = |this: &Self, _: &gpui::App| {
                let tab = this.panes.tab(id).filter(|_| !this.leaving)?;
                Some((tab.path.clone()?, tab.content.clone(), tab.unsaved))
            };
            let Ok(Some((path, document, unsaved))) = this.read_with(cx, now) else { return false };
            if !unsaved {
                this.update(cx, |this, _| this.failed.remove(&id)).ok();
                return true;
            }
            if is_newer(&path, &document, cx).await {
                // The other files do not wait for the answer, nor is it asked twice.
                drop(_turn);
                let asks = this.update(cx, |this, _| this.overwriting.insert(id));
                if !matches!(asks, Ok(true)) {
                    return false;
                }
                // What was there can be of another device: it can be had back, whatever the answer is.
                if let Ok(kept) = this.update(cx, |this, cx| this.keep_what_is_there(path.clone(), cx)) {
                    kept.await;
                }
                let is_wanted = overwrite(&this, &path, cx).await;
                this.update(cx, |this, _| {
                    this.overwriting.remove(&id);
                    if !is_wanted {
                        this.failed.remove(&id);
                    }
                })
                .ok();
                if !is_wanted {
                    return false;
                }
                _turn = turn.lock().await;
            }
            // Meanwhile the user can have closed it, or written more.
            let Ok(Some((_, document, _))) = this.read_with(cx, now).map(|tab| tab.filter(|tab| tab.0 == path)) else { return false };
            this.update(cx, |this, cx| {
                this.saving += 1;
                cx.notify();
            })
            .ok();
            let written = cx.background_spawn({
                let (path, document) = (path.clone(), document.clone());
                async move { document.write(&path) }
            });
            let written = written.await;
            let saved = this.update_in(cx, |this, window, cx| {
                this.saving -= 1;
                cx.notify();
                match written {
                    Ok(modified) => {
                        this.say_saved(cx);
                        this.saved(id, &path, &document, modified, window, cx)
                    }
                    Err(error) => {
                        if !again {
                            this.report(&error, &path, cx);
                        }
                        this.failed.insert(id);
                        this.aside_changed(cx);
                        this.try_again_later(window, cx);
                        false
                    }
                }
            });
            saved.unwrap_or(false)
        })
    }

    pub(crate) fn tabs_of(&self, path: &str) -> Vec<TabId> {
        let written = self.panes.tabs().filter(|tab| !matches!(tab.kind, Kind::Preview(_)));
        written.filter(|tab| tab.path.as_deref() == Some(path)).map(Tab::id).collect()
    }

    /// The file has `document` now. The tab may have gone on meanwhile.
    fn saved(
        &mut self,
        id: TabId,
        path: &str,
        document: &Document,
        modified: Option<std::time::SystemTime>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // By the path: this tab may be closed by now, and its twin not.
        for id in self.tabs_of(path) {
            // The source of a document and the document do not have the same text.
            if self.panes.tab(id).is_some_and(|tab| tab.content.is_plain() != document.is_plain()) {
                continue;
            }
            self.failed.remove(&id);
            self.panes.update(id, false, |tab| {
                tab.content.modified = modified;
                tab.unsaved = !tab.content.is_same(document);
            });
        }
        versions::record(path, document, cx);
        sync::saved(path, cx);
        self.dismiss(&format!("save:{path}"), cx);
        self.unsaved_changed(window);
        self.aside_changed(cx);
        let unsaved = self.panes.tab(id).is_some_and(|tab| tab.unsaved);
        if unsaved && !self.waiting.contains_key(&id) {
            self.save_later(id, window, cx);
        }
        !unsaved
    }

    /// Asks where to save a tab, and writes it there: it is of that file from then on.
    pub fn save_as(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let id = self.written_in(id);
        let Some(tab) = self.panes.tab(id).filter(|tab| tab.kind != Kind::Image) else { return Task::ready(false) };
        let directory = home(tab).or(self.folder.as_deref()).map(PathBuf::from);
        let directory = directory.or_else(std::env::home_dir).unwrap_or_default();
        let name = whole_name(tab).unwrap_or_else(|| format!("{}.md", tab.title));
        let wanted = extension(&name);
        let (path, turn) = (cx.prompt_for_new_path(&directory, Some(&name)), self.turn.clone());
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else { return false };
            let mut path = path.to_string_lossy().into_owned();
            // With no extension it would not open as a document. The system asked about the name that
            // was typed, though: a file that has the longer one is not written over.
            let longer = format!("{path}.{wanted}");
            if extension(&path).is_empty() && !wanted.is_empty() && !Path::new(&longer).exists() {
                path = longer;
            }
            let _turn = turn.lock().await;
            // As it is now, and not as it was when the panel opened.
            let Ok(Some(document)) = this.read_with(cx, |this, _| this.panes.tab(id).map(|tab| tab.content.for_a_new_file())) else {
                return false;
            };
            let written = cx.background_spawn({
                let (path, document) = (path.clone(), document.clone());
                async move { document.write(&path) }
            });
            let written = written.await;
            let saved = this.update_in(cx, |this, window, cx| {
                if let Err(error) = written {
                    this.report(&error, &path, cx);
                    return false;
                }
                if this.panes.tab(id).is_none() {
                    return false;
                }
                this.panes.saved_as(id, &path, |tab| {
                    tab.content = document.with_text_of(&tab.content);
                    tab.unsaved = !tab.content.is_same(&document);
                });
                for (id, shown) in &this.shown {
                    let folder = this.panes.tab(*id).and_then(home).map(str::to_owned);
                    shown.view.update(cx, |view, cx| show_pictures(view, folder, cx));
                }
                for (id, (cards, _)) in &this.decks {
                    let folder = this.panes.tab(*id).and_then(home).map(str::to_owned);
                    cards.update(cx, |cards, cx| cards.set_folder(folder, cx));
                }
                let whole = this.saved(id, &path, &document, modified(&path), window, cx);
                this.tabs_changed(window, cx);
                this.read_files(cx);
                whole
            });
            saved.unwrap_or(false)
        })
    }

    /// The folder and the name to propose for a document in another format.
    pub(crate) fn export_file(&self, tab: &Tab<Document>, format: Format) -> (PathBuf, String) {
        let directory = home(tab).map(str::to_owned).or(self.folder.clone()).map(PathBuf::from).or_else(std::env::home_dir).unwrap_or_default();
        // Not the name of the file that the document comes from: an import has lost something of it.
        let source = |name: &str| {
            let path = directory.join(name);
            path.exists() && tab.path.as_deref().is_none_or(|own| Path::new(own) == path)
        };
        let (title, extension) = (&tab.title, format.extension());
        let mut name = format!("{title}.{extension}");
        let mut n = 1;
        while source(&name) {
            n += 1;
            name = format!("{title} {n}.{extension}");
        }
        (directory, name)
    }

    /// Writes the active document in another format, in a file that the user chooses.
    pub fn export(&mut self, format: Format, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.active().filter(|tab| tab.kind == Kind::Rich) else { return };
        let (title, home) = (tab.title.clone(), home(tab).map(str::to_owned));
        let (directory, name) = self.export_file(tab, format);
        // As it is now: the user goes on writing while the panel is open.
        let (document, settings) = (tab.content.clone(), cx.global::<Environment>().settings.clone());
        let path = cx.prompt_for_new_path(&directory, Some(&name));
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else { return };
            let written = cx.background_spawn(async move {
                let bytes = export::bytes(&document, &title, home.as_deref(), format, &settings)?;
                lettera_disk::atomic_write(&path, &bytes).map(|()| path)
            });
            let written = written.await;
            this.update(cx, |this, cx| {
                match written {
                    Ok(path) => sync::saved(&path.to_string_lossy(), cx),
                    Err(error) => {
                        let text = this.texts(cx).get("export.failed");
                        this.notify(Mood::Bad, "export", text, Some(error.into()), None, cx);
                    }
                }
                this.read_files(cx);
            })
            .ok();
        })
        .detach();
    }

    /// The pages of the active document, for the printer.
    pub fn print(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.active().filter(|tab| tab.kind == Kind::Rich) else { return };
        let (title, home) = (tab.title.clone(), home(tab).map(str::to_owned));
        let (document, settings) = (tab.content.clone(), cx.global::<Environment>().settings.clone());
        let paper = print::paper();
        cx.spawn_in(window, async move |this, cx| {
            let name = title.clone();
            let pages = cx.background_spawn(async move {
                export::pdf(&document.doc.to_model(), &name, home.as_deref(), &settings, paper)
            });
            let printed = match pages.await {
                Ok(pages) => print::pages(pages, &title, cx),
                Err(error) => Err(error),
            };
            if let Err(error) = printed {
                this.update(cx, |this, cx| {
                    let text = this.texts(cx).get("print.failed");
                    this.notify(Mood::Bad, "export", text, Some(error.into()), None, cx);
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn copy_as_html(&self, cx: &mut Context<Self>) {
        if let Some(tab) = self.panes.active().filter(|tab| tab.kind == Kind::Rich) {
            let html = lettera_formats::html::write(&tab.content.doc.to_model());
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(html));
        }
    }

    /// ⌘S: a document that has no file yet asks for one.
    pub fn save_or_ask(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        let id = self.written_in(id);
        if self.panes.tab(id).is_some_and(|tab| tab.kind == Kind::Image) {
            return Task::ready(true);
        }
        let has_file = self.panes.tab(id).is_some_and(|tab| tab.path.is_some());
        if has_file { self.save(id, window, cx) } else { self.save_as(id, window, cx) }
    }

    pub fn save_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.panes.active().map(Tab::id) {
            self.save_or_ask(id, window, cx).detach();
        }
    }

    // Changes from elsewhere.

    /// Puts among the versions what is on the disk, that is about to be written over: it can be of
    /// another device.
    fn keep_what_is_there(&self, path: String, cx: &mut Context<Self>) -> Task<()> {
        let Some(history) = versions::folder_of(&path, cx) else { return Task::ready(()) };
        cx.background_spawn(async move {
            let kept = lettera_disk::read_capped(Path::new(&path)).and_then(|bytes| versions::write(&history, &lettera_disk::text_codec::decode_text(&bytes)?.text));
            if let Err(error) = kept {
                crate::report::complain!("no version was kept: {error}");
            }
        })
    }

    /// The user knows that someone else wrote a file, and goes on with the text that is here.
    fn know_the_date(&mut self, path: &str) {
        let now = modified(path);
        for id in self.tabs_of(path) {
            self.panes.update(id, false, |tab| tab.content.modified = now);
        }
    }

    /// Looks if other apps changed the open files.
    fn look_at_the_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.read_files(cx);
        self.variables_changed(cx);
        let mut seen = HashSet::new();
        let open: Vec<(String, Document)> = self.panes.tabs()
            .filter(|tab| !matches!(tab.kind, Kind::Preview(_)))
            .filter_map(|tab| Some((tab.path.clone()?, tab.content.clone())))
            .filter(|(path, document)| seen.insert((path.clone(), document.is_plain())))
            .collect();
        for (path, document) in open {
            cx.spawn_in(window, async move |this, cx| {
                if is_newer(&path, &document, cx).await {
                    this.update_in(cx, |this, window, cx| {
                        sync::saved(&path, cx);
                        this.reload(path, false, window, cx);
                    })
                    .ok();
                }
            })
            .detach();
        }
    }

    /// Takes a file as it is on the disk. Changes that are not saved go only if `forced`.
    fn reload(&mut self, path: String, forced: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.reload_saying(path, forced, ["conflict.reloaded", "conflict.externalChange", "conflict.externalChangeDesc"], window, cx);
    }

    /// With the words for when it is done, and for the changes that are in the way.
    pub(crate) fn reload_saying(&mut self, path: String, forced: bool, words: [&'static str; 3], window: &mut Window, cx: &mut Context<Self>) {
        let [reloaded, conflict, about] = words;
        let turn = self.turn.clone();
        cx.spawn_in(window, async move |this, cx| {
            let _turn = turn.lock().await;
            let read = cx.background_spawn({
                let path = path.clone();
                async move {
                    let document = Document::read(&path)?;
                    // Someone may have the source of it.
                    let source = if document.is_plain() { document.clone() } else { Document::read_source(&path)? };
                    Ok::<_, String>((document, source))
                }
            });
            let Ok((document, source)) = read.await else { return };
            this.update_in(cx, |this, window, cx| {
                let unsaved = |id: TabId| (id, this.panes.tab(id).is_some_and(|tab| tab.unsaved));
                let tabs: Vec<(TabId, bool)> = this.tabs_of(&path).into_iter().map(unsaved).collect();
                if tabs.is_empty() {
                    return;
                }
                let key = format!("disk:{path}");
                if !forced && tabs.iter().any(|(_, unsaved)| *unsaved) {
                    let texts = this.texts(cx);
                    let name = file_name(&path);
                    let (text, detail) = (texts.get(conflict), texts.with(about, "name", name));
                    let buttons = [(texts.get("conflict.reload"), Remedy::Reload(path.clone())), (texts.get("conflict.keepMine"), Remedy::Keep(path.clone()))];
                    return this.offer(&key, (text, detail), buttons, cx);
                }
                for (id, _) in tabs {
                    this.waiting.remove(&id);
                    this.panes.update(id, false, |tab| {
                        tab.content = if tab.content.is_plain() { source.clone() } else { document.clone() };
                        // A document can have become a deck of cards, or the other way round.
                        if matches!(tab.kind, Kind::Rich | Kind::Cards) {
                            tab.kind = tab.content.kind();
                        }
                        tab.unsaved = false;
                    });
                }
                let text = this.texts(cx).get(reloaded);
                this.notify(Mood::News, &key, text, Some(file_name(&path).to_owned().into()), None, cx);
                this.texts_changed(window, cx);
            })
            .ok();
        })
        .detach();
    }

    // The session.

    /// Opens again what was open the last time.
    pub fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        recovery::take_from_today(cx);
        for Kept { path, title, document } in recovery::kept(cx) {
            let kind = document.kind();
            let id = self.panes.open_new(Some(&title), document);
            self.recovered.push(path);
            self.panes.update(id, false, |tab| (tab.unsaved, tab.kind) = (true, kind));
        }
        if self.panes.active().is_some() {
            self.tabs_changed(window, cx);
        }
        let environment = cx.global::<Environment>();
        if !environment.settings.restore_session {
            return;
        }
        let text = std::fs::read_to_string(environment.config_dir.join(session::FILE_NAME));
        let Some(last) = text.ok().and_then(|text| session::parse(&text)) else { return };
        self.sidebar_open = last.sidebar_open;
        if let Some(folder) = last.current_folder.clone() {
            self.open_folder(folder, cx);
        }
        if !last.has_content() {
            return;
        }
        self.restoring = true;
        cx.spawn_in(window, async move |this, cx| {
            let paths: Vec<Vec<String>> = last.panes.iter().map(|pane| pane.paths.clone()).collect();
            // What is not there any more, or cannot be read, is left out without a word.
            let read = cx.background_spawn(async move {
                let read = |path: String| Document::read(&path).ok().map(|document| (path, document));
                paths.into_iter().map(|pane| pane.into_iter().filter_map(read).collect::<Vec<_>>()).collect::<Vec<_>>()
            });
            let read = read.await;
            this.update_in(cx, |this, window, cx| {
                this.restoring = false;
                let split = !read.get(1).is_none_or(Vec::is_empty) && last.split_mode != SplitMode::None;
                if split && this.panes.split().is_none() {
                    this.panes.toggle_split();
                    if last.split_mode == SplitMode::Vertical {
                        this.panes.toggle_orientation();
                    }
                    this.panes.set_ratio(last.split_ratio.unwrap_or(0.5) as f32);
                }
                for (ix, documents) in read.into_iter().enumerate() {
                    let pane = if split { ix } else { 0 };
                    let wanted = last.panes[ix].active_path.as_deref();
                    let mut front = None;
                    for (path, document) in documents {
                        let id = this.panes.open(pane, &path, document.kind(), document);
                        if front.is_none() || Some(path.as_str()) == wanted {
                            front = Some(id);
                        }
                    }
                    if let Some(front) = front.filter(|_| split || ix == 0) {
                        this.panes.activate(front);
                    }
                }
                this.panes.focus(if split { last.active_pane } else { 0 });
                this.tabs_changed(window, cx);
                let files = std::mem::take(&mut this.to_open);
                if !files.is_empty() {
                    this.start(Start::Files(files), window, cx);
                } else if this.panes.active().is_none() {
                    this.blank_sheet(window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn session(&self) -> String {
        let ids: Vec<Vec<String>> =
            [0, 1].map(|pane| self.panes.panes()[pane].tabs().iter().map(|tab| format!("{:?}", tab.id())).collect()).into();
        let panes = [0, 1].map(|ix| {
            let pane = &self.panes.panes()[ix];
            let tabs = pane.tabs().iter().zip(&ids[ix]).map(|(tab, id)| TabRef {
                id,
                path: tab.path.as_deref().unwrap_or(session::NEW_FILE),
                preview: matches!(tab.kind, Kind::Preview(_)),
            });
            let active = pane.active().and_then(|active| pane.tabs().iter().position(|tab| tab.id() == active.id()));
            PaneTabs { tabs: tabs.collect(), active_tab_id: active.map(|at| ids[ix][at].as_str()) }
        });
        let window = session::Window {
            current_folder: self.folder.as_deref(),
            sidebar_open: self.sidebar_open,
            split_mode: match self.panes.split() {
                None => SplitMode::None,
                Some(Split::Horizontal) => SplitMode::Horizontal,
                Some(Split::Vertical) => SplitMode::Vertical,
            },
            split_ratio: self.panes.ratio().into(),
            active_pane: self.panes.focused(),
        };
        session::build(window, panes).to_json()
    }

    pub(crate) fn remember_later(&mut self, cx: &mut Context<Self>) {
        self.remembering = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PAUSE).await;
            this.update(cx, |this, cx| {
                this.remember(cx);
                cx.global_mut::<Environment>().save();
            })
            .ok();
        }));
    }

    /// Writes the session. Not while the last one is still being opened: it would be lost.
    pub(crate) fn remember(&self, cx: &Context<Self>) {
        if self.restoring {
            return;
        }
        let folder = &cx.global::<Environment>().config_dir;
        let path = folder.join(session::FILE_NAME);
        let session = self.session();
        if std::fs::read(&path).is_ok_and(|old| old == session.as_bytes()) {
            return;
        }
        let written = std::fs::create_dir_all(folder).map_err(|e| e.to_string());
        if let Err(error) = written.and_then(|()| lettera_disk::atomic_write(&path, session.as_bytes())) {
            crate::report::complain!("the session was not saved: {error}");
        }
    }

    // Leaving.

    /// If something would be lost by closing now.
    pub(crate) fn is_waiting(&self) -> bool {
        !self.unsaved().is_empty()
    }

    /// If the window can go right away. If not it asks, and closes the window when it can.
    pub(crate) fn should_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.unsaved().is_empty() && self.saving == 0 {
            self.remember(cx);
            cx.global_mut::<Environment>().save();
            self.forget_recovered();
            return true;
        }
        let may_close = self.may_close(window, cx);
        cx.spawn_in(window, async move |_, cx| {
            if may_close.await {
                cx.update(|window, _| window.remove_window()).ok();
            }
        })
        .detach();
        false
    }

    /// The window stays, after all: another one had something to say.
    pub(crate) fn stay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.leaving) {
            self.tabs_changed(window, cx);
        }
    }

    /// The system is closing the app, and there is no time for questions: writes what has a file, and
    /// puts aside the rest for the next time.
    pub(crate) fn rescue(&mut self, cx: &mut Context<Self>) {
        self.remember(cx);
        self.keep_statistics(cx);
        cx.global_mut::<Environment>().save();
        if self.leaving {
            return;
        }
        let mut homeless = self.homeless(cx);
        homeless.retain(|id| self.panes.tab(*id).is_some_and(|tab| tab.path.is_none()));
        let mut done = HashSet::new();
        for id in self.unsaved() {
            let Some(tab) = self.panes.tab(id) else { continue };
            let Some(path) = tab.path.as_deref().filter(|path| done.insert(path.to_owned())) else { continue };
            if modified(path) != tab.content.modified || tab.content.write(path).is_err() {
                homeless.push(id);
            }
        }
        self.put_aside(homeless, cx);
    }

    /// Asks what to do with what is not saved, and does it. True if nothing would be lost then.
    pub fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Task<bool> {
        if !self.asking.insert(None) {
            return Task::ready(false);
        }
        let answer = if self.unsaved().is_empty() {
            None
        } else {
            Some(self.ask("closeGuard.message", "closeGuard.saveAndClose", "closeGuard.discard", window, cx))
        };
        let turn = self.turn.clone();
        cx.spawn_in(window, async move |this, cx| {
            let answer = match answer {
                Some(answer) => answer.await,
                None => Answer::Save,
            };
            let go = match answer {
                Answer::Cancel => false,
                // A write that has started ends, and no other starts.
                Answer::Discard => {
                    this.update(cx, |this, _| this.leaving = true).ok();
                    drop(turn.lock().await);
                    true
                }
                Answer::Save => save_all(&this, cx).await,
            };
            this.update(cx, |this, cx| {
                this.asking.remove(&None);
                if go {
                    this.remember(cx);
                    this.forget_recovered();
                }
            })
            .ok();
            go
        })
    }
}

/// The name of the file of a plain text, that says what it is. Without a file, it is the title.
fn whole_name(tab: &Tab<Document>) -> Option<String> {
    let name = tab.path.as_deref().map_or(tab.title.as_str(), file_name);
    tab.content.is_plain().then(|| name.to_owned())
}

/// What an import has lost, in words.
fn lost(warning: &Warning, texts: &Texts) -> SharedString {
    let (kind, count) = match warning {
        Warning::Damaged => ("damaged", 0),
        Warning::PicturesLeftOut(n) => ("pictures", *n),
        Warning::NotePicturesLeftOut => ("notePictures", 0),
        Warning::EquationsAsText => ("equations", 0),
        Warning::SymbolsLeftOut(n) => ("symbols", *n),
        Warning::LinksRemoved(n) => ("links", *n),
        _ => ("other", 0),
    };
    texts.with(&format!("import.lost.{kind}"), "count", &count.to_string())
}

/// The grammar that colours a file of code.
fn syntax(tab: &Tab<Document>) -> Option<&'static str> {
    match Language::of(tab.path.as_deref()?)? {
        Language::Cpp => Some("cpp"),
        language => Some(language.label()),
    }
}

pub(crate) fn typing(settings: &Settings) -> Typing {
    Typing { typography: settings.smart_typography, close_brackets: settings.auto_close_brackets }
}

/// The folder of the file of a tab, or of the one that the document comes from.
pub(crate) fn home(tab: &Tab<Document>) -> Option<&str> {
    tab.path.as_deref().map(folder).or(tab.content.home.as_deref())
}

/// Shows the pictures of a document, whose addresses start from a folder.
pub(crate) fn show_pictures(view: &mut EditorView, folder: Option<String>, cx: &mut Context<EditorView>) {
    let beside = folder.map(PathBuf::from);
    let find = move |node: &Node| match node.attrs().get("src") {
        // By the source of the pictures of the app, that knows the web.
        Some(Value::String(src)) if export::is_data(src) || web::is_address(src) => Some(Resource::Embedded(src.clone().into())),
        Some(Value::String(src)) => Some(Resource::Path(export::picture_path(beside.as_deref(), src)?.into())),
        _ => None,
    };
    view.set_pictures(Rc::new(find), cx);
}

/// If someone else wrote a file after this document was read from it. The date can also go back: a
/// copy keeps that of the original.
async fn is_newer(path: &str, document: &Document, cx: &AsyncWindowContext) -> bool {
    let (path, known) = (path.to_owned(), document.modified);
    let now = cx.background_spawn(async move { modified(&path) }).await;
    matches!((now, known), (Some(now), Some(known)) if now != known)
}

/// Asks whether to write over what someone else wrote. If not, it does not ask again for that.
async fn overwrite(this: &WeakEntity<LetteraWindow>, path: &str, cx: &mut AsyncWindowContext) -> bool {
    let answer = this.update_in(cx, |this, window, cx| {
        let texts = this.texts(cx);
        let buttons = [PromptButton::ok(texts.get("conflict.overwrite")), PromptButton::cancel(texts.get("common.cancel"))];
        let message = texts.get("conflict.overwritePrompt");
        window.prompt(PromptLevel::Warning, &message, Some(path), &buttons, cx)
    });
    let Ok(answer) = answer else { return false };
    if answer.await == Ok(0) {
        return true;
    }
    this.update(cx, |this, cx| {
        this.know_the_date(path);
        let texts = this.texts(cx);
        let button = (texts.get("conflict.reload"), Remedy::Reload(path.to_owned()));
        let (text, detail) = (texts.get("conflict.keptLocal"), texts.get("conflict.keptLocalDesc"));
        this.notify(Mood::Careful, &format!("disk:{path}"), text, Some(detail), Some(button), cx);
    })
    .ok();
    false
}

/// Saves all, and asks where to put what has no file, one at a time. False if something is not on the disk: a file that
/// was not written, and a message says why, or a question that the user left.
async fn save_all(this: &WeakEntity<LetteraWindow>, cx: &mut AsyncWindowContext) -> bool {
    loop {
        let has_file = |this: &LetteraWindow, id: &TabId| this.panes.tab(*id).is_some_and(|tab| tab.path.is_some());
        let Ok(unsaved) = this.read_with(cx, |this, _| this.unsaved()) else { return true };
        for id in unsaved {
            let save = this.update_in(cx, |this, window, cx| has_file(this, &id).then(|| this.save(id, window, cx)));
            if let Ok(Some(save)) = save {
                save.await;
            }
        }
        let Ok(left) = this.read_with(cx, |this, _| this.unsaved()) else { return true };
        let Some(&id) = left.first() else { return true };
        // The window stays open for the others: no need to ask now.
        if this.read_with(cx, |this, _| left.iter().any(|id| has_file(this, id))).unwrap_or(false) {
            return false;
        }
        let save = this.update_in(cx, |this, window, cx| {
            // The user sees what is being saved.
            if let Some(pane) = this.panes.pane_of(id) {
                this.activate(pane, id, window, cx);
            }
            this.save_or_ask(id, window, cx)
        });
        let Ok(save) = save else { return true };
        // What was written while the file was being made goes there on the next round.
        if !save.await && this.read_with(cx, |this, _| this.unsaved().contains(&id) && !has_file(this, &id)).unwrap_or(false) {
            return false;
        }
    }
}

/// What is said where there is no text yet.
pub(crate) fn hints(cx: &gpui::App) -> lettera_editor::Hints {
    let texts = &cx.global::<Environment>().texts;
    lettera_editor::Hints {
        document: texts.get("editor.placeholder"),
        callout: texts.get("editor.calloutExitHint"),
        quote: texts.get("editor.blockquoteExitHint"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_loss_of_an_import_has_its_words() {
        for language in ["it", "en"] {
            let texts = Texts::new(language);
            for warning in [
                Warning::Damaged,
                Warning::PicturesLeftOut(12),
                Warning::NotePicturesLeftOut,
                Warning::EquationsAsText,
                Warning::SymbolsLeftOut(12),
                Warning::LinksRemoved(12),
            ] {
                let words = lost(&warning, &texts);
                let counted = matches!(warning, Warning::PicturesLeftOut(_) | Warning::SymbolsLeftOut(_) | Warning::LinksRemoved(_));
                assert!(!words.contains("import.lost") && !words.contains("{{"), "{words}");
                assert_eq!(words.contains("12"), counted, "{words}");
            }
        }
    }
}
