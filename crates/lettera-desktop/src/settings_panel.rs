//! The settings, in sections: what the user changes is in every window at once, and on the disk.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FocusHandle, Focusable, FontWeight, KeyDownEvent, Keystroke, PathPromptOptions,
    PromptButton, PromptLevel, Role, ScrollHandle, SharedString, Stateful, Subscription, TitlebarOptions, Window, WindowBounds, WindowDecorations, WindowHandle, WindowOptions, accesskit::Orientation, div, point,
    prelude::*, px, size,
};
use lettera_config::{Json, json, settings::{FontFamily, Settings}};
use lettera_editor::{EditorEvent, EditorView, Style};
use lettera_theme::Palette;

use crate::controls::{Size, Tone, Track, action, action_icon, link, select};
use crate::environment::{Followed, MACHINE};
use crate::frame;
use crate::icons::sized;
use crate::keys::{self, Shortcut};
use crate::look::{self, color};
use crate::menus::{self, CloseTab, FocusNext, FocusPrevious, Minimize, ShowNews, Zoom};
use crate::mixer::Mixer;
use crate::palette::{Dismiss, field_style};
use crate::popup::{self, Item, Place as MenuPlace, Popup};
use crate::prose::prose;
use crate::restore::BackupList;
use crate::settings_controls::{SMALL, Sized as _, about, back, control, field_box, line, name, read_about, title};
use crate::settings_rows::{Control, Line, Look, Part, Place, Row, Rows, SYSTEM, Set, clock, commit, own_fonts, version};
pub(crate) use crate::settings_rows::Section;
use crate::snippets::SnippetList;
use crate::status_bar::Spot;
use crate::sync_panel::SyncPanel;
use crate::ui::{Reads as _, Spoken as _, bare, ring, step_inside, switch};
use crate::{Environment, LetteraWindow, Texts, backup, sound, update, writing};

/// The fonts of the app, and then the ones of the computer.
fn fonts(texts: &Texts, cx: &App) -> Vec<(FontFamily, SharedString)> {
    let own = own_fonts(texts);
    let mut names = crate::fonts::names(cx);
    // Those with a dot are of the system, for itself.
    names.retain(|name| !name.starts_with('.') && own.iter().all(|(_, own)| own != name));
    names.sort_by_key(|name| name.to_lowercase());
    names.dedup();
    let others = names.into_iter().map(|name| (FontFamily::Os(name.clone()), name.into()));
    own.clone().into_iter().chain(others).collect()
}

/// A menu that is open, and the button it is of.
type Menu = (&'static str, Entity<Popup<Set>>, Subscription);

/// A number that one can write.
struct Field {
    id: &'static str,
    view: Entity<EditorView>,
    _events: [Subscription; 2],
}

pub struct SettingsPanel {
    section: Section,
    query: Entity<EditorView>,
    wanted: String,
    fonts: Rc<Vec<(FontFamily, SharedString)>>,
    /// Around everything: the keys do not go to the window below.
    focus: FocusHandle,
    /// Around each row, to know which one the keys are in.
    rows: Vec<FocusHandle>,
    scroll: ScrollHandle,
    tabs: [FocusHandle; Section::ALL.len()],
    /// The buttons that open a menu: where they are, and who has the keys when it closes.
    menus: Vec<(&'static str, Spot, FocusHandle)>,
    menu: Option<Menu>,
    fields: Vec<Field>,
    message: Option<SharedString>,
    mixer: Entity<Mixer>,
    snippets: Entity<SnippetList>,
    backups: Entity<BackupList>,
    sync: Option<Entity<SyncPanel>>,
    /// The command that waits for its keys, those that it has got, and who listens to them.
    waiting: Option<(&'static Shortcut, Option<String>, Subscription)>,
    /// Where the keys of a command are, or were, being chosen.
    waiting_focus: FocusHandle,
    waiting_at: Option<&'static str>,
    /// The look of the documents.
    example: Style,
    _events: Subscription,
}

impl Focusable for SettingsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.tabs[self.section as usize].clone()
    }
}

/// Asks for a folder, for one of the settings.
pub(crate) fn choose_folder(set: fn(&mut Settings, String), cx: &mut App) {
    let options = PathPromptOptions { files: false, directories: true, multiple: false, prompt: None };
    let path = cx.prompt_for_paths(options);
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(paths))) = path.await
            && let Some(path) = paths.into_iter().next()
        {
            let path = path.to_string_lossy().into_owned();
            let mut then = cx.update(|cx| cx.global::<Environment>().settings.clone());
            let vault = then.vault_folder.clone();
            set(&mut then, path.clone());
            if then.vault_folder != vault && !crate::sync::may_change_vault(then.vault_folder, cx).await {
                return;
            }
            cx.update(|cx| change(cx, |settings| set(settings, path)));
        }
    })
    .detach();
}

/// Changes the settings, and how every window looks.
pub fn change(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let environment = cx.global_mut::<Environment>();
    let was = environment.settings.clone();
    let backups = |settings: &Settings| (settings.backup_folder.clone(), settings.backup_interval);
    environment.change(change);
    let followed = environment.follow(&was);
    let saved = environment.save() && !matches!(followed, Followed::Brought { saved: false, .. });
    let mut new_language = environment.settings.language != was.language;
    if environment.settings.vault_folder != was.vault_folder {
        // A vault can have its own translations, also of the language of now.
        environment.find_languages();
        new_language |= environment.languages.iter().any(|own| own.code == environment.settings.language);
    }
    if new_language {
        environment.take_words();
        menus::in_the_menu_bar(cx);
    }
    if backups(&cx.global::<Environment>().settings) != backups(&was) {
        backup::schedule(cx);
    }
    if followed != Followed::Stayed {
        menus::bind_keys(cx);
        writing::follow(followed == Followed::Took, cx);
    }
    if let Followed::Brought { is_asked: true, .. } = followed {
        let environment = cx.global::<Environment>();
        tell(format!("{}: {}", environment.texts.get("settings.configLocation.moved"), environment.home().display()).into(), cx);
    }
    sound::follow(cx);
    changed(new_language, saved.then_some(()).ok_or(MACHINE), cx);
}

/// Tells every window. `saved` is an error with the name of the file that could not be written.
pub fn changed(new_language: bool, saved: Result<(), &'static str>, cx: &mut App) {
    // The window that asks is busy until this is over.
    cx.defer(move |cx| {
        for window in cx.windows().iter().filter_map(|window| window.downcast::<LetteraWindow>()) {
            window
                .update(cx, |this, window, cx| {
                    this.settings_changed(new_language, window, cx);
                    if let Err(name) = saved {
                        let text = cx.global::<Environment>().texts.with("save.failed", "name", name);
                        this.notify("settings", text, None, None, cx);
                    }
                })
                .ok();
        }
        if let Some(settings) = window(cx) {
            settings.update(cx, |panel, window, cx| panel.restyle(window, cx)).ok();
        }
    });
}

/// If the window is about to open: it is not there yet.
struct Opening;

impl gpui::Global for Opening {}

/// Opens the settings, or brings them to the front, on a section if the user wants one.
pub fn open(section: Option<Section>, cx: &mut App) {
    open_with(cx, move |panel, window, cx| {
        if let Some(section) = section {
            panel.look_at(section, window, cx);
        }
    });
}

/// Opens the settings where a file is taken back from a backup.
pub fn open_backups(cx: &mut App) {
    open_with(cx, |panel, window, cx| {
        panel.look_at(Section::Data, window, cx);
        panel.backups.update(cx, |backups, cx| backups.open(true, cx));
        cx.on_next_frame(window, |panel, _, _| panel.scroll.scroll_to_bottom());
    });
}

/// Says something at the foot of the settings, if they are open.
pub(crate) fn tell(text: SharedString, cx: &mut App) {
    // They can be busy.
    cx.defer(move |cx| {
        if let Some(settings) = window(cx) {
            settings.update(cx, |panel, _, cx| panel.tell(text, cx)).ok();
        }
    });
}

fn open_with(cx: &mut App, ready: impl FnOnce(&mut SettingsPanel, &mut Window, &mut Context<SettingsPanel>) + 'static) {
    // It may be the settings that ask.
    cx.defer(move |cx| {
        if let Some(settings) = window(cx) {
            let shown = settings.update(cx, |panel, window, cx| {
                window.activate_window();
                ready(panel, window, cx);
            });
            return drop(shown);
        }
        if cx.has_global::<Opening>() {
            return;
        }
        let Ok(query) = lettera_doc::plain::document("") else { return };
        cx.set_global(Opening);
        let is_mac = cfg!(target_os = "macos");
        let title = cx.global::<Environment>().texts.get("settings.title");
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(860.), px(640.)), cx))),
            window_min_size: Some(size(px(760.), px(520.))),
            app_id: Some(crate::PROGRAM.into()),
            // Elsewhere the title bar is the one of the system.
            titlebar: Some(TitlebarOptions {
                title: Some(title),
                appears_transparent: is_mac,
                traffic_light_position: Some(point(px(14.), px(17.))),
            }),
            window_decorations: Some(WindowDecorations::Server),
            ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            cx.remove_global::<Opening>();
            #[cfg(target_os = "macos")]
            lettera_editor::macos::tell_focus(window, cx);
            let panel = SettingsPanel::new(query, window, cx);
            panel.update(cx, |panel, cx| {
                window.focus(&panel.focus_handle(cx), cx);
                ready(panel, window, cx);
            });
            panel
        });
        cx.spawn(async move |cx| match opened.await {
            Ok(window) => drop(window.update(cx, |_, window, _| window.activate_window())),
            Err(error) => crate::report::complain!("the settings did not open: {error}"),
        })
        .detach();
    });
}

/// The settings, if they are open.
pub(crate) fn window(cx: &App) -> Option<WindowHandle<SettingsPanel>> {
    cx.windows().into_iter().find_map(|window| window.downcast())
}

/// Opens what a menu of the app opens.
fn does(what: impl gpui::Action) -> impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static {
    move |_, window, cx| window.dispatch_action(what.boxed_clone(), cx)
}

impl SettingsPanel {
    fn new(query: lettera_doc::Node, window: &mut Window, cx: &mut App) -> Entity<Self> {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let texts = &cx.global::<Environment>().texts;
        let placeholder = texts.get("settings.search.placeholder");
        let fonts = Rc::new(fonts(texts, cx));
        let example = look::style(false, &look::palette(window, cx), cx);
        let query = cx.new(|cx| EditorView::field(query, placeholder.clone(), placeholder, style, window, cx));
        let scroll = ScrollHandle::new();
        let mixer = cx.new(|cx| Mixer::new(None, scroll.clone(), cx));
        let backups = cx.new(|_| BackupList::new(scroll.clone()));
        let snippets = cx.new(|cx| SnippetList::new(scroll.clone(), cx));
        let sync = SyncPanel::new(scroll.clone(), window, cx);
        cx.new(|cx| {
            cx.observe_window_appearance(window, |this: &mut Self, window, cx| this.restyle(window, cx)).detach();
            let events = cx.subscribe(&query, |this: &mut Self, field, event, cx| {
                if matches!(event, EditorEvent::Changed) {
                    this.wanted = field.read(cx).text().trim().to_lowercase();
                    let visible = this.visible(cx);
                    // What is found may be in another section.
                    if !visible.contains(&this.section)
                        && let Some(first) = visible.first()
                    {
                        this.section = *first;
                    }
                    cx.notify();
                }
            });
            Self {
                section: Section::General,
                query,
                wanted: String::new(),
                fonts,
                focus: cx.focus_handle(),
                rows: Vec::new(),
                scroll,
                tabs: std::array::from_fn(|_| cx.focus_handle()),
                menus: Vec::new(),
                menu: None,
                fields: Vec::new(),
                message: None,
                mixer,
                snippets,
                backups,
                sync,
                waiting: None,
                waiting_focus: cx.focus_handle(),
                waiting_at: None,
                example,
                _events: events,
            }
        })
    }

    /// Says something below the settings.
    pub(crate) fn tell(&mut self, text: SharedString, cx: &mut Context<Self>) {
        self.message = Some(text);
        cx.notify();
    }

    /// After a change of the settings.
    fn restyle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.example = look::style(false, &look::palette(window, cx), cx);
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        for view in self.fields.iter().map(|field| &field.view).chain([&self.query]) {
            view.update(cx, |view, cx| view.set_style(style.clone(), cx));
        }
        window.set_window_title(&cx.global::<Environment>().texts.get("settings.title"));
        cx.notify();
    }

    fn visible(&self, cx: &App) -> Vec<Section> {
        let environment = cx.global::<Environment>();
        let found = |section: &Section| self.wanted.is_empty() || !Rows::of(*section, &self.wanted, environment, cx.try_global()).rows.is_empty();
        Section::ALL.into_iter().filter(found).collect()
    }

    /// Shows all of a section, whatever the user was looking for.
    fn look_at(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        self.wanted.clear();
        put(&self.query, SharedString::default(), window, cx);
        self.show(section, window, cx);
    }

    fn show(&mut self, section: Section, window: &mut Window, cx: &mut Context<Self>) {
        self.section = section;
        self.waiting = None;
        self.scroll.set_offset(gpui::Point::default());
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    fn tab_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.visible(cx);
        let Some(at) = visible.iter().position(|section| *section == self.section) else { return };
        let to = match event.keystroke.key.as_str() {
            "down" => (at + 1) % visible.len(),
            "up" => (at + visible.len() - 1) % visible.len(),
            "home" => 0,
            "end" => visible.len() - 1,
            _ => return,
        };
        cx.stop_propagation();
        self.show(visible[to], window, cx);
    }

    /// The keys stay in the panel.
    fn step(&self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !step_inside(&self.focus, next, window, cx) {
            window.focus(&self.focus_handle(cx), cx);
        } else if let Some(row) = self.rows.iter().position(|row| row.contains_focused(window, cx)) {
            // It may be below what is on the screen. What is higher than it does this by itself.
            if self.scroll.bounds_for_item(row).is_none_or(|row| row.size.height <= self.scroll.bounds().size.height) {
                self.scroll.scroll_to_item(row);
            }
        }
    }

    // The keys of the commands.

    fn wait_for_keys(&mut self, shortcut: &'static Shortcut, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        // Before the commands that have those keys now.
        let events = cx.intercept_keystrokes(move |event, window, cx| {
            this.update(cx, |this, cx| this.key_came(&event.keystroke, window, cx)).ok();
        });
        self.waiting = Some((shortcut, None, events));
        window.focus(&self.waiting_focus, cx);
        cx.notify();
    }

    fn key_came(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        if self.waiting.is_none() || !self.focus.contains_focused(window, cx) {
            return;
        }
        let bare = !key.modifiers.modified();
        let in_place = self.waiting_focus.is_focused(window);
        match key.key.as_str() {
            // The keys still go around, and press what they are on.
            "tab" if !key.modifiers.platform && !key.modifiers.control && !key.modifiers.alt => return,
            "enter" | "space" if bare && !in_place => return,
            "escape" if bare => self.end_keys(false, window, cx),
            "enter" if bare => self.end_keys(true, window, cx),
            _ => {
                if let Some(keys) = keys::pressed(key, window.modifiers())
                    && let Some((_, got, _)) = &mut self.waiting
                {
                    *got = Some(keys);
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn end_keys(&mut self, wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        if wanted && self.waiting.as_ref().is_some_and(|(_, got, _)| got.is_none()) {
            return;
        }
        let Some((shortcut, got, _)) = self.waiting.take() else { return };
        if let Some(keys) = got.filter(|_| wanted) {
            keys::choose(shortcut, &keys, cx);
        }
        window.focus(&self.waiting_focus, cx);
        cx.notify();
    }

    fn keys(&self, row: &Row, shortcut: &'static Shortcut, keys: &str, chosen: bool, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let (strong, quiet, primary) = (color(colors.foreground), color(colors.muted_foreground), color(colors.primary));
        let is_last = self.waiting_at == Some(shortcut.key);
        let line = div()
            .flex()
            .items_center()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1p5()
            .rounded_lg()
            .hover(move |s| s.bg(strong.opacity(0.05)))
            .sized_as((12., 16.))
            .text_color(quiet)
            .child(div().min_w_0().child(prose(row.label.clone())));
        let place = div().flex().flex_none().items_center().gap_1p5();
        // The keys, as they are on a keyboard.
        let cap = |cap: Stateful<Div>| {
            cap.flex().justify_center().min_w(px(60.)).px_2().py_1().rounded_sm().sized_as(SMALL).font_family("JetBrains Mono").text_color(strong)
        };
        if let Some((_, got, _)) = self.waiting.as_ref().filter(|(waiting, ..)| waiting.key == shortcut.key) {
            let shown = got.as_deref().map_or_else(|| texts.get("settings.shortcuts.pressKey"), keys::written);
            let taken = got.as_deref().and_then(|got| keys::taken(got, shortcut, &environment.shortcuts));
            let taken = taken.map(|other| texts.with("settings.shortcuts.swapConflict", "action", &texts.get(other.key)));
            let said = taken.as_ref().map_or_else(|| shown.clone(), |taken| format!("{shown}. {taken}").into());
            let (ok, cancel) = (texts.get("common.ok"), texts.get("common.cancel"));
            let keys = cap(div().id("keys-place"))
                .debug_selector(|| "keys-place".to_owned())
                .role(Role::Status)
                .spoken()
                .aria_label(format!("{}: {said}", row.label))
                .track_focus(&self.waiting_focus)
                .border_2()
                .border_color(primary)
                .bg(primary.opacity(0.1))
                .child(shown);
            let place = place
                .child(keys)
                .children(taken.map(|taken| div().sized_as(SMALL).text_color(color(colors.destructive)).child(taken)))
                .when(got.is_some(), |place| {
                    let button = action((row.id, 1_usize), ok.clone(), Tone::Primary, Size::Small, colors).debug_selector(|| "keys-ok".into()).child(ok);
                    place.child(button.on_click(cx.listener(|this, _, window, cx| this.end_keys(true, window, cx))))
                })
                .child(
                    action((row.id, 2_usize), cancel.clone(), Tone::Secondary, Size::Small, colors)
                        .debug_selector(|| "keys-cancel".into())
                        .child(cancel)
                        .on_click(cx.listener(|this, _, window, cx| this.end_keys(false, window, cx))),
                );
            return line.child(place).into_any_element();
        }
        let (shown, said) = if keys.is_empty() { ("—".into(), texts.get("settings.shortcuts.unassigned")) } else { (keys::written(keys), keys::written(keys)) };
        let reset = texts.get("common.reset");
        let button = cap(bare((row.id, 0_usize), format!("{}: {said}", row.label).into(), colors))
            .debug_selector(|| row.id.to_owned())
            .tab_index(0)
            .when(is_last, |button| button.track_focus(&self.waiting_focus))
            .border_1()
            .border_color(color(colors.border))
            .bg(strong.opacity(0.05))
            .hover(move |s| s.border_color(primary))
            .child(shown)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.waiting_at = Some(shortcut.key);
                this.wait_for_keys(shortcut, window, cx);
            }));
        let place = place.child(button).when(chosen, |place| {
            place.child(
                link((row.id, 3_usize), reset.clone(), 11., colors)
                    .debug_selector(|| format!("{}-reset", row.id))
                    .aria_label(format!("{reset}: {}", row.label))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        keys::reset(Some(shortcut), cx);
                        // This button goes away: the keys would be nowhere.
                        this.waiting_at = Some(shortcut.key);
                        window.focus(&this.waiting_focus, cx);
                    })),
            )
        });
        line.child(place).into_any_element()
    }

    // The menus of the choices.

    fn menu_button(&mut self, id: &'static str, label: SharedString, shown: SharedString, colors: &Palette, items: impl Fn(&App) -> Vec<Item<Set>> + 'static, cx: &mut Context<Self>) -> Stateful<Div> {
        let at = self.menus.iter().position(|(of, ..)| *of == id).unwrap_or_else(|| {
            self.menus.push((id, Spot::default(), cx.focus_handle().tab_index(0).tab_stop(true)));
            self.menus.len() - 1
        });
        let (_, spot, focus) = &self.menus[at];
        select(id, label.clone(), None, shown, colors)
            .debug_selector(|| id.to_owned())
            .sized_as((12., 16.))
            .track_focus(focus)
            .aria_expanded(self.menu.as_ref().is_some_and(|(of, ..)| *of == id))
            .child(spot.mark())
            .on_click(cx.listener(move |this, _, window, cx| {
                let items = items(cx);
                this.open_menu(at, label.clone(), items, window, cx);
            }))
    }

    fn open_menu(&mut self, at: usize, label: SharedString, items: Vec<Item<Set>>, window: &mut Window, cx: &mut Context<Self>) {
        let (id, spot, focus) = &self.menus[at];
        let (id, place, focus) = (*id, MenuPlace::Below(spot.get()), focus.clone());
        let menu = cx.new(|cx| Popup::new(label, items, place, window, cx));
        let events = cx.subscribe_in(&menu, window, move |this, menu, popup::Done(set), window, cx| {
            // A menu that closes loses the keys, and says it again.
            if this.menu.as_ref().is_none_or(|(_, now, _)| now != menu) {
                return;
            }
            this.menu = None;
            if menu.focus_handle(cx).is_focused(window) {
                window.focus(&focus, cx);
            }
            if let Some(set) = set {
                change(cx, |settings| set(settings));
            }
            cx.notify();
        });
        self.menu = Some((id, menu, events));
        cx.notify();
    }

    // The numbers to write.

    /// The field of a number. `read` makes the number from what is written.
    fn field(&mut self, id: &'static str, label: &SharedString, line: &Line, read: fn(&str) -> Option<f64>, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<EditorView>> {
        if let Some(field) = self.fields.iter().find(|field| field.id == id) {
            let view = field.view.clone();
            // It changed elsewhere, or what is written is not a number.
            if view.read(cx).text() != *line.text && !view.focus_handle(cx).is_focused(window) {
                put(&view, line.text.clone(), window, cx);
            }
            return Some(view);
        }
        let doc = lettera_doc::plain::document(&line.text).ok()?;
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let view = cx.new(|cx| EditorView::field(doc, label.clone(), "", style, window, cx));
        let (set, (least, most)) = (line.set.clone(), line.range);
        let written = cx.subscribe(&view, move |_, view, event, cx| {
            if matches!(event, EditorEvent::Changed)
                && let Some(value) = read(view.read(cx).text().trim())
            {
                change(cx, |settings| set(settings, value.clamp(least, most)));
            }
        });
        let left = cx.on_blur(&view.focus_handle(cx), window, |_, _, cx| cx.notify());
        self.fields.push(Field { id, view: view.clone(), _events: [written, left] });
        Some(view)
    }

    /// The box of that field, where the arrows make the number bigger and smaller.
    fn number(&mut self, (id, label): (&'static str, &SharedString), line: &Line, read: fn(&str) -> Option<f64>, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(view) = self.field(id, label, line, read, window, cx) else { return div() };
        let has_keys = view.focus_handle(cx).is_focused(window);
        let line = line.clone();
        let keys = cx.listener(move |this: &mut Self, event: &KeyDownEvent, window, cx| {
            let by = match event.keystroke.key.as_str() {
                "up" => line.step,
                "down" => -line.step,
                _ => return,
            };
            cx.stop_propagation();
            let (set, to) = (line.set.clone(), (line.value + by).clamp(line.range.0, line.range.1));
            change(cx, |settings| set(settings, to));
            let text = if read("0").is_some() { to.to_string() } else { clock(to) };
            if let Some(field) = this.fields.iter().find(|field| field.id == id) {
                put(&field.view, text.into(), window, cx);
            }
        });
        field_box(has_keys, colors).debug_selector(|| id.to_owned()).on_key_down(keys).child(view)
    }

    // The rows.

    fn fonts(&mut self, row: &Row, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let example = format!("Aa Bb Cc 1,2,3 — {}", cx.global::<Environment>().texts.get("settings.editor.fontPreview"));
        let family = &cx.global::<Environment>().settings.font_family;
        let shown = self.fonts.iter().find(|(own, _)| own == family).map(|(_, name)| name.clone()).unwrap_or_default();
        let fonts = self.fonts.clone();
        let items = move |cx: &App| {
            let now = &cx.global::<Environment>().settings.font_family;
            let item = |(family, name): &(FontFamily, SharedString)| {
                let chosen = family.clone();
                Item::new(name.clone(), Rc::new(move |s: &mut Settings| s.font_family = chosen.clone()) as Set).on(family == now)
            };
            fonts.iter().map(item).collect()
        };
        let button = self.menu_button(row.id, row.label.clone(), shown, colors, items, cx);
        let head = div().flex().items_center().justify_between().gap_4().child(name(row.label.clone(), colors)).child(div().w(px(256.)).child(button));
        let example = div()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(color(colors.border))
            .bg(color(colors.foreground).opacity(0.02))
            .font_family(self.example.font.clone())
            .text_size(self.example.size)
            .line_height(gpui::relative(20. / 14.))
            .text_color(color(colors.foreground))
            .child(prose(example));
        div().flex().flex_col().gap_2().child(head).child(example).into_any_element()
    }

    fn schedule(&mut self, row: &Row, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Control::Schedule { on, set, times, note } = &row.control else { return gpui::Empty.into_any_element() };
        let (on, set) = (*on, set.clone());
        let explained = row.about.iter().map(|text| read_about(row.id, text, colors)).chain(on.then(|| read_about("schedule-note", note, colors)));
        let words = div().flex_1().min_w_0().flex().flex_col().gap_1().child(title((row.id, 101_usize), row.label.clone(), colors)).children(explained);
        let switch = switch(row.id, row.label.clone(), on, colors).on_click(move |_, _, cx| change(cx, |settings| set(settings)));
        let head = div().flex().items_start().justify_between().gap_4().child(words).child(switch);
        let times = on.then(|| {
            let times = times.each_ref().map(|(id, name, line)| {
                let read = |text: &str| lettera_theme::time(text).map(f64::from);
                let field = self.number((id, name), line, read, colors, window, cx).w(px(64.)).h(px(28.)).py(px(4.));
                div().flex().items_center().gap_2().sized_as((12., 16.)).text_color(color(colors.muted_foreground)).child(name.clone()).child(field)
            });
            div().flex().items_center().gap_3().children(times)
        });
        div().flex().flex_col().gap_3().child(head).children(times).into_any_element()
    }

    /// What the app is.
    fn identity(id: &'static str, colors: &Palette, cx: &App) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let quiet = color(colors.muted_foreground);
        let head = div()
            .flex()
            .items_end()
            .gap_2()
            .child(div().text_size(px(16.)).line_height(px(24.)).font_weight(FontWeight::SEMIBOLD).text_color(color(colors.foreground)).child("Lettera"))
            .child(div().pb(px(2.)).sized_as((12., 16.)).text_color(quiet).child(format!("{} {}", texts.get("about.version"), version())));
        let part = |name: &str, value: SharedString, is_code: bool| {
            let value = div().flex_1().when(is_code, |value| value.font_family("JetBrains Mono")).child(value);
            div().flex().gap_4().sized_as(SMALL).text_color(quiet).child(div().w(px(42.)).flex_none().child(texts.get(name))).child(value)
        };
        div()
            .id(id)
            .reads(format!("Lettera. {} {}. {}: {}. {}: {}", texts.get("about.version"), version(), texts.get("about.commit"), commit(), texts.get("about.os"), SYSTEM.as_str()))
            .pb_2()
            .child(head)
            .child(
                div().mt_3().flex().flex_col().gap_1().child(part("about.commit", commit().into(), true)).child(part("about.os", SYSTEM.as_str().into(), false)),
            )
            .into_any_element()
    }

    /// To look for a version, and what is new in this one.
    fn versions(colors: &Palette, cx: &App) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let button = |id: &'static str, picture| {
            let name = texts.get(id);
            action(id, name.clone(), Tone::Outline, Size::Medium, colors)
                .debug_selector(|| id.to_owned())
                .child(action_icon(picture, 12., Tone::Outline, colors))
                .child(name)
        };
        let look = update::OFFERED.then(|| button("about.checkForUpdates", "refresh-cw").on_click(|_, _, cx| update::look(true, cx)));
        div().flex().items_center().gap_2().children(look).child(button("about.whatsNew", "sparkles").on_click(does(ShowNews))).into_any_element()
    }

    /// Something that has its look, name included.
    fn alone(&mut self, row: &Row, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match &row.control {
            Control::Fonts => self.fonts(row, colors, cx),
            Control::Schedule { .. } => self.schedule(row, colors, window, cx),
            Control::Keys { shortcut, keys, chosen } => self.keys(row, shortcut, keys, *chosen, colors, cx),
            Control::FirstKeys => link(row.id, row.label.clone(), 12., colors)
                .debug_selector(|| row.id.to_owned())
                .on_click(cx.listener(|this, _, window, cx| {
                    keys::reset(None, cx);
                    window.focus(&this.focus_handle(cx), cx);
                }))
                .into_any_element(),
            Control::Snippets(_) => {
                let words = row.about.clone().unwrap_or_default();
                let words = div().id("snippets-about").reads(words.clone()).sized_as((12., 19.5)).text_color(color(colors.muted_foreground)).child(prose(words));
                div().flex().flex_col().gap_4().child(words).child(self.snippets.clone()).into_any_element()
            }
            Control::Backups => self.backups.clone().into_any_element(),
            Control::Identity => Self::identity(row.id, colors, cx),
            Control::Versions => Self::versions(colors, cx),
            Control::Text => read_about(row.id, &row.label, colors).into_any_element(),
            _ => control(row, colors, cx),
        }
    }

    /// What changes a setting, where its name is around it.
    fn part_of(&mut self, row: &Row, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match &row.control {
            Control::Choices(Look::Menu(width), choices) => {
                let shown = choices.iter().find(|choice| choice.selected).map(|choice| choice.label.clone()).unwrap_or_default();
                let items: Vec<_> = choices.iter().map(|choice| (choice.label.clone(), choice.set.clone(), choice.selected)).collect();
                let items = move |_: &App| items.iter().map(|(label, set, selected)| Item::new(label.clone(), set.clone()).on(*selected)).collect();
                let button = self.menu_button(row.id, row.label.clone(), shown, colors, items, cx);
                div().map(|place| if let Some(width) = width { place.w(px(*width)) } else { place.w_full() }).child(button).into_any_element()
            }
            Control::Number { line, width, unit } => {
                let read = |text: &str| text.parse::<u32>().ok().map(f64::from);
                let field = self.number((row.id, &row.label), line, read, colors, window, cx).w(px(*width));
                let unit = unit.clone().map(|unit| div().sized_as(SMALL).text_color(color(colors.muted_foreground)).child(unit));
                div().flex().items_center().gap_2().child(field).children(unit).into_any_element()
            }
            Control::Folder { with: Some(with), .. } => {
                // The menu is of the panel.
                let with = with.as_ref();
                let words = div().sized_as(SMALL).text_color(color(colors.muted_foreground)).child(with.label.clone());
                let menu = div().flex().items_center().gap_2().child(words).child(self.part_of(with, colors, window, cx));
                crate::settings_controls::folder(row, Some(menu.into_any_element()), colors, cx)
            }
            Control::Mixer => self.mixer.clone().into_any_element(),
            Control::Sync => div().children(self.sync.clone()).into_any_element(),
            _ => control(row, colors, cx),
        }
    }

    fn row(&mut self, row: &Row, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if row.place == Place::Alone {
            return self.alone(row, colors, window, cx);
        }
        let quiet = color(colors.muted_foreground);
        // A switch says its explanation too: the others are texts to read.
        let explained = row.about.as_ref().map(|text| match row.control {
            Control::Switch(..) => about(text, colors).into_any_element(),
            _ => read_about(row.id, text, colors).into_any_element(),
        });
        let part = self.part_of(row, colors, window, cx);
        match (row.place, &row.control) {
            (Place::Noted, Control::Line(scale, _)) => {
                let shown = div().w(px(32.)).flex().justify_end().child(scale.text.clone());
                let scale = line(row.id, row.label.clone(), scale, Track::Thin, colors);
                let line = div().flex().items_center().gap_4().sized_as(SMALL).text_color(quiet);
                line.child(div().w(px(48.)).child(row.label.clone())).child(div().flex_1().my(px(-2.)).child(scale)).child(shown).into_any_element()
            }
            (Place::Noted, _) => {
                let words = div().sized_as(SMALL).text_color(quiet).child(row.label.clone());
                div().flex().flex_col().gap_2().child(words).child(part).children(explained).into_any_element()
            }
            // The number, and its line below.
            (_, Control::Line(scale, reset)) => {
                let shown = div().flex_none().sized_as((12., 16.)).text_color(quiet).child(scale.text.clone());
                let reset = reset.clone().map(|(name, set)| back(row.id, name, colors).on_click(move |_, _, cx| change(cx, |settings| set(settings))));
                let has_reset = reset.is_some();
                let shown = div().flex().flex_none().items_center().gap_2().child(shown).children(reset);
                let head = div().flex().items_center().justify_between().gap_3();
                let name = name(row.label.clone(), colors);
                let body = div().flex().flex_col().gap_1();
                let body = if has_reset {
                    body.child(head.child(div().flex_1().min_w_0().child(name).children(explained)).child(shown))
                } else {
                    body.child(head.child(name).child(shown)).children(explained)
                };
                body.child(div().my(px(2.)).child(part)).into_any_element()
            }
            (Place::Beside, _) => {
                let words = div().flex_1().min_w_0().child(name(row.label.clone(), colors)).children(explained.map(|about| div().mt_0p5().child(about)));
                div().flex().items_start().justify_between().gap_4().child(words).child(div().flex_none().child(part)).into_any_element()
            }
            (Place::Below, _) => {
                let words = div().child(name(row.label.clone(), colors)).children(explained);
                div().flex().flex_col().gap_2().child(words).child(part).into_any_element()
            }
            (_, control) => {
                let title = title((row.id, 101_usize), row.label.clone(), colors);
                let body = div().flex().flex_col();
                let (above, below) = match control {
                    Control::Choices(Look::Tiles, _) => (12., 12.),
                    Control::Choices(Look::Swatches, _) => return body.child(title.mb_3()).child(part).children(explained.map(|about| div().mt_2().child(about))).into_any_element(),
                    // It has its spaces.
                    Control::Sync => (8., 0.),
                    Control::Choices(Look::List, choices) if choices.is_empty() => (4., 0.),
                    Control::Choices(Look::List | Look::Options, _) | Control::Mixer => (4., 16.),
                    _ => (8., 8.),
                };
                body.child(title).children(explained.map(|about| div().mt(px(above)).child(about))).child(div().mt(px(below)).child(part)).into_any_element()
            }
        }
    }

    // The file of the settings.

    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let texts = &cx.global::<Environment>().texts;
        let buttons = [PromptButton::ok(texts.get("settings.reset.action")), PromptButton::cancel(texts.get("common.cancel"))];
        let (question, done) = (texts.get("settings.reset.confirm"), texts.get("settings.reset.success"));
        let answer = window.prompt(PromptLevel::Warning, &question, None, &buttons, cx);
        cx.spawn(async move |this, cx| {
            if answer.await == Ok(0) {
                this.update(cx, |this, cx| {
                    change(cx, Settings::reset);
                    this.message = Some(done);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn export(&mut self, cx: &mut Context<Self>) {
        let text = cx.global::<Environment>().settings.to_json();
        let folder = std::env::home_dir().unwrap_or_default();
        let path = cx.prompt_for_new_path(&folder, Some("lettera-settings.json"));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = path.await else { return };
            let written = lettera_disk::atomic_write(&path, text.as_bytes());
            let key = if written.is_ok() { "settings.export.success" } else { "settings.export.error" };
            this.update(cx, |this, cx| this.say(key, cx)).ok();
        })
        .detach();
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let options = PathPromptOptions { files: true, directories: false, multiple: false, prompt: None };
        let path = cx.prompt_for_paths(options);
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = path.await else { return };
            let read = cx.background_spawn(async move {
                let bytes = lettera_disk::read_capped(paths.first()?).ok()?;
                String::from_utf8(bytes).ok()
            });
            let text = read.await.unwrap_or_default();
            this.update(cx, |this, cx| {
                let object = match json::parse(&text) {
                    Ok(Json::Object(object)) => Some(object),
                    _ => None,
                };
                // Any other file of JSON would only reset everything.
                let known = ["themeMode", "fontFamily", "language", "fontSize"];
                let object = object.filter(|object| known.iter().any(|key| object.get(key).is_some()));
                let Some(object) = object else { return this.say("settings.import.error", cx) };
                let mut ids = 0;
                change(cx, |settings| {
                    settings.import(&object, &mut || {
                        ids += 1;
                        format!("mix-{ids}")
                    });
                });
                this.say("settings.import.success", cx);
            })
            .ok();
        })
        .detach();
    }

    fn say(&mut self, key: &str, cx: &mut Context<Self>) {
        self.tell(cx.global::<Environment>().texts.get(key), cx);
    }

    fn head(&self, colors: &Palette, window: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let texts = &cx.global::<Environment>().texts;
        let title: SharedString = format!("{} — {}", texts.get("settings.title"), texts.get(self.section.key())).into();
        let quiet = color(colors.muted_foreground);
        let has_keys = self.query.focus_handle(cx).is_focused(window);
        let search = field_box(has_keys, colors)
            .debug_selector(|| "settings-search".into())
            .id("settings-search")
            .role(Role::Search)
            .relative()
            .w(px(260.))
            .flex_none()
            .h(px(28.))
            .py(px(4.))
            .pl(px(27.))
            .child(sized("search", 12., quiet).absolute().left(px(7.)).top(px(7.)))
            .child(self.query.clone());
        frame::moves(div().id("settings-head"), window)
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px_4()
            // The three buttons of the system.
            .when(cfg!(target_os = "macos") && !window.is_fullscreen(), |head| head.pl(px(88.)))
            .when(frame::is_ours(window), |head| head.pr(px(frame::BUTTONS + 12.)))
            .py_2()
            .border_b_1()
            .border_color(color(colors.border))
            .bg(gpui::black().opacity(0.02))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap_3()
                    .child(div().flex_none().size(px(24.)).flex().items_center().justify_center().child(sized("grip-horizontal", 14., quiet)))
                    .child(
                        div()
                            .id("settings-title")
                            .role(Role::Heading)
                            .aria_level(2)
                            .aria_label(title.clone())
                            .min_w_0()
                            .truncate()
                            .sized_as((12., 16.))
                            .font_weight(FontWeight::MEDIUM)
                            .child(title.to_uppercase()),
                    ),
            )
            .child(search)
    }

    fn sections(&self, visible: &[Section], colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        const TAB: &str = "settings-tab";
        let texts = &cx.global::<Environment>().texts;
        let count = visible.len();
        let (strong, quiet) = (color(colors.foreground), color(colors.muted_foreground));
        let tabs = visible.iter().enumerate().map(|(ix, &section)| {
            let (name, selected) = (texts.get(section.key()), section == self.section);
            let ring = ring(colors);
            div()
                .id(section.key())
                .group(TAB)
                .debug_selector(|| section.key().to_owned())
                .role(Role::Tab)
                .aria_label(name.clone())
                .aria_selected(selected)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(count)
                .track_focus(&self.tabs[section as usize])
                .tab_index(0)
                .tab_stop(selected)
                .relative()
                .flex()
                .items_center()
                .gap(px(10.))
                .px_3()
                .py_2()
                .rounded_xl()
                .cursor_pointer()
                .sized_as((14., 20.))
                .focus_visible(move |s| s.shadow(ring))
                .text_color(if selected { strong } else { quiet })
                .when(selected, |tab| {
                    let sign = div().absolute().left_0().top_2().bottom_2().w(px(2.)).rounded_full().bg(color(colors.primary));
                    tab.bg(strong.opacity(0.1)).font_weight(FontWeight::MEDIUM).child(sign)
                })
                .when(!selected, |tab| tab.hover(move |s| s.bg(strong.opacity(0.05)).text_color(strong)))
                .child(
                    sized(section.icon(), 16., if selected { strong } else { quiet })
                        .when(!selected, |icon| icon.group_hover(TAB, move |s| s.text_color(strong))),
                )
                .child(div().min_w_0().truncate().child(name))
                .on_key_down(cx.listener(|this, event, window, cx| this.tab_key(event, window, cx)))
                .on_click(cx.listener(move |this, _, window, cx| this.show(section, window, cx)))
        });
        div()
            .id("settings-sections")
            .role(Role::TabList)
            .aria_label(texts.get("settings.title"))
            .aria_orientation(Orientation::Vertical)
            .flex()
            .flex_col()
            .flex_none()
            .gap_0p5()
            .w(px(224.))
            .p_2()
            .overflow_y_scroll()
            .border_r_1()
            .border_color(color(colors.border))
            .children(tabs)
    }

    fn foot(&self, colors: &Palette, cx: &Context<Self>) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let button = |id: &'static str, key: &str, picture, tone| {
            let name = texts.get(key);
            action(id, name.clone(), tone, Size::Medium, colors).debug_selector(|| id.to_owned()).child(action_icon(picture, 12., tone, colors)).child(name)
        };
        let message = self.message.clone().unwrap_or_default();
        let said = div().id("settings-message").role(Role::Status).spoken().aria_label(message.clone()).flex_1().min_w_0().truncate().sized_as(SMALL);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .border_t_1()
            .border_color(color(colors.border))
            .bg(gpui::black().opacity(0.02))
            .child(
                button("settings-reset", "settings.reset.action", "rotate-ccw", Tone::Destructive)
                    .on_click(cx.listener(|this, _, window, cx| this.reset(window, cx))),
            )
            .child(said.text_color(color(colors.muted_foreground)).child(message))
            .child(button("settings-import", "settings.import.action", "upload", Tone::Outline).on_click(cx.listener(|this, _, _, cx| this.import(cx))))
            .child(button("settings-export", "settings.export.action", "download", Tone::Outline).on_click(cx.listener(|this, _, _, cx| this.export(cx))))
    }

    #[cfg(test)]
    pub fn labels(&self, cx: &App) -> Vec<String> {
        let rows = Rows::of(self.section, &self.wanted, cx.global::<Environment>(), cx.try_global());
        rows.rows.iter().map(|row| row.label.to_string()).collect()
    }

    #[cfg(test)]
    pub fn row_with_keys(&self, window: &Window, cx: &App) -> Option<String> {
        let at = self.rows.iter().position(|row| row.contains_focused(window, cx))?;
        self.labels(cx).get(at).cloned()
    }

    #[cfg(test)]
    pub fn query_focus(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }
}

/// Writes in a field what the setting is now.
fn put(view: &Entity<EditorView>, text: SharedString, window: &mut Window, cx: &mut App) {
    let view = view.clone();
    window.defer(cx, move |window, cx| {
        if let Ok(doc) = lettera_doc::plain::document(&text) {
            view.update(cx, |view, cx| view.follow(&doc, window, cx));
        }
    });
}

impl Render for SettingsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let visible = self.visible(cx);
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let (label, none) = (texts.get("settings.title"), texts.get("settings.search.noResults"));
        let name = texts.get(self.section.key());
        let Rows { rows, parts, .. } = Rows::of(self.section, &self.wanted, environment, cx.try_global());
        self.rows.resize_with(rows.len(), || cx.focus_handle());
        let mut before = None;
        let mut drawn = Vec::with_capacity(rows.len());
        for (row, focus) in rows.iter().zip(self.rows.clone()) {
            let Part { title: heading, lined, gap } = &parts[row.part];
            let is_first = before != Some(row.part);
            let space = match before {
                None => 0.,
                Some(_) if is_first => self.section.gap(),
                Some(_) => *gap,
            };
            before = Some(row.part);
            let head = heading.clone().filter(|_| is_first).map(|heading| {
                let gap = if self.section == Section::Shortcuts { 8. } else { 16. };
                title(("settings-part", row.part), heading, &colors).mb(px(gap))
            });
            // The line, with as much place below it as above.
            let line = (*lined && is_first && space > 0.).then(|| {
                let after = if self.section == Section::Daily { 24. } else { 16. };
                div().h(px(1.)).mb(px(after)).bg(color(colors.border))
            });
            let row = self.row(row, &colors, window, cx);
            drawn.push(div().flex_none().pt(px(space)).track_focus(&focus).children(line).children(head).child(row));
        }
        let empty = drawn.is_empty().then(|| {
            let quiet = color(colors.muted_foreground);
            div().id("settings-none").role(Role::Status).spoken().aria_label(none.clone()).sized_as((14., 20.)).italic().text_color(quiet).child(none)
        });
        let body = div()
            .id("settings-body")
            .role(Role::TabPanel)
            .aria_label(name)
            .flex_1()
            .min_w_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .p_5()
            .flex()
            .flex_col()
            .children(drawn)
            .children(empty);
        div()
            .id("settings")
            .key_context("Overlay Lettera")
            .track_focus(&self.focus)
            .role(Role::Main)
            .aria_label(label)
            .on_action(|_: &Dismiss, window, _| window.remove_window())
            .on_action(|_: &CloseTab, window, _| window.remove_window())
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| this.step(false, window, cx)))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .overflow_hidden()
            .font_family("Inter")
            .text_size(px(13.))
            .bg(color(colors.background))
            .text_color(color(colors.foreground))
            .child(self.head(&colors, window, cx))
            .child(div().flex().flex_1().min_h_0().child(self.sections(&visible, &colors, cx)).child(body))
            .child(self.foot(&colors, cx))
            .children(self.menu.as_ref().map(|(_, menu, _)| menu.clone()))
            .children(frame::is_ours(window).then(|| frame::buttons(|(), window, _| window.remove_window(), &colors, window, cx)))
            .children(LetteraWindow::resize_edges(window))
    }
}
