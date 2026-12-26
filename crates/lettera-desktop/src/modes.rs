//! The ways of writing: what fades around the text, the line that stays where it is, and the window with only the page.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Div, Entity, Focusable, MouseMoveEvent, Pixels, SharedString, Subscription, Task, Window, WindowControlArea,
    div, prelude::*, px,
};
use lettera_config::settings::{Background, FocusScope, Settings, SpellcheckLanguage};
use lettera_editor::{EditorView, Fade, Lit, Typewriter};
use lettera_lang::language::{self, Language};
use lettera_lang::{dialogue, focus};
use lettera_theme::Palette;
use lettera_workspace::panes::{Kind, TabId};

use crate::Environment;
use crate::look::{self, color};
use crate::popup::{Done, Item, Popup};
use crate::settings_panel;
use crate::time;
use crate::ui::button;
use crate::window::LetteraWindow;

/// Only one at a time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Normal,
    /// Only what is being written is bright.
    Focus,
    /// Only what the characters say is bright.
    Dialogue,
    /// Without distractions: the bars come back at the edges.
    Page,
}

impl Mode {
    const ALL: [(Self, &str, &str); 4] = [
        (Self::Normal, "status.normal", "status.mode.short.normal"),
        (Self::Focus, "status.focus", "status.mode.short.focus"),
        (Self::Dialogue, "status.dialogueFocus", "status.mode.short.dialogue"),
        (Self::Page, "status.distractionFree", "status.mode.short.distraction"),
    ];
}

/// What the menus of the status bar and of the tabs do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Mode(Mode),
    Typewriter,
    Language(SpellcheckLanguage),
    Reveal(TabId),
    OpenInOther(TabId),
    MoveToOther(TabId),
    Close(TabId),
}

/// How the user is writing in a window. It starts from nothing each time.
#[derive(Default)]
pub struct Modes {
    pub mode: Mode,
    pub typewriter: bool,
    /// The bars that the mouse, at an edge, brought back.
    pub top: bool,
    pub bottom: bool,
    /// The bars are there for a while, when the page is left alone: who does not know learns where they are.
    intro: Option<Task<()>>,
    pub menu: Option<(Entity<Popup<Choice>>, Subscription)>,
}

/// How close to an edge the mouse has to be.
const EDGE: Pixels = px(24.);
pub const TITLE_HEIGHT: Pixels = px(36.);
pub const STATUS_HEIGHT: Pixels = px(28.);

impl Modes {
    pub fn is_page(&self) -> bool {
        self.mode == Mode::Page
    }

    fn fade(&self, settings: &Settings) -> Option<Fade> {
        let lit = match self.mode {
            Mode::Normal | Mode::Page => return None,
            Mode::Focus => match settings.focus_mode_scope {
                FocusScope::Sentence => Lit::Around(Rc::new(focus::sentence)),
                FocusScope::Paragraph => Lit::Block,
                FocusScope::Line => Lit::Around(Rc::new(focus::line)),
            },
            Mode::Dialogue => {
                let language = Language::from_code(settings.spellcheck_language.as_str());
                Lit::Parts(Rc::new(move |block| dialogue::in_block(block, language)))
            }
        };
        Some(Fade { lit, opacity: settings.focus_mode_opacity as f32 })
    }

    /// Makes the editor of a document as the user is writing. A file of code, and a preview, have no cursor to follow.
    pub fn give(&self, view: &mut EditorView, is_preview: bool, cx: &mut Context<EditorView>) {
        if view.editor().is_plain() {
            return;
        }
        let settings = &cx.global::<Environment>().settings;
        let fade = self.fade(settings).filter(|_| !is_preview || self.mode == Mode::Dialogue);
        let typewriter = Typewriter {
            position: settings.typewriter_position as f32,
            on_click: settings.typewriter_scroll_on_click,
        };
        view.set_fade(fade, cx);
        view.set_typewriter((self.typewriter && !is_preview).then_some(typewriter), cx);
    }
}

/// The text of a document is in some language: what depends on it follows, unless the user has just chosen another one or wants none.
pub(crate) fn detected(language: Language, cx: &mut App) {
    let environment = cx.global::<Environment>();
    let now = environment.settings.spellcheck_language;
    let chosen = now == SpellcheckLanguage::Disabled || language::manual_override_active(environment.language_chosen, time::now_ms());
    if chosen || now.as_str() == language.code() {
        return;
    }
    if let Some(language) = SpellcheckLanguage::ALL.iter().find(|other| other.as_str() == language.code()) {
        settings_panel::change(cx, |s| s.spellcheck_language = *language);
    }
}

impl LetteraWindow {
    /// The colors of the page: without distractions, they can be others.
    pub(crate) fn page_palette(&self, window: &Window, cx: &App) -> Palette {
        if self.modes.is_page() { look::page_palette(window, cx) } else { look::palette(window, cx) }
    }

    /// Goes to a way of writing, or back from it.
    pub fn toggle_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let mode = if self.modes.mode == mode { Mode::Normal } else { mode };
        self.set_mode(mode, window, cx);
    }

    pub fn set_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        self.modes.mode = mode;
        (self.modes.top, self.modes.bottom, self.modes.intro) = (false, false, None);
        if mode == Mode::Page {
            self.sidebar_open = false;
            self.modes.bottom = true;
            self.modes.intro = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                this.update(cx, |this, cx| {
                    (this.modes.bottom, this.modes.intro) = (false, None);
                    cx.notify();
                })
                .ok();
            }));
        }
        self.modes_changed(window, cx);
        self.give_keys(window, cx);
    }

    pub fn toggle_typewriter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.modes.typewriter = !self.modes.typewriter;
        self.modes_changed(window, cx);
    }

    fn modes_changed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.give_modes(cx);
        self.restyle(window, cx);
    }

    /// Escape: back from the page alone, if there is nothing else to close.
    pub(crate) fn leave_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_busy = self.find.is_some() || self.palette.is_some() || self.settings.is_some() || self.versions.is_some()
            || self.backups.is_some() || self.renaming.is_some() || self.modes.menu.is_some() || self.tree.is_busy();
        if self.modes.is_page() && !is_busy {
            self.set_mode(Mode::Normal, window, cx);
        } else {
            cx.propagate();
        }
    }

    /// Changes the size of the text without distractions, and says what it is now.
    pub(crate) fn change_page_text(&mut self, by: f64, cx: &mut Context<Self>) {
        settings_panel::change(cx, |s| s.set_distraction_free_font_size(s.distraction_free_font_size + by));
        self.say_pixels(cx.global::<Environment>().settings.distraction_free_font_size, cx);
    }

    /// The same, with the width of the page.
    pub(crate) fn change_page_width(&mut self, by: f64, cx: &mut Context<Self>) {
        settings_panel::change(cx, |s| s.set_distraction_free_width(s.distraction_free_width + by));
        self.say_pixels(cx.global::<Environment>().settings.distraction_free_width, cx);
    }

    fn say_pixels(&mut self, now: f64, cx: &mut Context<Self>) {
        self.notify("page", format!("{now} px").into(), None, None, cx);
    }

    /// The bars come back when the mouse goes to their edge, and stay while it is on them.
    pub(crate) fn mouse_at(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        if !self.modes.is_page() || event.dragging() {
            return;
        }
        let (y, height) = (event.position.y, window.viewport_size().height);
        let reach = |shown: bool, size: Pixels| if shown { size.max(EDGE) } else { EDGE };
        let top = y <= reach(self.modes.top, TITLE_HEIGHT);
        let bottom = self.modes.intro.is_some() || y >= height - reach(self.modes.bottom, STATUS_HEIGHT);
        if (self.modes.top, self.modes.bottom) != (top, bottom) {
            (self.modes.top, self.modes.bottom) = (top, bottom);
            cx.notify();
        }
    }

    /// The space of a bar that is not shown. The window can still be moved from the one above.
    pub(crate) fn hidden_bar(height: Pixels) -> Div {
        div().flex_none().h(height).when(height == TITLE_HEIGHT, |bar| bar.window_control_area(WindowControlArea::Drag))
    }

    /// The way of writing of now, in the status bar: it opens the menu of the others.
    pub(crate) fn mode_button(&self, colors: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let texts = self.texts(cx);
        let (_, _, short) = Mode::ALL.into_iter().find(|(mode, ..)| *mode == self.modes.mode).unwrap_or(Mode::ALL[0]);
        let mut now = texts.get(short).to_string();
        if self.modes.typewriter {
            now = format!("{now} · {}", texts.get("settings.tabs.typewriter"));
        }
        let on = self.modes.typewriter || self.modes.mode != Mode::Normal;
        let label: SharedString = format!("{}: {now}", texts.get("status.writingMode")).into();
        button("mode", label, colors)
            .debug_selector(|| "mode".into())
            .when(on, |button| button.text_color(color(colors.primary)))
            .child(now)
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| this.open_modes(event.position(), window, cx)))
    }

    fn open_modes(&mut self, at: gpui::Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let mode = |(mode, name, _)| Item::new(texts.get(name), Choice::Mode(mode)).on(mode == self.modes.mode);
        let mut items: Vec<_> = Mode::ALL.into_iter().map(mode).collect();
        items.push(Item::new(texts.get("status.typewriter"), Choice::Typewriter).on(self.modes.typewriter));
        let label = texts.get("status.writingMode");
        self.open_choices(label, items, at, window, cx);
    }

    /// The language of the text, in the status bar: it opens the menu of the others.
    pub(crate) fn language_button(&self, colors: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let (texts, now) = (self.texts(cx), cx.global::<Environment>().settings.spellcheck_language);
        let name = texts.get(&format!("statusBar.spellcheck.{}", now.as_str()));
        let label: SharedString = format!("{}: {name}", texts.get("statusBar.spellcheck")).into();
        let short = match now {
            SpellcheckLanguage::Disabled => texts.get("statusBar.spellcheck.short.off"),
            language => language.as_str().to_uppercase().into(),
        };
        button("language", label, colors)
            .debug_selector(|| "language".into())
            .child(short)
            .on_click(cx.listener(|this, event: &gpui::ClickEvent, window, cx| this.open_languages(event.position(), window, cx)))
    }

    fn open_languages(&mut self, at: gpui::Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (texts, now) = (self.texts(cx), cx.global::<Environment>().settings.spellcheck_language);
        let items = SpellcheckLanguage::ALL.iter().map(|language| {
            Item::new(texts.get(&format!("statusBar.spellcheck.{}", language.as_str())), Choice::Language(*language)).on(*language == now)
        });
        let (label, items) = (texts.get("statusBar.spellcheck"), items.collect());
        self.open_choices(label, items, at, window, cx);
    }

    /// What can be done with a tab.
    pub(crate) fn open_tab_menu(&mut self, id: TabId, at: gpui::Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let (texts, Some(tab)) = (self.texts(cx), self.panes.tab(id)) else { return };
        let mut items = Vec::new();
        if tab.path.is_some() {
            items.push(Item::new(texts.get(crate::files::reveal_name()), Choice::Reveal(id)).icon("folder-open"));
        }
        // A preview is only beside its source.
        if !matches!(tab.kind, Kind::Preview(_)) {
            items.push(Item::new(texts.get("split.openInOtherPane"), Choice::OpenInOther(id)).icon("columns2"));
        }
        if self.panes.split().is_some() {
            items.push(Item::new(texts.get("split.moveToOtherPane"), Choice::MoveToOther(id)).icon("arrow-right-left"));
        }
        items.push(Item::new(texts.get("tabs.close"), Choice::Close(id)).icon("x").red().apart(!items.is_empty()));
        self.open_choices(texts.get("tabs.menuLabel"), items, at, window, cx);
    }

    /// Shows the document of a tab in the other pane too, that opens if there is one only.
    fn open_in_other_pane(&mut self, id: TabId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.panes.tab(id) else { return };
        let is_there = self.panes.tabs().any(|other| other.id() != id && other.is_twin(tab));
        if self.panes.split().is_none() {
            self.panes.toggle_split();
        }
        let Some(twin) = self.panes.open_twin(id) else { return };
        let pane = usize::from(self.panes.panes()[1].tabs().iter().any(|tab| tab.id() == twin));
        self.panes.focus(pane);
        self.tabs_changed(window, cx);
        let text = self.texts(cx).get(if is_there { "split.alreadyOpenInOtherPane" } else { "split.openedInOtherPane" });
        self.notify("split", text, None, None, cx);
    }

    fn open_choices(&mut self, label: SharedString, items: Vec<Item<Choice>>, at: gpui::Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let menu = cx.new(|cx| Popup::new(label, items, at, window, cx));
        let events = cx.subscribe_in(&menu, window, |this, menu, Done(choice), window, cx| {
            // A menu that closes loses the keys, and says it again.
            if this.modes.menu.as_ref().is_none_or(|(now, _)| now != menu) {
                return;
            }
            this.modes.menu = None;
            // The next thing is to write.
            if menu.focus_handle(cx).is_focused(window) {
                this.give_keys(window, cx);
            }
            match choice {
                Some(Choice::Mode(mode)) => this.set_mode(*mode, window, cx),
                Some(Choice::Typewriter) => this.toggle_typewriter(window, cx),
                Some(Choice::Language(language)) => {
                    cx.global_mut::<Environment>().language_chosen = Some(time::now_ms());
                    settings_panel::change(cx, |s| s.spellcheck_language = *language);
                }
                Some(Choice::Reveal(id)) => {
                    if let Some(path) = this.panes.tab(*id).and_then(|tab| tab.path.as_deref()) {
                        cx.reveal_path(std::path::Path::new(path));
                    }
                }
                Some(Choice::OpenInOther(id)) => this.open_in_other_pane(*id, window, cx),
                Some(Choice::MoveToOther(id)) => {
                    this.panes.move_to_other_pane(*id);
                    this.tabs_changed(window, cx);
                }
                Some(Choice::Close(id)) => this.close(*id, window, cx),
                None => {}
            }
            cx.notify();
        });
        self.modes.menu = Some((menu, events));
        cx.notify();
    }
}

/// The two colors of a page without distractions, from a corner to the other, and that of its text.
pub fn page_colors(background: Background) -> Option<(u32, u32, u32)> {
    Some(match background {
        Background::Default => return None,
        Background::WarmPaper => (0xf5f0e8, 0xe8dfd0, 0x3d3429),
        Background::CoolNight => (0x1a1c2e, 0x252840, 0xc5c8d9),
        Background::DeepOcean => (0x0d1b2a, 0x1b2838, 0xa8c4d9),
        Background::ForestMist => (0x1a2e1a, 0x253525, 0xb5ccb5),
        Background::SunsetGlow => (0x2d1a1a, 0x3a2020, 0xd9b8a8),
        Background::PureDark => (0x0a0a0a, 0x0a0a0a, 0x999999),
    })
}
