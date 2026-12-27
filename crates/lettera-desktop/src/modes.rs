//! The ways of writing: what fades around the text, the line that stays where it is, and the window with only the page.

use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Context, Div, Entity, FocusHandle, Focusable, MouseMoveEvent, Pixels, Role, SharedString, Subscription, Task, Window, WindowControlArea,
    div, prelude::*, px,
};
use lettera_config::settings::{Background, FocusScope, Settings, SpellcheckLanguage};
use lettera_editor::{EditorView, Fade, Lit, Typewriter};
use lettera_lang::language::{self, Language};
use lettera_lang::{dialogue, focus};
use lettera_theme::{Color, Palette};
use lettera_workspace::panes::{Kind, TabId};

use crate::Environment;
use crate::controls::{Scale, Track, scale_slider};
use crate::icons::sized;
use crate::look;
use crate::notices::Mood;
use crate::popup::{Done, Item, Place, Popup};
use crate::settings_panel;
use crate::time;
use crate::ui::bare;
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

    /// Its name where there is little space.
    pub(crate) fn short_name(self) -> &'static str {
        Self::ALL.into_iter().find(|(mode, ..)| *mode == self).unwrap_or(Self::ALL[0]).2
    }

    pub(crate) fn icon(self) -> &'static str {
        match self {
            Self::Normal => "pen",
            Self::Focus => "eye",
            Self::Dialogue => "message-square-quote",
            Self::Page => "maximize",
        }
    }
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
    /// The controls of the page are there, in a corner.
    pub controls: bool,
    /// What has the keys among them.
    controls_focus: Option<FocusHandle>,
    /// They are there for a while, when the page is left alone: who does not know learns where they are.
    intro: Option<Task<()>>,
    pub menu: Option<(Entity<Popup<Choice>>, Subscription)>,
}

/// How close to an edge the mouse has to be.
const EDGE: Pixels = px(24.);
/// The corner where the mouse brings back the controls: they are smaller.
const CONTROLS: (Pixels, Pixels) = (px(291.), px(166.));
pub const TITLE_HEIGHT: Pixels = px(36.);
pub const STATUS_HEIGHT: Pixels = px(36.);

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
        (self.modes.top, self.modes.bottom, self.modes.controls, self.modes.intro) = (false, false, false, None);
        if mode == Mode::Page {
            self.sidebar_open = false;
            self.modes.controls = true;
            self.modes.controls_focus = Some(cx.focus_handle());
            self.modes.intro = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(3)).await;
                this.update(cx, |this, cx| {
                    (this.modes.controls, this.modes.intro) = (false, None);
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
        let is_busy = self.find.is_some() || self.palette.is_some()
            || self.renaming.is_some() || self.modes.menu.is_some() || self.tree.is_busy();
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
        self.notify(Mood::Brief, "page", format!("{now} px").into(), None, None, cx);
    }

    /// The bars come back when the mouse goes to their edge, and stay while it is on them.
    pub(crate) fn mouse_at(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.modes.is_page() || event.dragging() {
            return;
        }
        let (y, height) = (event.position.y, window.viewport_size().height);
        let reach = |shown: bool, size: Pixels| if shown { size.max(EDGE) } else { EDGE };
        let top = y <= reach(self.modes.top, TITLE_HEIGHT);
        let bottom = y >= height - reach(self.modes.bottom, STATUS_HEIGHT);
        let is_near = event.position.x >= window.viewport_size().width - CONTROLS.0 && y >= height - CONTROLS.1;
        let controls = self.modes.intro.is_some() || is_near;
        if (self.modes.top, self.modes.bottom, self.modes.controls) != (top, bottom, controls) {
            (self.modes.top, self.modes.bottom, self.modes.controls) = (top, bottom, controls);
            // What had the keys is not there any more.
            if !controls && self.modes.controls_focus.as_ref().is_some_and(|focus| focus.contains_focused(window, cx)) {
                self.give_keys(window, cx);
            }
            cx.notify();
        }
    }

    /// The size of the text and of the page, and the way back: in a corner, on any background.
    pub(crate) fn page_controls(&self, colors: &Palette, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let focus = self.modes.controls_focus.as_ref().filter(|_| self.modes.is_page() && self.modes.controls)?;
        let texts = self.texts(cx);
        let settings = &cx.global::<Environment>().settings;
        let (size, width) = (settings.distraction_free_font_size, settings.distraction_free_width);
        let light = |strength: f32| gpui::white().opacity(strength);
        let white = Color::new(255, 255, 255, 1.);
        let colors = Palette { primary: white, foreground: white, ring: white, ..*colors };
        let row = |id: &'static str, picture, name: &str, value: f64, (range, step): ((f64, f64), f64), set: fn(&mut Settings, f64)| {
            let shown = SharedString::from(format!("{value}px"));
            let scale = Scale { value, range, step, arrow: step, text: shown.clone() };
            let slide = Rc::new(move |to: f64, _: &mut Window, cx: &mut App| settings_panel::change(cx, |settings| set(settings, to)));
            div()
                .flex()
                .items_center()
                .gap_2()
                .h(px(16.5))
                .child(sized(picture, 14., light(0.7)))
                .child(div().w(px(129.)).child(scale_slider(id, texts.get(name), scale, Track::Small, false, slide, &colors)))
                .child(div().w(px(42.)).text_right().text_color(light(0.5)).child(shown))
        };
        let exit = texts.get("df.exit");
        const EXIT: &str = "page-exit";
        let exit = bare(EXIT, exit.clone(), &colors)
            .debug_selector(|| EXIT.into())
            .group(EXIT)
            .tab_index(0)
            .mt_1()
            .h(px(30.5))
            .gap(px(6.))
            .border_1()
            .border_color(light(0.15))
            .bg(light(0.08))
            .text_color(light(0.6))
            .hover(move |s| s.bg(light(0.15)).text_color(light(0.9)))
            .child(sized("minimize2", 14., light(0.6)).group_hover(EXIT, move |s| s.text_color(light(0.9))))
            .child(exit)
            .on_click(cx.listener(|this, _, window, cx| this.set_mode(Mode::Normal, window, cx)));
        let panel = div()
            .id("page-controls")
            .role(Role::Group)
            .aria_label(texts.get("status.distractionFree"))
            .track_focus(focus)
            .occlude()
            .on_mouse_move(cx.listener(|this, event, window, cx| this.mouse_at(event, window, cx)))
            .absolute()
            .bottom_4()
            .right_4()
            .w(px(235.))
            .px_4()
            .py_3()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_xl()
            .border_1()
            .border_color(light(0.1))
            // Nothing is out of focus below it: the text would be seen.
            .bg(gpui::rgba(0x1e1e1ed9))
            .text_size(px(11.))
            .line_height(px(16.5))
            .child(row("page-text", "type", "df.fontSize", size, ((14., 36.), 1.), |s, to| s.set_distraction_free_font_size(to)))
            .child(row("page-width", "arrow-left-right", "df.width", width, ((500., 1200.), 20.), |s, to| s.set_distraction_free_width(to)))
            .child(exit);
        Some(panel)
    }

    /// The space of a bar that is not shown. The window can still be moved from the one above.
    pub(crate) fn hidden_bar(height: Pixels) -> Div {
        div().flex_none().h(height).when(height == TITLE_HEIGHT, |bar| bar.window_control_area(WindowControlArea::Drag))
    }

    pub(crate) fn open_modes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texts = self.texts(cx);
        let mode = |(mode, name, _): (Mode, _, _)| Item::new(texts.get(name), Choice::Mode(mode)).on(mode == self.modes.mode).icon(mode.icon());
        let mut items: Vec<_> = Mode::ALL.into_iter().map(mode).collect();
        items.push(Item::new(texts.get("status.typewriter"), Choice::Typewriter).on(self.modes.typewriter).icon("align-center").apart(true));
        let label = texts.get("status.writingMode");
        self.open_choices(label, items, (Place::Above(self.bar.mode.get()), 190.), window, cx);
    }

    pub(crate) fn open_languages(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (texts, now) = (self.texts(cx), cx.global::<Environment>().settings.spellcheck_language);
        let items = SpellcheckLanguage::ALL.iter().map(|language| {
            Item::new(texts.get(&format!("statusBar.spellcheck.{}", language.as_str())), Choice::Language(*language)).on(*language == now)
        });
        let (label, items) = (texts.get("statusBar.spellcheck"), items.collect());
        self.open_choices(label, items, (Place::Above(self.bar.language.get()), 140.), window, cx);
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
        self.open_choices(texts.get("tabs.menuLabel"), items, (Place::At(at), 160.), window, cx);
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
        self.notify(Mood::Good, "split", text, None, None, cx);
    }

    fn open_choices(&mut self, label: SharedString, items: Vec<Item<Choice>>, (at, min_width): (Place, f32), window: &mut Window, cx: &mut Context<Self>) {
        let menu = cx.new(|cx| {
            let mut menu = Popup::new(label, items, at, window, cx);
            menu.min_width = min_width;
            menu
        });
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
