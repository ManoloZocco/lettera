//! The app in windows without a screen, with real files in a folder of their own: what is checked is
//! what is on the disk and what the window shows after the keys and the answers of the user.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use gpui::{AnyWindowHandle, Entity, TestAppContext, VisualTestContext};
use lettera_config::ambient::{Channel, Variant};
use lettera_config::settings::{FocusScope, FontFamily, Settings, TypingSound};
use lettera_sound::ambient::Status;
use lettera_sound::files::{self, Recording};
use lettera_workspace::panes::{Kind, Split, TabId};
use tempfile::TempDir;

use crate::cards_panel::Section;
use crate::side::Panel;
use crate::export::Format;
use crate::modes::Mode;
use crate::settings_panel::SettingsPanel;
use crate::sound::{self, Sounds, Source};
use crate::{Environment, LetteraWindow, Start, prepare};

/// The sounds without a card, that nobody hears; and without a network.
pub(crate) fn sounds(cx: &mut gpui::App) {
    cx.set_global(crate::web::Web(Arc::new(|_, _, _| Err("no network".into()))));
    let folder = cx.global::<Environment>().config_dir.join("sounds");
    let source = Source { fetch: Arc::new(|_, _| Err("no network".into())), is: Recording::is, decode: Recording::decode };
    sound::install(false, folder, source, cx);
    cx.intercept_keystrokes(|event, _, cx| sound::pressed(&event.keystroke, cx)).detach();
}

struct Test<'a> {
    window: Entity<LetteraWindow>,
    /// The window of the documents, and the one that the user is in.
    main: AnyWindowHandle,
    at: AnyWindowHandle,
    cx: &'a mut VisualTestContext,
    folder: &'a TempDir,
}

fn settings() -> Settings {
    Settings { language: "it".into(), smart_typography: false, spellcheck: false, ..Settings::default() }
}

/// Opens a window. What the app keeps is in `folder/config`.
fn start<'a>(folder: &'a TempDir, settings: Settings, cx: &'a mut TestAppContext) -> Test<'a> {
    let config = folder.path().join("config");
    cx.update(|cx| prepare(Environment::new(config, settings), cx));
    let (window, cx) = cx.add_window_view(|window, cx| {
        let mut this = LetteraWindow::new(window, cx);
        this.restore(window, cx);
        this
    });
    cx.update(|window, _| window.activate_window());
    cx.run_until_parked();
    whole(window, cx, folder)
}

fn whole<'a>(window: Entity<LetteraWindow>, cx: &'a mut VisualTestContext, folder: &'a TempDir) -> Test<'a> {
    let main = cx.update(|window, _| window.window_handle());
    Test { window, main, at: main, cx, folder }
}

impl Test<'_> {
    fn path(&self, name: &str) -> String {
        // As the system writes it: on Windows, not with both separators.
        name.split('/').fold(self.folder.path().to_owned(), |path, part| path.join(part)).to_string_lossy().into_owned()
    }

    fn put(&self, name: &str, text: &str) -> String {
        std::fs::write(self.path(name), text).unwrap();
        self.path(name)
    }

    fn on_disk(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap().trim_end().to_owned()
    }

    /// Writes a file as another app would, a while after.
    fn put_from_outside(&self, name: &str, text: &str) {
        let path = self.put(name, text);
        let later = SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
    }

    fn open(&mut self, name: &str) -> &mut Self {
        let path = self.path(name);
        self.window.update_in(self.cx, |this, window, cx| this.open(&path, None, window, cx).detach());
        self.cx.run_until_parked();
        self
    }

    fn write(&mut self, text: &str) -> &mut Self {
        self.cx.simulate_input(text);
        self
    }

    /// Presses some keys; `mod` is the command key on macOS, and control elsewhere. With it, the arrows up and down
    /// go to the ends of the document: elsewhere they are other keys.
    fn keys(&mut self, keys: &str) -> &mut Self {
        let keys = if cfg!(target_os = "macos") {
            keys.replace("mod", "cmd")
        } else {
            keys.replace("mod-up", "ctrl-home").replace("mod-down", "ctrl-end").replace("mod", "ctrl")
        };
        for key in keys.split(' ') {
            self.cx.simulate_keystrokes(key);
            self.follow();
        }
        self
    }

    /// The keys and the mouse go to the window that is in front: the settings have one of their own.
    fn follow(&mut self) {
        self.cx.run_until_parked();
        let app: &mut TestAppContext = self.cx;
        let windows = app.update(|cx| cx.windows());
        let front = app.update(|cx| cx.active_window()).filter(|window| windows.contains(window)).unwrap_or(self.main);
        if front == self.at || !windows.contains(&front) {
            return;
        }
        self.at = front;
        self.cx = VisualTestContext::from_window(front, self.cx).into_mut();
        self.cx.update(|window, _| window.activate_window());
        self.cx.run_until_parked();
    }

    /// The window of the documents, also when it is behind the settings.
    fn behind(&mut self) -> VisualTestContext {
        VisualTestContext::from_window(self.main, self.cx)
    }

    fn settings_panel(&mut self) -> Entity<SettingsPanel> {
        let app: &mut TestAppContext = self.cx;
        app.update(|cx| crate::settings_panel::window(cx).unwrap().entity(cx).unwrap())
    }

    /// Runs a command, as from the menu bar.
    fn does(&mut self, what: impl gpui::Action) -> &mut Self {
        self.cx.update(|window, cx| window.dispatch_action(Box::new(what), cx));
        self.follow();
        self
    }

    /// Puts the keys in the search of the settings.
    fn search_settings(&mut self, text: &str) -> &mut Self {
        let panel = self.settings_panel();
        let focus = panel.read_with(self.cx, |panel, cx| panel.query_focus(cx));
        self.cx.update(|window, cx| window.focus(&focus, cx));
        self.cx.run_until_parked();
        self.write(text)
    }

    fn wait(&mut self, seconds: f32) -> &mut Self {
        self.cx.executor().advance_clock(Duration::from_secs_f32(seconds));
        self.cx.run_until_parked();
        self
    }

    fn answer(&mut self, button: &str) -> &mut Self {
        self.cx.simulate_prompt_answer(button);
        self.follow();
        self
    }

    /// The tabs of a pane, with a star on what is not saved.
    fn tabs(&mut self, pane: usize) -> Vec<String> {
        self.window.read_with(self.cx, |this, _| {
            let tabs = this.panes.panes()[pane].tabs().iter();
            tabs.map(|tab| format!("{}{}", tab.title, if tab.unsaved { "*" } else { "" })).collect()
        })
    }

    fn active(&mut self) -> TabId {
        self.window.read_with(self.cx, |this, _| this.panes.active().unwrap().id())
    }

    /// The text that an editor shows.
    fn shown(&mut self, pane: usize) -> String {
        let mut cx = self.behind();
        self.window.update_in(&mut cx, |this, window, cx| {
            let id = this.panes.panes()[pane].active().unwrap().id();
            let view = this.view(id, window, cx).unwrap();
            view.read(cx).editor().state().doc().text_content()
        })
    }

    fn notices(&mut self) -> Vec<String> {
        self.window.read_with(self.cx, |this, _| this.notices.iter().map(|n| n.text.to_string()).collect())
    }

    /// Clicks the button of the only notice that has one.
    fn remedy(&mut self) {
        self.window.update_in(self.cx, |this, window, cx| {
            let found = this.notices.iter().find_map(|n| Some((n.key.clone(), n.button.clone()?.1)));
            let (key, remedy) = found.unwrap();
            this.remedy(&key, &remedy, window, cx);
        });
        self.cx.run_until_parked();
    }

    /// Clicks the red button. True if the window goes at once.
    fn close_window(&mut self) -> bool {
        let closed = self.cx.simulate_close();
        self.cx.run_until_parked();
        closed
    }

    fn is_open(&mut self) -> bool {
        !self.cx.cx.update(|cx| cx.windows()).is_empty()
    }

    fn save_panel(&mut self, name: &str) {
        let path = PathBuf::from(self.path(name));
        self.cx.simulate_new_path_selection(|_| Some(path));
        self.cx.run_until_parked();
    }
}

// Writing and saving.

#[gpui::test]
fn what_is_written_is_saved_after_a_pause(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "---\ntitolo: Uno\n---\n\ndopo");
    test.open("uno.md").write("prima ");
    assert_eq!(test.tabs(0), ["uno*"]);
    test.wait(1.5).write("e ").wait(1.5);
    assert_eq!(test.tabs(0), ["uno*"], "the wait starts again at each key");
    test.wait(0.6);
    assert_eq!(test.tabs(0), ["uno"]);
    assert_eq!(test.on_disk("uno.md"), "---\ntitolo: Uno\n---\n\nprima e dopo");
}

#[gpui::test]
fn who_never_stops_writing_is_saved_anyway(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "");
    test.open("uno.md");
    for _ in 0..29 {
        test.write("a").wait(1.);
    }
    assert_eq!(test.on_disk("uno.md"), "");
    test.write("a").wait(1.1);
    assert_eq!(test.on_disk("uno.md"), "a".repeat(30));
}

#[gpui::test]
fn with_the_automatic_save_off_a_file_is_saved_by_hand_or_going_away(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { auto_save_interval: 0., ..settings() }, cx);
    test.put("uno.md", "");
    test.open("uno.md").write("ciao").wait(60.);
    assert_eq!(test.on_disk("uno.md"), "");
    test.keys("mod-s");
    assert_eq!(test.on_disk("uno.md"), "ciao");
    test.write("!");
    test.cx.deactivate_window();
    assert_eq!(test.on_disk("uno.md"), "ciao!");
}

#[gpui::test]
fn keys_typed_during_the_write_stay_to_be_saved(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "");
    test.open("uno.md").write("prima");
    let id = test.active();
    test.window.update_in(test.cx, |this, window, cx| this.save(id, window, cx).detach());
    while test.window.read_with(test.cx, |this, _| this.saving == 0) {
        assert!(test.cx.executor().tick(), "the save has to start");
    }
    test.window.update_in(test.cx, |this, window, cx| {
        let view = this.view(id, window, cx).unwrap();
        view.update(cx, |view, cx| view.run(window, cx, |tr| tr.insert_text(" e dopo").map(|()| true)));
    });
    test.cx.run_until_parked();
    assert_eq!(test.on_disk("uno.md"), "prima");
    assert_eq!(test.tabs(0), ["uno*"]);
    test.wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "prima e dopo");
    assert_eq!(test.tabs(0), ["uno"]);
}

#[gpui::test]
fn each_file_keeps_its_own_text_when_the_tab_changes_before_the_save(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").write("1 ").open("due.md").write("2 ").keys("ctrl-tab").wait(2.1);
    assert_eq!((test.on_disk("uno.md"), test.on_disk("due.md")), ("1 uno".into(), "2 due".into()));
    assert_eq!(test.tabs(0), ["uno", "due"]);
}

#[gpui::test]
fn coming_back_to_a_tab_finds_its_text_and_its_undo(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").write("1 ").open("due.md").write("2 ").keys("ctrl-tab");
    assert_eq!(test.shown(0), "1 uno");
    test.keys("mod-z");
    assert_eq!(test.shown(0), "uno");
    test.keys("ctrl-shift-tab");
    assert_eq!(test.shown(0), "2 due");
}

#[gpui::test]
fn a_new_document_asks_for_its_file(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-n").write("ciao").wait(60.);
    assert_eq!(test.tabs(0), ["Senza titolo*"]);
    test.keys("mod-s");
    test.save_panel("nuovo");
    assert_eq!(test.tabs(0), ["nuovo"]);
    assert_eq!(test.on_disk("nuovo.md"), "ciao");
    test.write("!").wait(2.1);
    assert_eq!(test.on_disk("nuovo.md"), "ciao!");
}

#[gpui::test]
fn a_name_without_extension_does_not_write_over_another_file(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("nota.md", "già qui");
    test.keys("mod-n").write("ciao").keys("mod-s");
    test.save_panel("nota");
    assert_eq!((test.on_disk("nota.md"), test.on_disk("nota")), ("già qui".into(), "ciao".into()));
}

#[gpui::test]
fn save_as_is_for_the_tab_it_was_asked_for(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("due.md").open("uno.md").write("1 ").keys("mod-shift-s ctrl-tab");
    assert_eq!(test.shown(0), "due");
    test.save_panel("copia.md");
    assert_eq!((test.on_disk("copia.md"), test.on_disk("due.md")), ("1 uno".into(), "due".into()));
    assert_eq!(test.tabs(0), ["due", "copia"]);
}

#[cfg(unix)]
#[gpui::test]
fn a_read_only_file_says_so_and_keeps_the_changes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let path = test.put("uno.md", "uno");
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();
    test.open("uno.md").write("1 ").wait(2.1);
    assert_eq!(test.tabs(0), ["uno*"]);
    assert!(test.notices()[0].contains("«uno.md»: è in sola lettura"), "{:?}", test.notices());
    test.close_window();
    test.answer("Salva e chiudi");
    assert!(test.is_open());
    assert_eq!(test.on_disk("uno.md"), "uno");
}

#[gpui::test]
fn save_as_over_an_open_file_loses_nothing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "---\na: 1\n---\n\nuno");
    test.put("due.md", "---\nb: 2\n---\n\ndue");
    test.open("due.md").open("uno.md").keys("mod-shift-s");
    test.save_panel("due.md");
    assert_eq!(test.tabs(0), ["due"]);
    test.write("e ").wait(2.1);
    assert_eq!(test.on_disk("due.md"), "---\na: 1\n---\n\ne uno", "the head goes with it");

    test.put("tre.md", "tre");
    test.open("tre.md").write("mio ").open("uno.md").keys("mod-shift-s");
    test.save_panel("tre.md");
    assert_eq!(test.tabs(0), ["due", "tre*", "tre"]);
    test.keys("ctrl-shift-tab").wait(5.);
    assert_eq!((test.shown(0), test.tabs(0)[1].as_str()), ("mio tre".into(), "tre*"));
    assert!(test.on_disk("tre.md").ends_with("uno"));
}

#[gpui::test]
fn a_character_that_the_file_cannot_have_goes_in_a_new_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::write(test.path("vecchio.md"), b"perch\xe9").unwrap();
    test.open("vecchio.md").write("😀 ").wait(2.1);
    assert_eq!(test.tabs(0), ["vecchio*"]);
    assert!(test.notices()[0].contains("«vecchio.md»") && test.notices()[0].contains("(Windows-1252)"));
    test.keys("mod-shift-s");
    test.save_panel("nuovo.md");
    assert_eq!((test.on_disk("nuovo.md"), test.tabs(0)), ("😀 perché".into(), vec!["nuovo".to_owned()]));
}

// Cards.

const CARDS: &str = "---\ncardMode: true\ntitle: Diario\n---\n\n<!-- card: {} -->\n\nuna\n\n---\n\n<!-- card: {} -->\n\ndue\n";

impl Test<'_> {
    /// The texts of the cards that are on the screen.
    fn cards(&mut self) -> Vec<String> {
        self.window.read_with(self.cx, |this, _| {
            let deck = this.panes.active().and_then(|tab| tab.content.deck.clone());
            deck.iter().flat_map(|deck| &deck.cards).map(|card| card.doc.text_content()).collect()
        })
    }
}

#[gpui::test]
fn a_deck_whose_look_cannot_be_read_opens_as_its_source(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let text = "---\ncardMode: true\nfonts: *a\n---\n\n<!-- card: {} -->\n\nuna";
    test.put("carte.md", text);
    test.open("carte.md");
    test.window.read_with(test.cx, |this, _| {
        let tab = this.panes.active().unwrap();
        assert!(tab.content.is_plain() && tab.content.to_text().unwrap().contains("*a"));
    });
}

#[gpui::test]
fn a_card_is_written_and_saved_in_its_deck(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    assert_eq!(test.cards(), ["una", "due"]);
    // Only to look at it changes nothing.
    test.wait(3.);
    assert_eq!(test.on_disk("carte.md"), CARDS.trim_end());
    test.write("Ora ").wait(3.);
    assert_eq!(test.cards(), ["Ora una", "due"]);
    let text = test.on_disk("carte.md");
    assert!(text.contains("title: Diario") && text.contains("Ora una") && text.contains("due"), "{text}");
}

#[gpui::test]
fn cards_are_added_moved_and_thrown_away(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    test.keys("mod-shift-enter").write("mezzo");
    assert_eq!(test.cards(), ["una", "mezzo", "due"]);
    test.keys("mod-shift-down");
    assert_eq!(test.cards(), ["una", "due", "mezzo"]);
    test.write("in ");
    // What was written after a change of the cards stays when it is undone.
    test.keys("mod-alt-z");
    assert_eq!(test.cards().len(), 3);
    assert!(test.cards()[1].contains("in ") && test.cards()[2] == "due", "{:?}", test.cards());
    test.click("cards-view-1").click("thumbnail-0").click("card-delete-0");
    test.answer("Annulla");
    assert_eq!(test.cards().len(), 3);
    test.click("card-delete-0");
    test.answer("Elimina");
    assert_eq!((test.cards().len(), test.cards()[1].as_str()), (2, "due"));
}

#[gpui::test]
fn a_document_becomes_cards_and_comes_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let paragraph = "parola ".repeat(120);
    let text = format!("---\ntitle: Diario\n---\n\n# Titolo\n\n{0}\n\n{0}\n\n{0}\n", paragraph.trim());
    test.put("a.md", &text);
    test.open("a.md");
    test.window.update_in(test.cx, |this, window, cx| this.toggle_cards(window, cx));
    test.write("Il ").wait(3.);
    let cards = test.cards();
    assert!(cards.len() > 1 && cards[0].starts_with("Il Titolo"), "{}", cards.len());
    assert!(test.on_disk("a.md").contains("cardMode: true") && test.on_disk("a.md").contains("title: Diario"));
    test.click("cards-leave");
    test.wait(3.);
    let back = test.on_disk("a.md");
    assert!(!back.contains("cardMode") && back.starts_with("---\ntitle: Diario\n---\n\n# Il Titolo"), "{back}");
    assert!(back.contains("\n---\n\nparola"), "{back}");
}

#[gpui::test]
fn who_only_looks_at_the_cards_finds_the_document_as_it_was(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let paragraph = "parola ".repeat(120);
    // Not as the app writes it: the file must not be written again.
    let text = format!("---\ntitle:   Diario\n---\n\nTitolo\n===\n\n{0}\n\n{0}\n\n* uno\n\n{0}\n", paragraph.trim());
    test.put("a.md", &text);
    test.open("a.md");
    let toggle = |test: &mut Test| {
        test.window.update_in(test.cx, |this, window, cx| this.toggle_cards(window, cx));
        test.wait(3.);
    };
    let unsaved = |test: &mut Test| test.window.read_with(test.cx, |this, _| this.panes.active().unwrap().unsaved);
    toggle(&mut test);
    assert!(test.cards().len() > 1 && !unsaved(&mut test));
    toggle(&mut test);
    assert!(test.cards().is_empty() && !unsaved(&mut test));
    assert_eq!(std::fs::read_to_string(test.path("a.md")).unwrap(), text);

    // The cards were saved, and then are as they were made: the file has the document again.
    toggle(&mut test);
    test.write("x").wait(3.);
    assert!(test.on_disk("a.md").contains("cardMode: true"));
    test.keys("backspace").wait(3.);
    toggle(&mut test);
    let back = test.on_disk("a.md");
    assert!(back.starts_with("---\ntitle:   Diario\n---\n\n# Titolo\n\nparola") && !back.contains("\n---\n\nparola"), "{back}");
}

#[gpui::test]
fn the_letters_of_a_card_get_smaller_until_the_text_is_in_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", &CARDS.replace("una", &"Una parola. ".repeat(600)).replace("due", &"parola ".repeat(150)));
    test.open("carte.md");
    test.write("x");
    let sizes = test.window.read_with(test.cx, |this, _| {
        let deck = this.panes.active().unwrap().content.deck.clone().unwrap();
        deck.cards.iter().map(|card| card.own.font_size).collect::<Vec<_>>()
    });
    assert!(sizes[1].is_some_and(|size| size > 7. && size < 18.), "{sizes:?}");
    assert_eq!(sizes[0], Some(7.));
    let before = test.cards().len();
    test.click("card-divide-0");
    assert!(test.cards().len() > before);
}

#[gpui::test]
fn the_look_of_the_cards_is_chosen_in_the_panel(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    // Who comes to a deck finds its settings in the sidebar.
    test.card_settings();
    test.click("cardSettings.aspectRatio-0").click("card-color-1").click("cardSettings.fontSize+").wait(3.);
    let text = test.on_disk("carte.md");
    assert!(text.contains("aspectRatio: 1:1") && text.contains("#000000") && text.contains("fontSize: 19"), "{text}");
    // The button of the bar hides them, and shows them again.
    test.click("cards-panel");
    assert!(test.cx.debug_bounds("card-settings").is_none());
    test.click("cards-panel");
    assert!(test.cx.debug_bounds("card-settings").is_some());
    // Without cards there is no panel for them.
    test.click("cards-leave").wait(1.);
    assert!(test.cx.debug_bounds("card-settings").is_none() && test.cx.debug_bounds("sidebar.cardSettings").is_none());
    assert_eq!(test.window.read_with(test.cx, |this, _| this.panel), Panel::Files);
}

#[gpui::test]
fn a_color_of_the_cards_opens_the_others(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    test.card_settings();
    test.click("card-pick-Color").click("card-swatch-12").wait(3.);
    assert!(test.on_disk("carte.md").contains("#ef4444"));
    // The code of a color can be written: half of one changes nothing, and does not stay there.
    test.click("card-field-Color").keys("mod-a").write("#0ea").wait(3.);
    assert!(test.on_disk("carte.md").contains("#0ea"), "{}", test.on_disk("carte.md"));
    test.keys("mod-a").write("#12").keys("escape").wait(3.);
    assert!(test.cx.debug_bounds("card-pop").is_none() && test.on_disk("carte.md").contains("#0ea"));
    // A gradient starts from the color that there was, and has its own colors.
    test.click("cardSettings.gradient").click("card-pick-To").click("card-swatch-20").click("card-swatch-21").click("card-pick-To").wait(3.);
    assert!(test.cx.debug_bounds("card-pop").is_none());
    let text = test.on_disk("carte.md");
    assert!(text.contains("from: \"#0ea\"") && text.contains("to: \"#6366f1\""), "{text}");
}

#[gpui::test]
fn the_margins_of_the_cards_can_be_written(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    test.card_settings();
    let now = |test: &mut Test| {
        let deck = test.window.read_with(test.cx, |this, _| this.panes.active().unwrap().content.deck.clone().unwrap());
        (deck.settings.margins.top, deck.settings.margins_level(), deck.settings.font_size)
    };
    let (usual, level, size) = now(&mut test);
    assert!(level.is_some());
    test.click("card-advanced-Margins").click("card-field-Top").keys("mod-a").write("9999");
    // There is always some room for the text, and none of the three levels is the one of now.
    assert_eq!(now(&mut test), (228., None, size));
    test.keys("down");
    assert_eq!(now(&mut test).0, 227.);
    test.click("cardSettings.fontSize+").click("card-reset");
    // Only the margins come back.
    assert_eq!(now(&mut test), (usual, level, size + 1.));
    // A size that is still too small waits for the rest of it.
    test.click("card-field-Size").keys("mod-a").write("2");
    assert_eq!(now(&mut test).2, size + 1.);
    test.write("4");
    assert_eq!(now(&mut test).2, 24.);
}

#[gpui::test]
fn the_keys_move_a_card_from_its_handle(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", &format!("{CARDS}\n---\n\ntre\n"));
    test.open("carte.md");
    let all = test.cards();
    assert_eq!(all.len(), 3);
    test.click("card-handle-0").keys("space down down");
    assert_eq!(test.cards(), [all[1].clone(), all[2].clone(), all[0].clone()]);
    // Escape puts it back; Space leaves it where it is.
    test.keys("escape");
    assert_eq!(test.cards(), all);
    test.keys("space down space down");
    assert_eq!(test.cards(), [all[1].clone(), all[0].clone(), all[2].clone()]);
    test.keys("mod-alt-z");
    assert_eq!(test.cards(), all);
}

#[gpui::test]
fn all_the_cards_on_the_screen_lead_to_each_of_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    test.click("cards-view-1").click("thumbnail-1").write("di ");
    assert_eq!(test.cards(), ["una", "di due"]);
}

#[gpui::test]
fn the_same_deck_in_two_panes_is_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    test.keys("mod-shift-\\");
    test.open("carte.md");
    test.write("ecco ");
    test.window.read_with(test.cx, |this, cx| {
        assert_eq!(this.decks.len(), 2);
        for (cards, _) in this.decks.values() {
            assert_eq!(cards.read(cx).view().read(cx).editor().state().doc().text_content(), "ecco una");
        }
    });
}

#[gpui::test]
fn the_cards_are_exported_as_the_panel_says(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    let size = |data: &[u8]| {
        let picture = image::load_from_memory(data).unwrap();
        (picture.width(), picture.height())
    };
    test.click("cards-export").click("card-export").save_panel("una.png");
    assert_eq!(size(&std::fs::read(test.path("una.png")).unwrap()), (2160, 3840));
    // It is closed, and comes back as it was.
    assert!(test.cx.debug_bounds("card-pop").is_none());
    test.click("cards-export").click("cardSettings.exportFormat-1").click("cardSettings.resolution-0").click("card-export").save_panel("una.jpg");
    assert_eq!(size(&std::fs::read(test.path("una.jpg")).unwrap()), (1080, 1920));
    // Each card in its file; the second time they do not take the place of the first.
    test.click("cards-export").click("cardSettings.scope-1").click("cards-export");
    for _ in 0..2 {
        test.click("cards-export").click("card-export");
        test.cx.simulate_path_prompt_response(|_| Some(vec![folder.path().to_owned()]));
        test.cx.run_until_parked();
    }
    for name in ["slide-01.jpg", "slide-02.jpg", "cards/slide-01.jpg", "cards/slide-02.jpg"] {
        assert!(folder.path().join(name).exists(), "{name}");
    }
    test.click("cards-export").click("cardSettings.zip").click("card-export").save_panel("tutte.zip");
    let zip = zip::ZipArchive::new(std::fs::File::open(test.path("tutte.zip")).unwrap()).unwrap();
    assert_eq!(zip.file_names().map(|name| name.unwrap().into_owned()).collect::<Vec<_>>(), ["slide-01.jpg", "slide-02.jpg"]);
    test.click("cards-export").click("cardSettings.exportFormat-2");
    // A PDF has neither pixels nor many files.
    assert!(test.cx.debug_bounds("cardSettings.zip").is_none() && test.cx.debug_bounds("cardSettings.resolution-0").is_none());
    test.click("card-export").save_panel("tutte.pdf");
    assert!(std::fs::read(test.path("tutte.pdf")).unwrap().starts_with(b"%PDF"));
    test.keys("mod-shift-c");
    let copied = test.cx.update(|_, cx| cx.read_from_clipboard()).unwrap();
    assert!(matches!(copied.entries()[0], gpui::ClipboardEntry::Image(_)));
    assert_eq!(test.notices(), ["Copiato negli appunti"]);
}

#[gpui::test]
fn a_look_of_the_cards_is_saved_for_the_next_decks(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    test.window.update_in(test.cx, |this, window, cx| {
        for (cards, _) in this.decks.values() {
            cards.update(cx, |cards, cx| {
                cards.open = vec![Section::Presets];
                cards.change(|settings| settings.font_size = 30., window, cx);
            });
        }
    });
    test.card_settings();
    // Escape takes back the button, and saves nothing.
    test.click("card-preset-new").write("Prova").keys("escape");
    assert!(test.cx.debug_bounds("card-preset-0").is_none());
    test.click("card-preset-new").write("Grande").keys("enter");
    test.window.update_in(test.cx, |this, window, cx| {
        for (cards, _) in this.decks.values() {
            cards.update(cx, |cards, cx| cards.change(|settings| settings.font_size = 18., window, cx));
        }
    });
    test.wait(3.);
    assert!(test.on_disk("carte.md").contains("fontSize: 18"));
    test.click("card-preset-0").wait(3.);
    assert!(test.on_disk("carte.md").contains("fontSize: 30") && test.on_disk("carte.md").contains("title: Diario"));
    // They are in a file, for the next time.
    let names = |test: &mut Test| {
        let folder = test.cx.update(|_, cx| cx.global::<Environment>().config_dir.clone());
        Environment::load(folder).presets.into_iter().map(|preset| preset.name).collect::<Vec<_>>()
    };
    assert_eq!(names(&mut test), ["Grande"]);
    test.click("card-preset-delete-0").answer("Elimina");
    assert!(names(&mut test).is_empty());
}

#[gpui::test]
fn a_heading_leads_to_its_card(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", &CARDS.replace("due", "# Seconda"));
    test.open("carte.md").wait(1.);
    let pos = test.window.read_with(test.cx, |this, _| this.outline[0].pos);
    test.window.update_in(test.cx, |this, window, cx| {
        let id = this.panes.active().unwrap().id();
        this.select_in(id, pos + 1, pos + 1, window, cx);
    });
    test.write("La ");
    assert_eq!(test.cards(), ["una", "La Seconda"]);
    assert!(test.window.read_with(test.cx, |this, _| this.status.cursor > pos));
}

#[gpui::test]
fn a_deck_has_nothing_to_do_with_the_other_tabs(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("grandi.md", &CARDS.replace("cardMode: true", "cardMode: true\nfontSize: 30"));
    test.put("piccole.md", &CARDS.replace("cardMode: true", "cardMode: true\nfontSize: 12"));
    test.put("testo.md", "testo");
    test.open("testo.md").open("grandi.md").open("piccole.md");
    // It is saved also if the user goes to another tab at once.
    test.write("ecco ");
    test.open("testo.md").wait(3.);
    let text = test.on_disk("piccole.md");
    assert!(text.contains("fontSize: 12") && text.contains("ecco una"), "{text}");
    test.open("grandi.md").write("poi ").wait(3.);
    let text = test.on_disk("grandi.md");
    assert!(text.contains("fontSize: 30") && text.contains("poi una"), "{text}");
    assert_eq!((test.on_disk("testo.md"), test.tabs(0)), ("testo".into(), vec!["testo".to_owned(), "grandi".into(), "piccole".into()]));
}

#[gpui::test]
fn a_version_of_a_deck_is_taken_back_also_from_before_the_cards(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    let id = test.active();
    let mut put = |text: &str| {
        let document = crate::document::Document::of("carte.md", text).unwrap();
        test.window.update_in(test.cx, |this, window, cx| assert!(this.put(id, &document, window, cx)));
        test.wait(3.);
        (test.cards(), test.shown(0), test.on_disk("carte.md"))
    };
    let (cards, shown, text) = put(&CARDS.replace("una", "di prima"));
    assert_eq!((cards.len(), shown.as_str()), (2, "di prima"));
    assert!(text.contains("di prima"));
    let (cards, shown, text) = put("---\ntitolo: x\n---\n\nprima delle card");
    assert_eq!((cards.len(), shown.as_str(), text.as_str()), (0, "prima delle card", "---\ntitolo: x\n---\n\nprima delle card"));
    test.write("e ").wait(3.);
    assert!(test.on_disk("carte.md").ends_with("e prima delle card"));
}

#[gpui::test]
fn a_deck_that_no_file_has_keeps_the_window_open(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-n").write("testo");
    test.window.update_in(test.cx, |this, window, cx| this.toggle_cards(window, cx));
    test.write("altro ");
    assert_eq!(test.cards(), ["altro testo"]);
    assert!(!test.can(&crate::menus::TogglePreview) && test.can(&lettera_editor::actions::Bold));
    assert!(!test.close_window());
    test.answer("Annulla");
    assert!(test.is_open());
}

#[gpui::test]
fn the_settings_of_the_cards_are_read_out_loud(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    test.window.update_in(test.cx, |this, _, cx| {
        for (cards, _) in this.decks.values() {
            cards.update(cx, |cards, cx| {
                cards.open = vec![Section::Elements, Section::Margins, Section::Typography];
                cx.notify();
            });
        }
    });
    test.card_settings();
    assert_eq!(test.names("Switch").len(), 3);
    assert!(test.names("Switch").iter().all(|name| !name.is_empty()));
    // A number is a field, between the buttons that make it smaller and bigger.
    assert!(test.names("Button").contains(&"Diminuisci: Dimensione font".to_owned()) && test.names("Button").contains(&"Aumenta: Dimensione font".to_owned()));
    let tree: serde_json::Value = serde_json::from_str(&test.spoken()).unwrap();
    let nodes: Vec<_> = tree["nodes"].as_object().unwrap().values().map(|node| node["aria"].clone()).collect();
    let find = |label: &str| nodes.iter().find(|node| node["label"] == label).cloned().unwrap_or_else(|| panic!("{label}"));
    assert_ne!(find("Dimensione font")["role"], "Button");
    assert_eq!(find("Allinea a sinistra")["toggled"], "True", "{}", find("Allinea a sinistra"));
    assert_eq!(find("Allinea a destra")["toggled"], "False");
    assert_eq!((find("Tipografia")["expanded"].as_bool(), find("Canvas")["expanded"].as_bool()), (Some(true), Some(false)));
    // The colors have a name, in the language of the app.
    test.click("card-section-Canvas");
    let names = test.names("Button");
    assert!(names.contains(&"Crema".to_owned()) && names.contains(&"Azzurro pastello".to_owned()), "{names:?}");
    assert!(names.contains(&"Scegli il colore: Sfondo (colore attuale #ffffff)".to_owned()), "{names:?}");
}

#[gpui::test]
fn a_deck_with_changes_is_not_read_again_for_the_other_pane(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    // Nothing is saved by itself.
    let mut test = start(&folder, Settings { auto_save_interval: 0., ..settings() }, cx);
    test.put("carte.md", CARDS);
    test.open("carte.md").write("ecco ");
    test.keys("mod-shift-\\");
    test.open("carte.md").write("poi ").keys("mod-s");
    let text = test.on_disk("carte.md");
    assert!(text.contains("ecco ") && text.contains("poi "), "{text}");
}

#[gpui::test]
fn a_source_that_says_that_it_is_a_deck_becomes_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno\n\ndue");
    test.open("uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.toggle_preview(window, cx));
    test.cx.run_until_parked();
    test.keys("mod-up").write("---").keys("enter").write("cardMode: true").keys("enter").write("---").keys("enter enter").wait(3.);
    test.window.update_in(test.cx, |this, window, cx| this.toggle_preview(window, cx));
    test.wait(3.);
    assert_eq!(test.cards().len(), 1, "{:?}", test.on_disk("uno.md"));
    let text = test.on_disk("uno.md");
    assert!(text.contains("uno\n\ndue"), "{text}");
}

#[gpui::test]
fn the_keys_of_the_cards_are_not_for_the_fields_beside_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md");
    // With the cursor in a card, they are for it, and not for its text.
    test.keys("mod-shift-c");
    assert_eq!(test.notices(), ["Copiato negli appunti"]);
    assert_eq!(test.cards(), ["una", "due"]);
    test.keys("mod-shift-down");
    assert_eq!(test.cards(), ["due", "una"]);
    test.keys("mod-shift-backspace").answer("Elimina");
    assert_eq!(test.cards(), ["due"]);
    test.keys("mod-alt-z");
    assert_eq!(test.cards(), ["due", "una"]);
    test.card_settings();
    test.click("card-section-Presets").click("card-preset-new");
    test.keys("mod-shift-up mod-shift-enter mod-shift-backspace");
    assert_eq!(test.cards(), ["due", "una"]);
}

#[gpui::test]
fn nobody_writes_in_the_small_cards(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("carte.md", CARDS);
    test.open("carte.md").click("cards-view-1").write("x");
    assert_eq!(test.cards(), ["una", "due"]);
    test.click("thumbnail-1").write("x");
    assert_eq!(test.cards(), ["una", "xdue"]);
}

#[gpui::test]
fn a_header_that_cannot_be_read_is_not_lost_for_the_cards(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "---\ntitolo: [a\n---\n\nuno");
    test.open("uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.toggle_cards(window, cx));
    test.wait(3.);
    assert!(test.cards().is_empty() && test.notices()[0].starts_with("La testata del file"));
    assert_eq!(test.on_disk("uno.md"), "---\ntitolo: [a\n---\n\nuno");
}

#[gpui::test]
fn a_backup_of_a_deck_without_a_file_opens_as_a_deck(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let copy = PathBuf::from(test.put("copia.md", CARDS));
    test.window.update_in(test.cx, |this, window, cx| {
        let file = crate::restore::File { copy, was: crate::restore::Was::Loose, title: "Carte".into(), size: None };
        this.restore_file(file, "oggi", window.window_handle(), window, cx);
    });
    test.cx.run_until_parked();
    assert_eq!(test.cards(), ["una", "due"]);
    assert_eq!(test.window.read_with(test.cx, |this, _| this.panes.active().unwrap().kind), lettera_workspace::panes::Kind::Cards);
}

#[gpui::test]
fn the_menu_says_which_version_this_is(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-,").click("settings-search").write("wikizionario");
    for _ in 0..2 {
        test.does(crate::menus::ShowAbout);
        test.cx.run_until_parked();
        assert!(test.spoken().contains(crate::settings_rows::version()));
    }
}

#[gpui::test]
fn what_is_written_in_the_panels_is_read_out_loud(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { daily_word_goal: 100., ..settings() }, cx);
    let says = |test: &mut Test, key: &str| {
        let text = test.cx.update(|_, cx| cx.global::<Environment>().texts.get(key));
        assert!(test.names("Label").iter().any(|name| *name == *text), "{key}");
    };
    says(&mut test, "start.subtitle");
    test.put("uno.md", "uno");
    test.open("uno.md").wait(1.);
    assert!(test.names("Label").contains(&"1 min lettura".to_owned()));
    test.does(crate::menus::ShowStatistics);
    says(&mut test, "stats.streaks");
    test.keys("mod-,");
    says(&mut test, "settings.editor.recentFilesLimitDesc");
    test.does(crate::menus::ShowWelcome);
    says(&mut test, "welcome.hello.subtitle");
}

#[gpui::test]
fn the_first_window_has_the_settings_and_a_sheet_to_try_them_on(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.show_welcome(window, cx));
    test.cx.run_until_parked();
    assert_eq!(test.names("Dialog"), ["Benvenuto in Lettera"]);
    let sheet = |test: &mut Test| {
        test.window.read_with(test.cx, |this, cx| {
            let sheet = this.welcome.as_ref().unwrap().0.read(cx).sheet_view().read(cx);
            (sheet.editor().state().doc().text_content(), sheet.style().size, sheet.fade().is_some(), sheet.typewriter().is_some())
        })
    };
    assert!(sheet(&mut test).0.starts_with("La prima pagina"));
    // Another language, and the texts are others.
    test.click("welcome.hello.language-1");
    assert_eq!((test.settings_now().language.as_str(), test.names("Dialog")[0].as_str()), ("en", "Welcome to Lettera"));
    assert!(!sheet(&mut test).0.starts_with("La prima"));
    test.click("welcome.hello.language-0");

    // Enter and the arrows go on; each choice is of the app at once.
    test.click("welcome-step-0").press("enter").click("welcome.look.theme-2").click("welcome-next");
    test.click("welcome.type.size");
    let before = sheet(&mut test).1;
    test.click("welcome.type.lineHeight-2").click("welcome.type.width-0");
    test.click("welcome-step-2").click("welcome.type.size").keys("right");
    assert_eq!(sheet(&mut test).1, before + gpui::px(1.));
    let now = test.settings_now();
    assert_eq!((now.line_height, now.editor_width), (lettera_config::settings::Spacing::Airy, lettera_config::settings::EditorWidth::Narrow));
    test.click("welcome-next").click("welcome.study.goal-2").click("welcome-next");
    assert_eq!(test.settings_now().daily_word_goal, 500.);

    // The ways of writing are only for the sheet.
    test.click("welcome-mode-1").click("welcome-typewriter");
    assert!(sheet(&mut test).2 && sheet(&mut test).3);
    test.click("welcome-cards").click("welcome-mode-0");
    assert_eq!((sheet(&mut test).2, sheet(&mut test).3), (false, false), "in the cards they rest");
    test.click("welcome-cards");
    assert!(sheet(&mut test).2);
    assert!(test.window.read_with(test.cx, |this, _| this.modes.mode == crate::modes::Mode::Normal));

    // The last step ends it, and it does not come back by itself.
    test.click("welcome-next");
    assert!(!sheet(&mut test).2);
    let keys = crate::keys::shown("Mod+Shift+\\");
    assert!(test.names("Label").iter().any(|name| name.contains(&*keys)), "its features say their keys");
    test.keys("left right").click("welcome-next");
    assert!(test.names("Dialog").is_empty() && test.settings_now().welcome_seen);
    test.write("x");
    assert_eq!(test.shown(0), "xuno");
    // Again, from the settings; Escape is enough.
    test.does(crate::menus::ShowWelcome);
    test.cx.run_until_parked();
    assert_eq!(test.names("Dialog").len(), 1);
    test.keys("escape");
    assert!(test.names("Dialog").is_empty());
}

// Files of code.

#[gpui::test]
fn a_file_of_code_is_edited_as_it_is(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { smart_typography: true, ..settings() }, cx);
    std::fs::write(test.path("a.ini"), b"; perch\xe9\r\n[uno]\r\nk = *v*\r\n").unwrap();
    test.open("a.ini").write("# \"x\"").keys("enter").write("- [ ] y").wait(2.1);
    let expected = b"# \"x\"\r\n- [ ] y; perch\xe9\r\n[uno]\r\nk = *v*\r\n";
    assert_eq!(std::fs::read(test.path("a.ini")).unwrap(), expected);
    test.window.read_with(test.cx, |this, _| {
        let tab = this.panes.active().unwrap();
        assert_eq!((tab.kind, tab.content.old_encoding()), (Kind::Code, Some("Windows-1252")));
        assert_eq!((this.status.line, this.status.column, this.status.counts), (2, 8, None));
    });
    // A format does nothing here.
    test.keys("mod-a mod-b mod-c mod-v").wait(2.1);
    assert_eq!(std::fs::read(test.path("a.ini")).unwrap(), expected);
}

#[gpui::test]
fn a_file_of_code_keeps_its_extension_with_another_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("run.bat", "@echo off");
    test.open("run.bat").keys("mod-shift-s");
    test.save_panel("run2");
    assert_eq!(test.on_disk("run2.bat"), "@echo off");
    test.write("rem ").wait(2.1);
    assert_eq!((test.on_disk("run2.bat"), test.on_disk("run.bat")), ("rem @echo off".into(), "@echo off".into()));
}

#[gpui::test]
fn a_file_that_is_not_a_text_does_not_open(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::write(test.path("a.bin"), [0, 1, 2, 0, 200]).unwrap();
    test.open("a.bin");
    assert_eq!(test.tabs(0).len(), 0);
    assert_eq!(test.notices(), ["Questo file non è testo (sembra binario), quindi Lettera non può aprirlo."]);
}

// The palette.

impl Test<'_> {
    fn found(&mut self) -> Option<Vec<String>> {
        self.window.read_with(self.cx, |this, cx| Some(this.palette.as_ref()?.0.read(cx).labels()))
    }
}

#[gpui::test]
fn a_command_runs_on_the_document_that_was_in_front(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-a mod-k").write("grass");
    assert_eq!(test.found(), Some(vec!["Grassetto".to_owned()]));
    test.keys("enter").wait(2.1);
    assert_eq!((test.found(), test.on_disk("uno.md")), (None, "**uno**".into()));
    test.keys("mod-k").write("nuovo doc").keys("enter");
    assert_eq!(test.tabs(0).len(), 2);
}

#[gpui::test]
fn the_arrows_choose_and_escape_goes_back_to_the_text(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-k").write("titolo");
    assert_eq!(test.found().unwrap()[..3], ["Titolo 1", "Titolo 2", "Titolo 3"]);
    test.keys("down down up enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "## uno");
    test.keys("mod-k").write("zzzz").keys("enter");
    assert_eq!(test.found(), Some(vec![]), "nothing to choose");
    test.keys("escape").write("x ").wait(2.1);
    assert_eq!((test.found(), test.on_disk("uno.md")), (None, "## x uno".into()));
}

#[gpui::test]
fn a_callout_takes_another_type_from_the_palette(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-k").write("riquadro");
    assert_eq!(test.found().unwrap().len(), 8);
    test.keys("mod-a").write("callout: avviso").keys("enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "> [!warning]\n> uno");
    test.keys("mod-k").write("callout: consiglio").keys("enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "> [!tip]\n> uno", "the same one, not one inside the other");
}

#[gpui::test]
fn a_slash_in_an_empty_line_opens_a_menu_beside_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "e/o");
    test.open("uno.md").keys("end").write("/").wait(2.1);
    assert_eq!((test.found(), test.on_disk("uno.md")), (None, "e/o/".into()), "in a sentence it is a letter");
    test.keys("enter").write("/");
    let (menu, page) = (test.cx.debug_bounds("palette").unwrap(), test.cx.update(|window, _| window.viewport_size()));
    assert!(menu.left() > gpui::px(0.) && menu.size.width == gpui::px(380.) && menu.bottom() <= page.height, "{menu:?}");
    test.write("tmr");
    assert_eq!(test.found(), Some(vec![]), "the letters have to be together");
    test.keys("mod-a").write("orizz");
    assert_eq!(test.found(), Some(vec!["Riga orizzontale".to_owned()]));
    test.keys("enter").write("dopo").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "e/o/\n\n---\n\ndopo", "the slash is not in the text");
    // Outside of the menu, and with escape, nothing is written.
    test.keys("enter").write("/").keys("escape").write("x").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "e/o/\n\n---\n\ndopo\n\nx");
}

#[gpui::test]
fn the_squares_choose_how_large_a_table_is(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let size = |text: String| (text.lines().filter(|line| !line.contains("---")).count(), text.lines().next().unwrap().matches('|').count() - 1);
    for name in ["uno.md", "due.md", "tre.md"] {
        test.put(name, "");
    }
    // After a slash the size comes before the table.
    test.open("uno.md").write("/").write("tabella").keys("enter");
    assert!(test.found().is_some());
    test.keys("enter").wait(2.1);
    assert_eq!(size(test.on_disk("uno.md")), (2, 2));
    // The mouse pulls the edge, and there are more squares.
    test.open("due.md").keys("mod-k").write("tabella");
    let at = |test: &mut Test, name: &'static str| test.cx.debug_bounds(name).unwrap().center();
    let from = at(&mut test, "square-3-3");
    test.cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::default());
    let to = at(&mut test, "square-3-4");
    test.cx.simulate_mouse_move(to, Some(gpui::MouseButton::Left), gpui::Modifiers::default());
    let to = at(&mut test, "square-3-5");
    test.cx.simulate_mouse_move(to, Some(gpui::MouseButton::Left), gpui::Modifiers::default());
    test.cx.simulate_mouse_up(to, gpui::MouseButton::Left, gpui::Modifiers::default());
    test.wait(2.1);
    assert_eq!(size(test.on_disk("due.md")), (3, 5));
    // The same with the keys.
    test.open("tre.md").keys("mod-k").write("tabella").keys("tab 4 tab up up down enter").wait(2.1);
    assert_eq!(size(test.on_disk("tre.md")), (4, 3));
}

#[gpui::test]
fn a_note_goes_at_the_end_with_its_number_in_the_text(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno\n\ndue");
    test.put("due.rs", "due");
    test.open("uno.md").keys("end mod-shift-f").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "uno[^1]\n\ndue\n\n[^1]: Testo della nota");
    // Its text is selected, to write over it.
    test.write("Una nota").wait(2.1);
    assert!(test.on_disk("uno.md").ends_with("[^1]: Una nota"));
    // Where there are no notes the same keys look in the folder.
    let searches = |test: &mut Test| test.window.read_with(test.cx, |this, _| this.search.is_some());
    assert!(!searches(&mut test));
    test.open("due.rs").keys("mod-shift-f");
    assert!(searches(&mut test));
}

#[gpui::test]
fn the_menus_that_only_open_something_else(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.does(crate::menus::Export);
    test.cx.run_until_parked();
    let found = test.found().unwrap();
    assert_eq!(found.iter().take(6).filter(|name| name.starts_with("Esporta") || name.starts_with("Stampa")).count(), 6, "{found:?}");
    test.keys("escape");
    test.does(crate::menus::ShowSnippets);
    test.cx.run_until_parked();
    let text = test.cx.update(|_, cx| cx.global::<Environment>().texts.get("settings.snippets.addSnippet"));
    assert!(test.names("Button").contains(&text.to_string()), "{:?}", test.names("Button"));
}

#[gpui::test]
fn the_report_of_the_errors_goes_to_the_clipboard(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-k").write("report errori").keys("enter");
    let text = test.cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert!(text.starts_with("# Lettera Crash Report") && text.contains(env!("CARGO_PKG_VERSION")), "{text}");
}

#[gpui::test]
fn the_palette_goes_to_a_tab_and_shows_only_what_can_be_done(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-k").write("grassetto");
    assert_eq!(test.found(), Some(vec![]));
    test.keys("escape");
    test.put("alfa.md", "a");
    test.put("beta.txt", "b");
    test.open("alfa.md").open("beta.txt").keys("mod-k").write("grassetto");
    assert_eq!(test.found(), Some(vec![]), "a plain text has no format");
    test.keys("mod-a").write("alfa").keys("enter");
    assert_eq!(test.shown(0), "a");
}

#[gpui::test]
fn a_number_after_a_colon_is_a_line(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    for name in ["righe.md", "righe.ini"] {
        test.put(name, "uno\n\ndue\n\ntre");
        let line = if name.ends_with("md") { "3" } else { "5" };
        test.open(name).keys("mod-g").write("abc").keys("enter");
        assert_eq!(test.found(), Some(vec![]), "it is not a line");
        test.keys("mod-g mod-g").write(line).keys("enter").write("> ").wait(2.1);
        assert_eq!(test.found(), None);
        assert!(test.on_disk(name).ends_with("tre") && test.on_disk(name).contains("> tre"), "{}", test.on_disk(name));
    }
}

// Finding and replacing.

impl Test<'_> {
    /// Which one the search is at, from 1, and how many there are.
    fn place(&mut self) -> (usize, usize) {
        self.window.read_with(self.cx, |this, cx| {
            let find = this.find.as_ref().unwrap().0.read(cx);
            (find.current + 1, find.found.len())
        })
    }
}

#[gpui::test]
fn finding_goes_around_and_escape_leaves_the_cursor_there(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "a b\n\n**A** b\n\na");
    test.open("uno.md").keys("mod-f").write("a");
    assert_eq!(test.place(), (1, 3));
    test.keys("enter down");
    assert_eq!(test.place(), (3, 3));
    test.keys("enter shift-enter up");
    assert_eq!(test.place(), (2, 3));
    test.keys("escape").write("x").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "a b\n\n**x** b\n\na");
    test.window.read_with(test.cx, |this, _| assert!(this.find.is_none()));
}

#[gpui::test]
fn replacing_one_or_all(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "due\n\ndue e due");
    let keys = if cfg!(target_os = "macos") { "cmd-alt-r" } else { "ctrl-h" };
    test.open("uno.md").keys(keys).write("due").keys("enter tab").write("2").keys("enter").wait(2.1);
    assert_eq!((test.on_disk("uno.md"), test.place()), ("due\n\n2 e due".into(), (2, 2)));
    test.window.update_in(test.cx, |this, window, cx| {
        let find = this.find.as_ref().unwrap().0.clone();
        find.update(cx, |find, cx| find.replace_all(window, cx));
    });
    test.wait(2.1);
    assert_eq!((test.on_disk("uno.md"), test.place()), ("2\n\n2 e 2".into(), (1, 0)));
}

#[gpui::test]
fn the_search_follows_the_text_and_the_tabs(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno due");
    test.put("due.ini", "due\ndue\n#due");
    test.open("uno.md").keys("mod-f").write("due");
    test.window.update_in(test.cx, |this, window, cx| {
        let id = this.panes.active().unwrap().id();
        let view = this.view(id, window, cx).unwrap();
        view.update(cx, |view, cx| view.run(window, cx, |tr| tr.insert_text_at("due ", 1, 1).map(|()| true)));
    });
    test.cx.run_until_parked();
    assert_eq!(test.place().1, 2);
    test.open("due.ini");
    assert_eq!(test.place().1, 3);
}

#[gpui::test]
fn a_file_read_again_is_searched_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno due");
    test.open("uno.md").keys("mod-f").write("due");
    test.put("uno.md", "prima di tutto uno, due e due");
    let path = test.path("uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.remedy("", &crate::notices::Remedy::Reload(path), window, cx));
    test.cx.run_until_parked();
    assert_eq!(test.place().1, 2);
    test.window.update_in(test.cx, |this, window, cx| {
        let find = this.find.as_ref().unwrap().0.clone();
        find.update(cx, |find, cx| find.replace_all(window, cx));
    });
    test.wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "prima di tutto uno, e");
}

// Files of other formats.

const PICTURE: &str = "89504e470d0a1a0a0000000d49484452000000010000000108060000001f15c489\
                       0000000d49444154789c6360000002000001e221bc330000000049454e44ae426082";

#[gpui::test]
fn files_of_other_formats_open_as_new_documents(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden");
    for kind in ["rtf", "odt", "docx"] {
        std::fs::copy(golden.join(format!("da-{kind}/sorgente.{kind}")), folder.path().join(format!("da {kind}.{kind}"))).unwrap();
        test.open(&format!("da {kind}.{kind}"));
        assert_eq!(test.notices().last().unwrap(), "File importato con successo", "{kind}");
        assert!(!test.shown(0).is_empty(), "{kind}");
    }
    assert_eq!(test.tabs(0), ["da rtf", "da odt", "da docx"]);
    assert!(test.window.read_with(test.cx, |this, _| this.panes.tabs().all(|tab| tab.path.is_none())));
}

#[gpui::test]
fn what_an_import_loses_is_said(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("tesi.rtf", r"{\rtf1\ansi Prima\par {\pict\wmetafile8\picw1\pich1 0100}\par}");
    test.open("tesi.rtf");
    assert_eq!(test.notices(), ["Alcuni elementi non importati: immagini in formati che Lettera non mostra (1)"]);

    let mut protected = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1".to_vec();
    protected.resize(512, 0);
    protected.extend("EncryptedPackage".encode_utf16().flat_map(u16::to_le_bytes));
    std::fs::write(folder.path().join("segreto.docx"), protected).unwrap();
    std::fs::File::create(folder.path().join("grande.odt")).unwrap().set_len(51 << 20).unwrap();
    test.put("altro.rtf", "testo");
    test.open("segreto.docx").open("grande.odt").open("altro.rtf");
    let notices = test.notices();
    assert!(notices.iter().any(|text| text.starts_with("Il file è protetto da una password")), "{notices:?}");
    assert!(notices.iter().any(|text| text.contains("50 MB")), "{notices:?}");
    assert!(notices.iter().any(|text| text == "Impossibile importare il file"), "{notices:?}");
    assert_eq!(test.tabs(0), ["tesi"]);
}

#[gpui::test]
fn the_pictures_of_an_import_are_next_to_its_file(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("la tesi.rtf", &format!(r"{{\rtf1\ansi Prima\par {{\pict\pngblip\picw1\pich1 {PICTURE}}}\par}}"));
    test.open("la tesi.rtf");
    assert!(folder.path().join("la_tesi_assets/img001.png").is_file());
    let (home, text) = test.window.read_with(test.cx, |this, _| {
        let document = &this.panes.active().unwrap().content;
        (document.home.clone(), document.to_text().unwrap())
    });
    assert_eq!(home.as_deref(), folder.path().to_str());
    assert!(text.contains("](la_tesi_assets/img001.png)"), "{text}");
}

#[gpui::test]
fn an_import_that_was_put_aside_still_has_its_pictures(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("tesi.rtf", &format!(r"{{\rtf1\ansi Prima\par {{\pict\pngblip\picw1\pich1 {PICTURE}}}\par}}"));
    test.open("tesi.rtf").write("1 ");
    test.window.update(test.cx, |this, cx| this.rescue(cx));
    let again = start(&folder, settings(), cx);
    let home = again.window.read_with(again.cx, |this, _| this.panes.active().unwrap().content.home.clone());
    assert_eq!(home.as_deref(), folder.path().to_str());
}

// Files for other programs.

impl Test<'_> {
    /// Exports the active document, and gives the file.
    fn export(&mut self, format: Format) -> Vec<u8> {
        let path = PathBuf::from(self.path(&format!("uscita.{}", format.extension())));
        self.window.update_in(self.cx, |this, window, cx| this.export(format, window, cx));
        self.cx.run_until_parked();
        self.cx.simulate_new_path_selection(|_| Some(path.clone()));
        self.cx.run_until_parked();
        std::fs::read(path).unwrap()
    }
}

#[gpui::test]
fn an_export_does_not_take_the_name_of_what_it_comes_from(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("tesi.rtf", r"{\rtf1\ansi Prima\par}");
    test.put("tesi.docx", "l'originale");
    test.put("nota.md", "nota");
    test.put("nota.docx", "di ieri");
    for (file, format, wanted) in [
        ("tesi.rtf", Format::Word, "tesi 2.docx"),
        ("nota.md", Format::Markdown, "nota 2.md"),
        ("nota.md", Format::Word, "nota.docx"),
    ] {
        test.open(file);
        let (directory, name) =
            test.window.read_with(test.cx, |this, _| this.export_file(this.panes.active().unwrap(), format));
        assert_eq!((directory.as_path(), name.as_str()), (folder.path(), wanted));
    }
}

#[gpui::test]
fn pictures_inside_their_address_go_out_too(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let bytes: Vec<u8> = (0..PICTURE.len()).step_by(2).map(|at| u8::from_str_radix(&PICTURE[at..at + 2], 16).unwrap()).collect();
    let png = base64::Engine::encode(&base64::engine::general_purpose::STANDARD, &bytes);
    let svg = "data:image/svg+xml,%3Csvg%20xmlns='http://www.w3.org/2000/svg'%20width='40'%20height='20'/%3E";
    test.put("tesi.md", &format!("![a](data:image/png;base64,{png})\n\n![b]({svg})"));
    test.open("tesi.md");
    let imported = lettera_formats::docx::read(&test.export(Format::Word), "").unwrap();
    assert_eq!(imported.images.len(), 2);
    let page = String::from_utf8(test.export(Format::Html)).unwrap();
    assert!(page.contains(&format!("data:image/png;base64,{png}")));
}

#[gpui::test]
fn a_document_goes_to_the_other_formats(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("tesi.md", "---\na: 1\n---\n\n# Uno\n\nUn **testo** e $x^2$.\n\n![Un cerchio](cerchio.svg)\n\n![Persa](non-c-e.png)");
    let circle = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><circle cx="10" cy="10" r="9"/></svg>"#;
    test.put("cerchio.svg", circle);
    test.open("tesi.md");
    test.write("Il numero ");
    for format in [Format::Word, Format::Odt] {
        let file = test.export(format);
        let read = if format == Format::Word { lettera_formats::docx::read } else { lettera_formats::odt::read };
        let imported = read(&file, "").unwrap();
        let text = lettera_doc::Node::from_model(&imported.document).unwrap().text_content();
        assert!(text.starts_with("Il numero Uno") && text.contains("Un testo e"), "{text}");
        let sizes: Vec<_> = imported.images.iter().map(|image| lettera_formats::export::probe_image(&image.data).unwrap().width).collect();
        assert_eq!(sizes, [80], "only the circle, and sharp");
    }
    let pages = test.export(Format::Pdf);
    assert!(pages.starts_with(b"%PDF") && pages.len() > 5000);
    let page = String::from_utf8(test.export(Format::Html)).unwrap();
    assert!(page.contains("<html lang=\"en\">") && page.contains("<title>tesi</title>") && page.contains("<h1>Il numero Uno</h1>"));
    assert!(page.contains("src=\"data:image/svg+xml;base64,PHN2Zy") && page.contains("src=\"non-c-e.png\""), "{page}");
    test.window.update(test.cx, |this, cx| this.copy_as_html(cx));
    let copied = test.cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert!(copied.starts_with("<h1>Il numero Uno</h1><p>Un <strong>testo</strong>"), "{copied}");
    let text = String::from_utf8(test.export(Format::Markdown)).unwrap();
    assert!(text.starts_with("---\na: 1\n---\n\n# Il numero Uno"), "{text}");
    assert_eq!(test.notices(), [""; 0]);
    assert_eq!(test.tabs(0), ["tesi*"], "the document is still the same file");
}

// Tabs with the keyboard.

impl Test<'_> {
    /// Gives the keys to a tab.
    fn focus_tab(&mut self, pane: usize, ix: usize) -> &mut Self {
        self.window.update_in(self.cx, |this, window, cx| {
            let id = this.panes.panes()[pane].tabs()[ix].id();
            window.focus(&this.tab_focus[&id].clone(), cx);
        });
        self.cx.run_until_parked();
        self
    }

    fn press(&mut self, key: &'static str) -> &mut Self {
        self.keys(key);
        let keystroke = gpui::Keystroke::parse(key).unwrap();
        self.cx.simulate_event(gpui::KeyUpEvent { keystroke });
        self.cx.run_until_parked();
        self
    }

    /// What a screen reader is told.
    fn spoken(&mut self) -> String {
        self.cx.simulate_accessibility_activation();
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
        self.cx.update(|window, _| window.debug_a11y_tree_json()).unwrap()
    }
}

#[gpui::test]
fn a_screen_reader_does_not_go_below_a_panel(cx: &mut TestAppContext) {
    use gpui::{Element as _, InteractiveElement as _};
    let below = crate::ui::Below { part: gpui::div().id("below"), covered: true };
    let mut node = gpui::accesskit::Node::new(below.a11y_role().unwrap());
    below.write_a11y_info(&mut node);
    assert!(node.is_hidden());

    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    let covered = |test: &mut Test| test.spoken().contains("GenericContainer");
    assert!(!covered(&mut test));
    test.does(crate::menus::ShowNews);
    assert!(covered(&mut test));
    test.keys("escape");
    assert!(!covered(&mut test));
    test.keys("mod-k");
    assert!(covered(&mut test));
    test.keys("escape");
    assert!(!covered(&mut test));
}

#[gpui::test]
fn the_texts_of_the_window_have_something_to_read(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno due");
    test.open("uno.md");
    // The words are counted a moment later.
    test.wait(2.);
    let tree: serde_json::Value = serde_json::from_str(&test.spoken()).unwrap();
    let mut texts = Vec::new();
    let mut left = vec![&tree];
    while let Some(part) = left.pop() {
        if part.get("role").and_then(|role| role.as_str()) == Some("Label") {
            texts.push(part.get("value").and_then(|value| value.as_str()).unwrap_or_default().to_owned());
        }
        match part {
            serde_json::Value::Array(parts) => left.extend(parts),
            serde_json::Value::Object(parts) => left.extend(parts.values()),
            _ => {}
        }
    }
    assert!(texts.iter().any(|text| text == "2 parole"), "{texts:?}");
    assert!(texts.iter().all(|text| !text.is_empty()), "{texts:?}");
}

#[gpui::test]
fn the_keyboard_goes_through_the_tabs(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    for name in ["uno.md", "due.md", "tre.md"] {
        test.put(name, name);
        test.open(name);
    }
    test.focus_tab(0, 2).keys("right").press("enter");
    assert_eq!(test.shown(0), "uno.md");
    test.write("si scrive ");
    assert_eq!(test.shown(0), "si scrive uno.md", "the keys go to the text of the tab");
    test.focus_tab(0, 0).keys("alt-right alt-right alt-right");
    assert_eq!(test.tabs(0), ["due", "tre", "uno*"]);
    test.keys("alt-left home delete");
    assert_eq!(test.tabs(0), ["uno*", "tre"]);
}

#[gpui::test]
fn a_tab_gets_another_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").open("due.md");
    test.keys("f2").write("Capitolo 1.2").keys("enter");
    assert_eq!((test.tabs(0)[1].as_str(), test.on_disk("Capitolo 1.2.md")), ("Capitolo 1.2", "due".into()));
    assert!(!folder.path().join("due.md").exists());

    // The name of another file, and second thoughts.
    test.keys("f2").write("uno").keys("enter");
    assert_eq!(test.notices(), ["Impossibile rinominare in «uno»"]);
    assert_eq!((test.on_disk("uno.md"), test.tabs(0)[1].as_str()), ("uno".into(), "Capitolo 1.2"));
    test.keys("f2").write("tre").keys("escape");
    assert_eq!(test.tabs(0), ["uno", "Capitolo 1.2"]);

    // What is not saved goes to the new name.
    test.write("nuovo ").keys("f2").write("tre").keys("enter").wait(2.1);
    assert_eq!((test.tabs(0)[1].as_str(), test.on_disk("tre.md")), ("tre", "nuovo due".into()));
    assert!(!folder.path().join("Capitolo 1.2.md").exists());
}

#[gpui::test]
fn the_name_goes_to_the_tab_it_was_for(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").open("due.md").focus_tab(0, 0).keys("f2").write("tre");
    let first = test.window.read_with(test.cx, |this, _| this.panes.panes()[0].tabs()[1].id());
    test.window.update_in(test.cx, |this, window, cx| this.activate(0, first, window, cx));
    test.cx.run_until_parked();
    assert_eq!((test.tabs(0), test.shown(0)), (vec!["tre".into(), "due".into()], "due".into()));
}

#[gpui::test]
fn a_screen_reader_hears_the_tabs(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-\\");
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").write("x").open("due.md");
    let spoken = test.spoken();
    for words in ["Documenti aperti", "uno, modifiche non salvate", "\"due\"", "\"TabList\""] {
        assert!(spoken.contains(words), "{words}: {spoken}");
    }
    let tree: serde_json::Value = serde_json::from_str(&spoken).unwrap();
    let nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
    let mut selected: Vec<_> = nodes.filter(|node| node["selected"] == true).filter_map(|node| node["label"].as_str()).collect();
    selected.sort_unstable();
    // The panel of the sidebar, and the document.
    assert_eq!(selected, ["File", "due"]);
    assert!(!spoken.contains("Chiudi uno"), "{spoken}");
}

#[gpui::test]
fn a_screen_reader_finds_the_document(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "# Titolo\n\nUna frase in **grassetto**.");
    test.open("uno.md");
    let tree: serde_json::Value = serde_json::from_str(&test.spoken()).unwrap();
    let document = tree["nodes"].as_object().unwrap().values().find(|node| node["aria"]["role"] == "MultilineTextInput").unwrap();
    // Without a name and a value VoiceOver goes past it.
    assert_eq!(document["aria"]["label"], "uno");
    assert_eq!(document["aria"]["value"], "Titolo\nUna frase in grassetto.\n");
}

// The recent files, and the window with nothing in it.

#[gpui::test]
fn the_files_of_the_last_times_are_there_the_next_time(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    for name in ["uno.md", "due.md"] {
        test.put(name, name);
        test.open(name);
    }
    test.keys("f2").write("tre").keys("enter").wait(1.);
    let kept = Environment::load(folder.path().join("config")).settings.recent_files;
    let names: Vec<_> = kept.iter().filter_map(|file| file.name.as_deref()).collect();
    assert_eq!(names, ["tre.md", "uno.md"]);

    test.keys("mod-w mod-w");
    let found = |test: &mut Test| {
        let screen = test.window.update_in(test.cx, |this, window, cx| this.start_screen(window, cx)).unwrap();
        screen.read_with(test.cx, |screen, cx| screen.found(cx).into_iter().filter_map(|file| file.name).collect::<Vec<_>>())
    };
    assert_eq!(found(&mut test), ["tre.md", "uno.md"]);
    let spoken = test.spoken();
    for words in ["Cerca nei file recenti", "Riprendi da dove eri rimasto: tre", "Recenti", "\"Heading\"", "\"ListItem\""] {
        assert!(spoken.contains(words), "{words}: {spoken}");
    }
    // With Tab one gets to the field, and past it.
    let in_the_field = |test: &mut Test| {
        test.window.update_in(test.cx, |this, window, cx| {
            let screen = this.start_screen(window, cx).unwrap();
            screen.read(cx).query_focus(cx).is_focused(window)
        })
    };
    let stops = (1..20).find(|_| in_the_field(test.keys("tab"))).unwrap();
    test.keys("tab");
    assert!(!in_the_field(&mut test), "after {stops} stops");
    test.keys("shift-tab");
    test.write("uno");
    assert_eq!(found(&mut test), ["uno.md"]);
    assert!(test.spoken().contains("1 file trovato"));
    test.keys("enter");
    assert_eq!(test.tabs(0), ["uno"]);
}

#[gpui::test]
fn a_window_starts_with_what_one_can_do(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    // As in today's app: the sidebar has nothing to show yet.
    assert!(!test.window.read_with(test.cx, |this, _| this.sidebar_open));
    test.click("start-shortcuts");
    assert!(test.spoken().contains("Scorciatoie"));
    test.keys("escape");
    test.click("start-template");
    let spoken = test.spoken();
    for words in ["Nuovo da modello", "Saggio", "Agenda, partecipanti, azioni da intraprendere"] {
        assert!(spoken.contains(words), "{words}: {spoken}");
    }
    test.click("sheet-close");
    assert!(test.cx.debug_bounds("template-essay").is_none());
    assert!(test.tabs(0).is_empty());

    test.click("start-template");
    test.click("template-essay");
    assert_eq!(test.tabs(0).len(), 1);
    assert!(test.shown(0).contains("Presenta la tesi e anticipa i punti principali."), "{}", test.shown(0));
    // The keys are in the document.
    test.write("Il mio ");
    assert!(test.shown(0).contains("Il mio Titolo"), "{}", test.shown(0));
}

#[gpui::test]
fn many_recent_files_do_not_push_the_foot_away(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let recent = (0..30).map(|ix| lettera_config::settings::RecentFile { path: format!("/prova/{ix}.md"), ..Default::default() });
    let mut test = start(&folder, Settings { recent_files: recent.collect(), ..settings() }, cx);
    let height = test.cx.update(|window, _| window.viewport_size().height);
    assert!(test.cx.debug_bounds("start-settings").unwrap().bottom() < height);
    assert!(test.cx.debug_bounds("recent-29").unwrap().top() > height);
    test.turn_the_wheel("start-new", -9000.);
    let last = test.cx.debug_bounds("recent-29").unwrap();
    assert!(last.bottom() < test.cx.debug_bounds("start-settings").unwrap().top());
}

#[gpui::test]
fn the_title_stops_after_five_seconds(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let test = start(&folder, settings(), cx);
    let title = |test: &mut Test| {
        let screen = test.window.update_in(test.cx, |this, window, cx| this.start_screen(window, cx)).unwrap();
        screen.read_with(test.cx, |screen, _| screen.title().clone())
    };
    let mut test = test;
    let still = title(&mut test);
    assert!(still.read_with(test.cx, |title, _| title.is_still()), "who wants less motion has none");

    let moving = test.cx.update(|window, cx| {
        cx.set_reduce_motion(false);
        gpui::AppContext::new(cx, |cx| crate::title::Title::new(window, cx))
    });
    let is_still = |test: &mut Test| moving.read_with(test.cx, |title, _| title.is_still());
    assert!(!is_still(&mut test));
    test.cx.executor().advance_clock(Duration::from_millis(4900));
    test.cx.run_until_parked();
    assert!(!is_still(&mut test));
    test.cx.executor().advance_clock(Duration::from_millis(200));
    test.cx.run_until_parked();
    assert!(is_still(&mut test));
}

#[gpui::test]
fn settings_that_cannot_be_read_are_put_aside(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("config")).unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::write(folder.path().join("config/lettera-settings.json"), b"{ rovinato \xff").unwrap();
    test.put("uno.md", "uno");
    test.open("uno.md").wait(1.);
    let aside = std::fs::read(folder.path().join("config/lettera-settings.broken.json")).unwrap();
    assert_eq!(aside, b"{ rovinato \xff");
    for name in ["config/lettera-settings.json", "config/settings.json"] {
        assert!(test.on_disk(name).contains("uno.md"), "{name}");
    }
    // One of a newer version is not for this one to write.
    let newer = r#"{"version": 99, "nuovo": true}"#;
    test.put("config/lettera-settings.json", newer);
    test.put("due.md", "due");
    test.open("due.md").wait(1.);
    assert_eq!(test.on_disk("config/lettera-settings.json"), newer);
}

// Two panes.

#[gpui::test]
fn closing_the_twin_that_was_written_in_does_not_stop_the_save(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").keys("mod-shift-\\").open("due.md").keys("ctrl-tab").write("1 ").keys("mod-w").wait(2.1);
    assert_eq!((test.on_disk("uno.md"), test.tabs(1)), ("1 uno".into(), vec!["uno".to_owned()]));
}

#[gpui::test]
fn the_same_document_in_two_panes_is_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-shift-\\");
    assert_eq!((test.tabs(0), test.tabs(1)), (vec!["uno".to_owned()], vec!["uno".to_owned()]));
    test.write("1 ");
    assert_eq!((test.shown(0), test.shown(1)), ("1 uno".into(), "1 uno".into()));
    test.window.update_in(test.cx, |this, window, cx| this.focus_pane(1, window, cx));
    test.write("2 ");
    assert_eq!(test.shown(0), "1 2 uno");
    test.wait(2.1);
    assert_eq!((test.tabs(0), test.tabs(1)), (vec!["uno".to_owned()], vec!["uno".to_owned()]));
    assert_eq!(test.on_disk("uno.md"), "1 2 uno");
    test.write("3 ").keys("mod-shift-\\");
    assert_eq!(test.shown(0), "1 2 3 uno", "closing the split keeps the last key");
}

#[gpui::test]
fn a_file_with_changes_opens_in_the_other_pane_with_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("due.md").keys("mod-shift-\\").open("uno.md").write("1 ");
    let path = test.path("uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.open(&path, Some(1), window, cx).detach());
    test.cx.run_until_parked();
    assert_eq!(test.shown(1), "1 uno");
    // It is in the other pane too: closing it loses nothing.
    test.keys("mod-w");
    assert!(!test.cx.has_pending_prompt());
    assert_eq!((test.tabs(0), test.tabs(1)), (vec!["due".to_owned(), "uno*".to_owned()], vec!["due".to_owned()]));
}

// Closing.

#[gpui::test]
fn closing_a_tab_asks_once_for_what_would_be_lost(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.keys("mod-n mod-w");
    assert!(!test.cx.has_pending_prompt(), "a blank document is nothing to lose");
    test.open("uno.md").write("1 ").keys("mod-w mod-w").answer("Annulla");
    assert!(!test.cx.has_pending_prompt());
    assert_eq!(test.tabs(0), ["uno*"]);
    test.keys("mod-w").answer("Scarta");
    assert_eq!(test.tabs(0), Vec::<String>::new());
    assert_eq!(test.on_disk("uno.md"), "uno");
    test.open("uno.md").write("2 ").keys("mod-w").answer("Salva");
    assert_eq!(test.tabs(0), Vec::<String>::new());
    assert_eq!(test.on_disk("uno.md"), "2 uno");
}

#[gpui::test]
fn a_window_with_nothing_to_save_closes_at_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    assert!(test.close_window());
}

#[gpui::test]
fn a_window_with_changes_asks_before_it_closes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    // The changes are in a tab that is not the one in front.
    test.open("uno.md").write("1 ").open("due.md");
    assert!(!test.close_window());
    test.answer("Annulla");
    assert!(test.is_open());
    assert_eq!((test.on_disk("uno.md"), test.tabs(0)), ("uno".into(), vec!["uno*".to_owned(), "due".to_owned()]));
    assert!(!test.close_window());
    test.answer("Salva e chiudi");
    assert!(!test.is_open());
    assert_eq!(test.on_disk("uno.md"), "1 uno");
}

#[gpui::test]
fn changes_can_be_thrown_away_with_the_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("1 ");
    test.close_window();
    test.answer("Scarta");
    assert!(!test.is_open());
    assert_eq!(test.on_disk("uno.md"), "uno");
}

#[gpui::test]
fn saving_and_closing_asks_where_to_put_what_has_no_file(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.keys("mod-n").write("due").keys("mod-n").write("tre").open("uno.md").write("1 ");
    test.close_window();
    test.answer("Salva e chiudi");
    assert_eq!(test.on_disk("uno.md"), "1 uno", "the other files are saved first");
    test.save_panel("due.md");
    assert!(test.is_open());
    // The user leaves the second question: all stays, and nothing is said.
    test.cx.simulate_new_path_selection(|_| None);
    test.cx.run_until_parked();
    assert!(test.is_open());
    assert!(test.notices().is_empty());
    assert_eq!(test.on_disk("due.md"), "due");
    assert!(test.window.update_in(test.cx, |this, _, _| this.panes.active().unwrap().path.is_none()), "it is shown");

    test.keys("mod-q").answer("Salva e chiudi");
    test.save_panel("tre.md");
    assert_eq!(test.on_disk("tre.md"), "tre");
    assert!(!test.cx.did_prompt_for_new_path());
}

#[gpui::test]
fn a_file_that_is_not_saved_is_said_before_asking_about_the_others(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let path = test.put("uno.md", "uno");
    test.open("uno.md");
    let mut permissions = std::fs::metadata(&path).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&path, permissions).unwrap();
    test.write("1 ").keys("mod-n").write("due");
    test.close_window();
    test.answer("Salva e chiudi");
    assert!(test.is_open());
    assert!(!test.cx.did_prompt_for_new_path());
    assert_eq!(test.notices().len(), 1);
}

#[gpui::test]
fn quitting_asks_as_closing_does(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("1 ").keys("mod-q");
    assert!(test.cx.has_pending_prompt());
    test.answer("Annulla");
    assert_eq!(test.tabs(0), ["uno*"]);
}

#[gpui::test]
fn what_is_thrown_away_is_not_written_by_the_way(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("1 ");
    let may_close = test.window.update_in(test.cx, |this, window, cx| this.may_close(window, cx));
    test.answer("Scarta");
    test.cx.deactivate_window();
    test.wait(60.);
    assert_eq!(test.on_disk("uno.md"), "uno");
    drop(may_close);
    // Another window said no: this one stays, with its changes.
    test.window.update_in(test.cx, |this, window, cx| this.stay(window, cx));
    test.wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "1 uno");
}

#[gpui::test]
fn when_the_system_closes_the_app_nothing_is_lost(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("1 ").keys("mod-n").write("senza file");
    test.window.update(test.cx, |this, cx| this.rescue(cx));
    assert_eq!(test.on_disk("uno.md"), "1 uno");
    let mut again = start(&folder, settings(), cx);
    assert_eq!(again.tabs(0), ["Senza titolo*", "uno"]);
    again.keys("ctrl-tab");
    assert_eq!(again.shown(0), "senza file");
    // Once more: it comes back once, not twice.
    again.write("ancora ");
    again.window.update(again.cx, |this, cx| this.rescue(cx));
    assert_eq!(std::fs::read_dir(folder.path().join("config/recovery")).unwrap().count(), 1);
    again.keys("mod-w").answer("Scarta");
    assert!(again.close_window());
    let mut third = start(&folder, settings(), cx);
    assert_eq!(third.tabs(0), ["uno"]);
}

#[gpui::test]
fn after_a_crash_the_documents_without_a_file_come_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let copies = || std::fs::read_dir(folder.path().join("config/recovery")).map_or(0, |files| files.count());
    let mut test = start(&folder, settings(), cx);
    // Who does not stop writing has a copy.
    test.keys("mod-n");
    for _ in 0..5 {
        test.write("a").wait(0.5);
    }
    assert_eq!(copies(), 1);
    test.write("b").wait(2.1);
    test.window.update_in(test.cx, |this, window, cx| this.start(crate::Start::New, window, cx));
    test.write("altro").wait(2.1);
    assert_eq!(copies(), 2);

    // Nobody told the first window that the app ended.
    let mut again = start(&folder, settings(), cx);
    assert_eq!(again.tabs(0), ["Senza titolo*", "Senza titolo*"]);
    assert_eq!(again.shown(0), "altro");
    again.keys("ctrl-tab");
    assert_eq!(again.shown(0), "aaaaab");
    // What was closed or saved does not come back.
    again.keys("mod-w").answer("Scarta").wait(2.1);
    assert_eq!(copies(), 1);
    again.window.update_in(again.cx, |this, window, cx| {
        let id = this.panes.active().unwrap().id();
        this.save_as(id, window, cx).detach();
    });
    again.save_panel("altro.md");
    again.wait(2.1);
    assert_eq!((again.on_disk("altro.md"), copies()), ("altro".to_owned(), 0));
}

#[gpui::test]
fn after_a_crash_the_changes_of_who_saves_by_hand_come_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let copies = || std::fs::read_dir(folder.path().join("config/recovery")).map_or(0, |files| files.filter(|f| f.as_ref().unwrap().path().extension().unwrap() == "md").count());
    let by_hand = || Settings { auto_save_interval: 0., ..settings() };
    let mut test = start(&folder, by_hand(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("1 ").wait(2.1);
    assert_eq!((test.on_disk("uno.md"), copies()), ("uno".to_owned(), 1));
    test.keys("mod-s").wait(2.1);
    assert_eq!((test.on_disk("uno.md"), copies()), ("1 uno".to_owned(), 0));
    test.write("2 ").wait(2.1);

    assert_eq!((test.on_disk("uno.md"), copies()), ("1 uno".to_owned(), 1));

    // What is on the disk when the app ends at once: another window would take the keys from this one, that would save.
    let after = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(after.path().join("config/recovery")).unwrap();
    for copy in std::fs::read_dir(folder.path().join("config/recovery")).unwrap().flatten() {
        std::fs::copy(copy.path(), after.path().join("config/recovery").join(copy.file_name())).unwrap();
    }
    let mut again = start(&after, by_hand(), cx);
    assert_eq!((again.tabs(0), again.shown(0)), (vec!["uno*".to_owned()], "1 2 uno".to_owned()));
    assert!(again.window.read_with(again.cx, |this, _| this.panes.active().unwrap().path.is_none()), "the file is not touched");
    let home = again.window.read_with(again.cx, |this, _| this.panes.active().unwrap().content.home.clone());
    assert_eq!(home.as_deref(), folder.path().to_str(), "its pictures are still found");
    again.keys("mod-w").answer("Scarta").wait(2.1);
    assert_eq!(std::fs::read_dir(after.path().join("config/recovery")).unwrap().count(), 0);
}

#[gpui::test]
fn a_disk_that_went_away_gets_the_changes_when_it_is_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let copies = || std::fs::read_dir(folder.path().join("config/recovery")).map_or(0, |files| files.filter(|f| f.as_ref().unwrap().path().extension().unwrap() == "md").count());
    let mut test = start(&folder, settings(), cx);
    let (disk, away) = (folder.path().join("disco"), folder.path().join("via"));
    std::fs::create_dir(&disk).unwrap();
    test.put("disco/uno.md", "uno");
    test.open("disco/uno.md").write("1 ").wait(2.1);
    assert_eq!((test.on_disk("disco/uno.md"), copies()), ("1 uno".to_owned(), 0));
    std::fs::rename(&disk, &away).unwrap();
    test.write("2 ").wait(2.1);
    let notices = |test: &mut Test| test.window.read_with(test.cx, |this, _| this.notices.len());
    assert_eq!((test.tabs(0), notices(&mut test)), (vec!["uno*".to_owned()], 1));
    // A crash now would not take the changes away, nor those that come next.
    test.wait(2.1);
    assert_eq!(copies(), 1);
    test.write("3 ").wait(2.1);
    let copy = std::fs::read_dir(folder.path().join("config/recovery")).unwrap().map(|f| f.unwrap().path()).find(|f| f.extension().unwrap() == "md").unwrap();
    assert_eq!(std::fs::read_to_string(copy).unwrap(), "1 2 3 uno");
    // It is tried again, but said once.
    test.wait(30.);
    assert_eq!((test.tabs(0), notices(&mut test)), (vec!["uno*".to_owned()], 0));
    std::fs::rename(&away, &disk).unwrap();
    test.wait(10.1).wait(2.1);
    assert_eq!((test.on_disk("disco/uno.md"), test.tabs(0), copies()), ("1 2 3 uno".to_owned(), vec!["uno".to_owned()], 0));
}

// Other apps.

#[gpui::test]
fn a_file_changed_by_another_app_is_read_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.cx.deactivate_window();
    test.put_from_outside("uno.md", "altro");
    test.cx.update(|window, _| window.activate_window());
    test.cx.run_until_parked();
    assert_eq!((test.shown(0), test.tabs(0)), ("altro".into(), vec!["uno".to_owned()]));
    assert_eq!(test.notices(), ["Aggiornato dal disco"]);

    // A copy can bring the date of the original with it.
    test.cx.deactivate_window();
    test.put("uno.md", "vecchio");
    let before = SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options().write(true).open(test.path("uno.md")).unwrap().set_modified(before).unwrap();
    test.cx.update(|window, _| window.activate_window());
    test.cx.run_until_parked();
    assert_eq!(test.shown(0), "vecchio");
}

#[gpui::test]
fn changes_of_two_apps_are_for_the_user_to_choose(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("mio ");
    test.put_from_outside("uno.md", "altro");
    test.wait(2.1);
    test.answer("Annulla");
    assert_eq!((test.on_disk("uno.md"), test.shown(0)), ("altro".into(), "mio uno".into()));
    assert_eq!(test.notices(), ["Mantengo la tua versione"]);
    test.remedy();
    assert_eq!((test.shown(0), test.tabs(0)), ("altro".into(), vec!["uno".to_owned()]));

    test.keys("home").write("mio ");
    test.put_from_outside("uno.md", "ancora un altro");
    let path = test.path("uno.md");
    let later = SystemTime::now() + Duration::from_secs(60);
    std::fs::File::options().write(true).open(path).unwrap().set_modified(later).unwrap();
    test.wait(2.1);
    test.answer("Sovrascrivi");
    assert_eq!((test.on_disk("uno.md"), test.tabs(0)), ("mio altro".into(), vec!["uno".to_owned()]));
}

#[gpui::test]
fn who_keeps_the_own_text_is_not_asked_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { auto_save_interval: 0., ..settings() }, cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    // Who leaves the window saves: this is written after.
    test.cx.deactivate_window();
    test.write("mio ");
    test.put_from_outside("uno.md", "altro");
    test.cx.update(|window, _| window.activate_window());
    test.cx.run_until_parked();
    assert_eq!(test.notices(), ["File modificato fuori da Lettera"]);
    let path = test.path("uno.md");
    test.window.update_in(test.cx, |this, window, cx| {
        let notice = &this.notices[0];
        let (key, (label, remedy)) = (notice.key.clone(), notice.other.clone().unwrap());
        assert_eq!((label.as_ref(), &remedy), ("Tieni la mia", &crate::notices::Remedy::Keep(path)));
        this.remedy(&key, &remedy, window, cx);
    });
    test.keys("mod-s");
    assert_eq!((test.on_disk("uno.md"), test.tabs(0)), ("mio uno".into(), vec!["uno".to_owned()]));
    assert!(test.notices().is_empty());
}

#[gpui::test]
fn what_is_out_of_the_vault_has_a_sign_and_a_link_says_how_it_opens(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let vault = folder.path().join("vault");
    std::fs::create_dir(&vault).unwrap();
    let mut test = start(&folder, Settings { vault_folder: vault.to_string_lossy().into_owned(), ..settings() }, cx);
    test.put("vault/dentro.md", "dentro");
    test.put("fuori.md", "vai [al sito](https://example.com) ora");
    test.open("vault/dentro.md").open("fuori.md");
    assert!(test.cx.debug_bounds("guest-0-0").is_none() && test.cx.debug_bounds("guest-0-1").is_some());

    let view = test.window.update_in(test.cx, |this, window, cx| this.active_view(window, cx)).unwrap();
    let point = |test: &mut Test, pos: usize| {
        let at = view.update_in(test.cx, |view, window, _| view.atom_bounds(pos, window)).unwrap().center();
        test.cx.simulate_mouse_move(at, None, Default::default());
        test.cx.run_until_parked();
        test.cx.debug_bounds("link-hint")
    };
    assert_eq!(point(&mut test, 2), None);
    let hint = point(&mut test, 8).expect("over the link");
    let link = view.update_in(test.cx, |view, window, _| view.link_place(window)).unwrap();
    assert!(hint.bottom() <= link.top() && (hint.center().x - link.center().x).abs() < gpui::px(1.), "{hint:?} {link:?}");
    assert_eq!(point(&mut test, 2), None);
}

// The session and the folder.

#[gpui::test]
fn the_next_window_finds_what_was_open(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    for name in ["uno", "due", "tre", "sparito"] {
        test.put(&format!("{name}.md"), name);
    }
    test.open("uno.md").open("due.md").keys("mod-shift-\\ mod-alt-\\");
    let sidebar = test.folder.path().to_string_lossy().into_owned();
    test.window.update_in(test.cx, |this, window, cx| {
        this.open_folder(sidebar, cx);
        this.focus_pane(1, window, cx);
        this.toggle_sidebar(cx);
    });
    test.open("sparito.md").open("tre.md").keys("mod-n");
    assert!(test.close_window());
    std::fs::remove_file(test.path("sparito.md")).unwrap();

    let mut again = start(&folder, settings(), cx);
    assert_eq!((again.tabs(0), again.tabs(1)), (vec!["uno".into(), "due".into()], vec!["due".to_owned(), "tre".into()]));
    assert_eq!((again.shown(0), again.shown(1)), ("due".into(), "due".into()), "the front tab had no file");
    again.window.read_with(again.cx, |this, _| {
        assert_eq!(this.panes.split(), Some(Split::Vertical));
        assert_eq!(this.panes.focused(), 1);
        assert!(this.sidebar_open, "it was closed at first");
        assert!(this.files.iter().any(|file| file.name == "uno.md"));
        assert_eq!(this.panes.active().unwrap().kind, Kind::Rich);
    });
}

#[gpui::test]
fn who_does_not_want_the_session_starts_from_nothing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").wait(1.);
    let mut again = start(&folder, Settings { restore_session: false, ..settings() }, cx);
    assert_eq!(again.tabs(0), Vec::<String>::new());
}

#[gpui::test]
fn a_file_opens_with_a_click_in_the_folder(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-\\");
    std::fs::create_dir(folder.path().join("capitoli")).unwrap();
    test.put("capitoli/uno.md", "uno");
    let sidebar = folder.path().to_string_lossy().into_owned();
    test.window.update_in(test.cx, |this, _, cx| this.open_folder(sidebar, cx));
    test.cx.run_until_parked();
    // The folder is open already: it closes, and opens again.
    for row in ["file-capitoli", "file-capitoli", "file-uno.md"] {
        let place = test.cx.debug_bounds(row).unwrap().center();
        test.cx.simulate_click(place, Default::default());
        test.cx.run_until_parked();
    }
    assert_eq!((test.tabs(0), test.shown(0)), (vec!["uno".to_owned()], "uno".into()));
    test.write("1 ");
    assert_eq!(test.shown(0), "1 uno", "the keys go to the document that was opened");
}

#[gpui::test]
fn the_status_bar_counts_the_active_document(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "una riga\n\nun'altra riga");
    test.open("uno.md").keys("down").write("e ").wait(1.);
    test.window.read_with(test.cx, |this, _| {
        assert_eq!(this.status.counts.unwrap().words, 5);
        assert_eq!((this.status.line, this.status.column), (2, 3));
    });
    let labels = |test: &mut Test| test.names("Label").into_iter().filter(|name| name.contains("selezionat")).collect::<Vec<_>>();
    assert!(labels(&mut test).is_empty());
    test.keys("shift-end");
    assert_eq!(labels(&mut test), ["5 parole, 2 parole selezionate", "23 caratteri, 13 caratteri selezionati"]);
    test.keys("right shift-left");
    assert_eq!(labels(&mut test), ["5 parole, 1 parola selezionata", "23 caratteri, 1 carattere selezionato"]);
    test.click("place").write("1").keys("enter").write("> ").wait(2.1);
    assert!(test.on_disk("uno.md").starts_with("> una"), "{}", test.on_disk("uno.md"));
}

// The settings.

impl Test<'_> {
    fn settings_now(&mut self) -> Settings {
        self.cx.update(|_, cx| cx.global::<Environment>().settings.clone())
    }

    /// Opens the sidebar on the settings of the cards.
    fn card_settings(&mut self) -> &mut Self {
        self.window.update_in(self.cx, |this, _, cx| {
            assert_eq!(this.panel, Panel::Cards);
            this.open_panel(Panel::Cards, cx);
        });
        self.wait(0.1)
    }

    fn click(&mut self, name: &'static str) -> &mut Self {
        self.cx.run_until_parked();
        let place = self.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there")).center();
        self.cx.simulate_click(place, Default::default());
        self.follow();
        self
    }

    fn turn_the_wheel(&mut self, over: &'static str, by: f32) -> &mut Self {
        let position = self.cx.debug_bounds(over).unwrap_or_else(|| panic!("{over} is not there")).center();
        let delta = gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(by)));
        self.cx.simulate_mouse_move(position, None, Default::default());
        self.cx.simulate_event(gpui::ScrollEvent { position, delta, ..Default::default() });
        self.cx.run_until_parked();
        self
    }

    /// The names of the rows of the settings.
    fn rows(&mut self) -> Vec<String> {
        self.settings_panel().read_with(self.cx, |panel, cx| panel.labels(cx))
    }

    fn has_settings(&mut self) -> bool {
        let app: &mut TestAppContext = self.cx;
        app.update(|cx| crate::settings_panel::window(cx).is_some())
    }
}

#[gpui::test]
fn the_settings_open_change_and_close(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-,");
    assert!(test.has_settings());
    assert_eq!(test.rows()[0], "Modalità di avvio");
    // The arrows go round the sections.
    test.keys("down");
    assert_eq!(test.rows()[0], "Tema");
    test.keys("up up");
    assert_eq!(test.rows()[0], "Lettera");
    test.keys("up");
    assert_eq!(test.rows()[0], "Margini");
    test.keys("up up up");
    assert_eq!(test.rows()[0], "Snippet");
    test.keys("up");
    assert_eq!(test.rows()[0], "Nuovo documento");
    test.keys("home down down").click("settings.editor.fontSize+");
    // The last but one: the tab key brings it on the screen.
    for _ in 0..60 {
        if test.settings_now().smart_typography {
            break;
        }
        test.keys("tab");
        let panel = test.settings_panel();
        let there = test.cx.update(|window, cx| panel.read(cx).row_with_keys(window, cx));
        if there.as_deref() == Some("Tipografia intelligente") {
            test.click("settings.editor.smartTypography");
        }
    }
    let now = test.settings_now();
    assert_eq!((now.font_size, now.smart_typography), (settings().font_size + 1., true));
    // What is typed is not for the text below, that has the new settings as soon as the panel closes.
    test.write("x").keys("escape");
    assert!(!test.has_settings());
    test.write("\"");
    assert_eq!(test.shown(0), "“uno");
    // They are on the disk.
    let kept = std::fs::read_to_string(folder.path().join("config/lettera-settings.json")).unwrap();
    assert!(kept.contains("\"smartTypography\": true") || kept.contains("\"smartTypography\":true"), "{kept}");
}

#[gpui::test]
fn the_keys_stay_in_the_settings(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-,");
    for keys in ["tab", "shift-tab"] {
        for _ in 0..40 {
            test.keys(keys);
            test.write("x");
        }
    }
    assert!(test.has_settings());
    assert_eq!(test.tabs(0), ["uno"], "nothing went to the text");
}

#[gpui::test]
fn a_word_finds_its_settings(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-,");
    test.search_settings("interlinea");
    // In the editor and in the PDF: the first section that has it.
    assert_eq!(test.rows(), ["Interlinea"]);
    test.keys("mod-a").write("nulla di simile");
    assert!(test.rows().is_empty());
    assert!(test.spoken().contains("Nessun risultato") || test.spoken().contains("Nessuna impostazione"));
}

#[gpui::test]
fn the_settings_are_told_to_who_does_not_see_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-,");
    // Every section, as a screen reader has it: role, name and the rest.
    let mut sections = Vec::new();
    for _ in 0..12 {
        let tree: serde_json::Value = serde_json::from_str(&test.spoken()).unwrap();
        let nodes = tree["nodes"].as_object().unwrap().values().map(|node| node["aria"].clone());
        sections.push(nodes.collect::<Vec<_>>());
        test.keys("down");
    }
    let find = |section: usize, role: &str, label: &str| {
        let found = sections[section].iter().find(|node| node["role"] == role && node["label"] == label);
        found.unwrap_or_else(|| panic!("no {role} «{label}»: {:?}", sections[section])).clone()
    };
    find(0, "Main", "Impostazioni");
    assert_eq!(find(0, "TabList", "Impostazioni")["orientation"], "Vertical");
    for (ix, name) in ["Generali", "Aspetto", "Editor", "Modalità di scrittura", "Suoni", "Vault e dati", "Scorciatoie", "Snippet", "Scrittura quotidiana", "Lingua", "Esporta", "Info"].into_iter().enumerate() {
        let tab = find(ix, "Tab", name);
        assert_eq!((&tab["selected"], &tab["position_in_set"]), (&true.into(), &(ix + 1).into()), "{name}");
        find(ix, "TabPanel", name);
        // Whatever can be used has a name.
        for node in &sections[ix] {
            let used = ["Button", "Switch", "Slider", "Tab", "TextInput", "ComboBox", "ListBox", "ListBoxOption", "Group"];
            if used.iter().any(|role| node["role"] == *role) {
                assert!(node["label"].as_str().is_some_and(|label| !label.is_empty()), "{node}");
            }
        }
    }
    let switch = find(0, "Switch", "Riprendi da dove avevi lasciato");
    assert_eq!((switch["toggled"].as_str(), switch["description"].is_string()), (Some("True"), true));
    assert_eq!(find(0, "ComboBox", "Modalità di avvio")["value"], "Schermata principale");
    find(0, "Group", "Vista file barra laterale");
    assert_eq!(find(0, "Button", "Albero")["toggled"], "True");
    assert_eq!(find(0, "Button", "Anteprime")["toggled"], "False");
    let steps = find(0, "Slider", "File recenti da conservare");
    assert_eq!((steps["value"].as_str(), steps["max_numeric_value"].as_f64()), (Some("5"), Some(20.)));
    let actions = steps["on_action"].to_string();
    assert!(actions.contains("Increment") && actions.contains("Decrement"), "{actions}");
    assert_eq!(find(2, "ComboBox", "Famiglia carattere")["value"], "Literata");
}

#[gpui::test]
fn the_arrows_go_through_the_fonts(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-, down down tab").press("enter").keys("end enter");
    let last = test.settings_now().font_family;
    test.press("enter").keys("home enter");
    assert_eq!(test.settings_now().font_family, FontFamily::Literata);
    test.press("enter").keys("down enter");
    assert_eq!(test.settings_now().font_family, FontFamily::Inter);
    // The first letters of a name go to it.
    test.press("enter").write("lit").keys("enter");
    assert_eq!(test.settings_now().font_family, FontFamily::Literata);
    assert_ne!(last, FontFamily::Literata);
}

#[gpui::test]
fn the_language_changes_at_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-,").click("settings.tabs.language").click("settings.language.title-1");
    assert_eq!(test.settings_now().language, "en");
    test.click("settings.tabs.general");
    assert_eq!(test.rows()[1], "Resume where you left off");
}

#[gpui::test]
fn the_fields_that_are_open_follow_the_language(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-f");
    assert!(test.spoken().contains("Cerca..."));
    test.keys("mod-,");
    assert!(test.spoken().contains("Cerca nelle impostazioni…"));
    test.click("settings.tabs.language").click("settings.language.title-1");
    let spoken = test.spoken();
    assert!(spoken.contains("Search settings…") && !spoken.contains("Cerca nelle"), "{spoken}");
    let mut behind = test.behind();
    behind.update(|window, _| window.refresh());
    behind.run_until_parked();
    let spoken = behind.update(|window, _| window.debug_a11y_tree_json()).unwrap();
    assert!(spoken.contains("Find...") && !spoken.contains("Cerca..."), "{spoken}");
}

#[gpui::test]
fn the_settings_go_out_and_come_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { font_size: 21., ..settings() }, cx);
    test.keys("mod-,").click("settings-export").save_panel("mie.json");
    test.click("settings-reset").answer("Ripristina predefiniti");
    assert_eq!(test.settings_now().font_size, Settings::default().font_size);
    let give = |test: &mut Test, name: &str| {
        let path = PathBuf::from(test.path(name));
        test.click("settings-import");
        test.cx.simulate_path_prompt_response(|_| Some(vec![path]));
        test.cx.run_until_parked();
    };
    // Something else that is JSON changes nothing.
    test.put("altro.json", r#"{"name": "pacchetto"}"#);
    give(&mut test, "altro.json");
    assert_eq!(test.settings_now().font_size, Settings::default().font_size);
    give(&mut test, "mie.json");
    assert_eq!(test.settings_now().font_size, 21.);
}

#[gpui::test]
fn the_text_gets_bigger_and_smaller(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-= mod-+ mod--");
    assert!((test.settings_now().editor_zoom - 1.05).abs() < 1e-9);
    test.keys("mod-0");
    assert_eq!(test.settings_now().editor_zoom, 1.);
    assert_eq!(test.shown(0), "uno");
}

#[gpui::test]
fn who_wants_to_write_at_once_has_a_blank_sheet(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let wants = Settings { skip_start_screen: true, ..settings() };
    let mut test = start(&folder, wants.clone(), cx);
    test.window.update_in(test.cx, |this, window, cx| this.start(Start::Session, window, cx));
    test.cx.run_until_parked();
    assert_eq!(test.tabs(0), ["Senza titolo"]);
}

// Backups and versions.

fn with_vault(folder: &TempDir) -> Settings {
    std::fs::create_dir_all(folder.path().join("vault")).unwrap();
    std::fs::create_dir_all(folder.path().join("copie")).unwrap();
    let path = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
    Settings { vault_folder: path("vault"), backup_folder: path("copie"), ..settings() }
}

/// The files in a folder, down to the last, with their texts.
fn inside(folder: &std::path::Path) -> Vec<(String, String)> {
    let files = lettera_disk::all_files(folder).unwrap();
    files.into_iter().map(|file| (file.key.clone(), std::fs::read_to_string(folder.join(&file.key)).unwrap())).collect()
}

#[gpui::test]
fn the_vault_is_copied_and_never_emptied(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = with_vault(&folder);
    let mut test = start(&folder, settings, cx);
    test.cx.executor().allow_parking();
    test.put("vault/uno.md", "uno");
    test.put("fuori.md", "fuori");
    test.open("fuori.md").keys("mod-n").write(&"parola ".repeat(20));
    test.wait(5.1);
    let copies = std::fs::read_dir(folder.path().join("copie/backup")).unwrap();
    let copies: Vec<_> = copies.map(|copy| copy.unwrap().path()).collect();
    assert_eq!(copies.len(), 1);
    let files = inside(&copies[0]);
    let names: Vec<_> = files.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["lettera-manifest.json", "ospiti/fuori.md", "scratch_Senza titolo.md", "uno.md"]);
    // Again in the same minute, as after a change of the settings.
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.backup_interval = 3_600_000.));
    test.wait(5.1);
    assert_eq!(inside(&copies[0])[3], ("uno.md".to_owned(), "uno".to_owned()));
}

#[gpui::test]
fn a_file_is_taken_back_from_a_backup(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = with_vault(&folder);
    let mut test = start(&folder, settings, cx);
    test.put("vault/due.md", "due");
    test.put("vault/uno.md", "prima");
    test.keys("mod-n").write(&"parola ".repeat(20)).open("vault/uno.md").wait(5.1);
    test.write("adesso ").wait(2.1).write("non salvato ");
    assert_eq!(test.on_disk("vault/uno.md"), "adesso prima");
    test.keys("mod-,");
    test.search_settings("sfoglia i").click("settings.saving.browseBackups");
    let files = |test: &mut Test| test.names("Button").into_iter().filter(|name| name.contains(": ")).collect::<Vec<_>>();
    assert_eq!((test.names("Button").iter().filter(|name| name.ends_with("3 file")).count(), files(&mut test).len()), (1, 0));
    // The keyboard is enough: the backup, and then its files.
    test.keys("tab").press("enter");
    assert_eq!(files(&mut test), ["Ripristina: due.md", "Ripristina: uno.md", "Apri: Senza titolo"]);
    test.keys("tab tab").press("enter").answer("Ripristina");
    assert_eq!((test.shown(0), test.on_disk("vault/uno.md")), ("prima".into(), "prima".into()));
    assert_eq!(test.notices(), ["File ripristinato", "Aggiornato dal disco"]);
    // A copy that an older version emptied does not take the place of a good file.
    let copy = std::fs::read_dir(folder.path().join("copie/backup")).unwrap().next().unwrap().unwrap().path();
    std::fs::write(copy.join("due.md"), "").unwrap();
    test.click("backup-file-0").answer("Ripristina");
    assert_eq!(test.on_disk("vault/due.md"), "due");
    assert_eq!(test.notices().last().unwrap(), "Impossibile ripristinare il file");
    // The document without a file is another document.
    test.click("backup-file-2").keys("escape");
    assert_eq!(test.tabs(0), ["Senza titolo*", "uno", "Senza titolo*"]);
    // From the menu they are open at once.
    test.does(crate::menus::ShowBackups);
    assert!(test.cx.debug_bounds("backup-0").is_some());
    test.keys("escape");
    assert!(test.shown(0).starts_with("parola parola"));
}

#[gpui::test]
fn a_backup_says_when_the_file_is_protected(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = with_vault(&folder);
    let mut test = start(&folder, settings, cx);
    let path = test.put("vault/uno.md", "prima");
    test.wait(5.1);
    test.put_from_outside("vault/uno.md", "adesso");
    let lock = |locked: bool| {
        let mut permissions = std::fs::metadata(&path).unwrap().permissions();
        permissions.set_readonly(locked);
        std::fs::set_permissions(&path, permissions).unwrap();
    };
    lock(true);
    test.keys("mod-,").search_settings("sfoglia i").click("settings.saving.browseBackups");
    test.keys("tab").press("enter").click("backup-file-0").answer("Ripristina");
    let said = test.names("Status");
    lock(false);
    // All of it can be read: on one line the end was cut, that says what to do.
    let height = test.cx.debug_bounds("settings-message").unwrap().size.height;
    assert!(height > gpui::px(30.), "{height}");
    assert_eq!(test.on_disk("vault/uno.md"), "adesso");
    assert!(said.iter().any(|text| text.contains("«uno.md» è in sola lettura")), "{said:?}");
}

#[gpui::test]
fn a_folder_for_the_backups_that_goes_away_is_said_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = with_vault(&folder);
    let mut test = start(&folder, settings, cx);
    std::fs::remove_dir(folder.path().join("copie")).unwrap();
    test.wait(5.1);
    assert_eq!(test.notices(), ["Backup interrotto"]);
    test.wait(900.);
    assert!(test.notices().is_empty());
    assert!(!folder.path().join("copie").exists());
}

#[gpui::test]
fn what_is_not_in_the_backup_is_said_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = with_vault(&folder);
    let mut test = start(&folder, settings, cx);
    test.cx.executor().allow_parking();
    test.put("vault/uno.md", "uno");
    let path = test.put("fuori.md", "fuori");
    test.open("fuori.md");
    // In its place there is a folder now, that cannot be copied as a file.
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(&path).unwrap();
    test.wait(5.1);
    assert!(test.notices().contains(&"Backup incompleto".to_owned()));
    test.wait(900.);
    assert!(!test.notices().contains(&"Backup incompleto".to_owned()));
}

#[gpui::test]
fn a_version_is_kept_and_taken_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = Settings { backup_folder: String::new(), ..with_vault(&folder) };
    let mut test = start(&folder, settings, cx);
    let kept = |test: &Test| {
        let folder = test.folder.path().join("vault/.lettera/history/uno.md");
        std::fs::read_dir(folder).map_or(0, |files| files.count())
    };
    test.put("vault/uno.md", "---\na: 1\n---\n\n");
    test.open("vault/uno.md").write("prima").wait(2.1);
    assert_eq!(kept(&test), 0, "a little change waits for a pause");
    test.wait(60.1);
    assert_eq!(kept(&test), 1);
    test.write(&" e poi".repeat(80)).wait(2.1);
    assert_eq!(kept(&test), 2, "a big one does not");
    test.window.update_in(test.cx, |this, window, cx| this.show_versions(window, cx));
    test.click("version-1");
    let shown = |test: &mut Test| test.window.read_with(test.cx, |this, _| this.versions.shown());
    let (count, gone, new) = shown(&mut test);
    assert_eq!((count, gone, new.len()), (2, vec!["prima".into()], 1));
    test.click("version-restore-1").answer("Ripristina questa versione");
    assert_eq!((test.shown(0), test.tabs(0)), ("prima".into(), vec!["uno*".to_owned()]));
    assert_eq!(kept(&test), 3, "the text that was there is a version too");
    test.wait(2.1);
    assert_eq!(test.on_disk("vault/uno.md"), "---\na: 1\n---\n\nprima");
    // And it can be undone.
    test.keys("mod-z");
    assert_eq!(test.shown(0), format!("prima{}", " e poi".repeat(80)));
}

#[gpui::test]
fn without_a_vault_there_are_no_versions(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.show_versions(window, cx));
    assert!(test.spoken().contains("Le versioni valgono per i documenti nel vault"));
    test.keys("escape").write("1 ");
    assert_eq!(test.shown(0), "1 uno");
}

#[gpui::test]
fn a_vault_is_proposed_until_the_user_says_no(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let path = folder.path().to_owned();
    test.click("start-vault");
    test.cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    test.cx.run_until_parked();
    assert_eq!(test.settings_now().vault_folder, path.to_string_lossy());
    assert!(test.cx.debug_bounds("start-vault").is_none());
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.vault_folder.clear()));
    test.cx.run_until_parked();
    test.click("start-no-vault");
    assert!(test.cx.debug_bounds("start-vault").is_none());
    // Written, for the next time.
    assert!(Environment::load(path.join("config")).settings.sync_prompt_dismissed);
}

#[gpui::test]
fn the_folders_are_chosen_in_the_settings(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-,").click("settings.tabs.vaultData");
    assert_eq!(test.rows(), ["Vault", "Impostazioni", "Salvataggio automatico", "Sincronizzazione P2P", "Backup", "Cronologia versioni nel vault", "Sfoglia i backup…"]);
    let path = folder.path().to_owned();
    test.click("settings.vaultData.vault");
    test.cx.simulate_path_prompt_response(|_| Some(vec![path.clone()]));
    test.cx.run_until_parked();
    assert_eq!(test.settings_now().vault_folder, path.to_string_lossy());
    test.click("settings.vaultData.vault-clear");
    assert_eq!(test.settings_now().vault_folder, "");
}

#[gpui::test]
fn what_is_behind_the_settings_does_not_take_the_keys(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { auto_save_interval: 0., ..settings() }, cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("1 ").keys("mod-, mod-f f2").write("x");
    assert!(test.has_settings());
    assert!(test.window.read_with(test.cx, |this, _| this.find.is_none()));
    // Who goes to another window has saved.
    assert_eq!((test.shown(0), test.on_disk("uno.md")), ("1 uno".into(), "1 uno".into()));
    test.keys("escape").write("2 ");
    assert_eq!((test.shown(0), test.tabs(0)), ("1 2 uno".into(), vec!["uno*".to_owned()]));
    // The automatic save on again saves what was waiting.
    test.wait(60.);
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.auto_save_interval = 2000.));
    test.wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "1 2 uno");
}

#[gpui::test]
fn settings_that_cannot_be_written_are_said(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let config = folder.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    let file = config.join("lettera-settings.json");
    std::fs::write(&file, r#"{"version": 99}"#).unwrap();
    test.keys("mod-=");
    assert_eq!(test.notices().len(), 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), r#"{"version": 99}"#);
}

// The sidebar.

impl Test<'_> {
    /// The names of what the screen readers find with a role.
    fn names(&mut self, role: &str) -> Vec<String> {
        let tree: serde_json::Value = serde_json::from_str(&self.spoken()).unwrap();
        let nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
        let named = nodes.filter(|node| node["role"] == role).filter_map(|node| node["label"].as_str());
        named.map(str::to_owned).collect()
    }
}

#[gpui::test]
fn the_words_of_today_are_counted_and_kept(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { daily_word_goal: 4., ..settings() }, cx);
    test.keys("mod-\\");
    test.put("uno.md", "queste parole non contano");
    test.put("codice.rs", "fn a() {}");
    test.open("uno.md").write("ma queste sì ").wait(1.);
    // Neither the words of a file that opens nor those of the code.
    test.open("codice.rs").write("let x = 1; ").wait(1.);
    test.open("uno.md").click("sidebar.stats");
    assert!(test.names("Label").contains(&"Parole oggi: 3".to_owned()), "{:?}", test.names("Label"));
    // A word that is still being counted is not lost.
    test.open("uno.md").write("adesso ").wait(61.);
    let file = |test: &Test| -> serde_json::Value {
        serde_json::from_str(&std::fs::read_to_string(test.path("config/writing-stats.json")).unwrap()).unwrap()
    };
    let written = file(&test);
    assert_eq!((&written["daily"][0]["wordsWritten"], &written["longestStreak"]), (&4.into(), &1.into()));
    assert_eq!(written["daily"][0]["filesWorkedOn"][0], test.path("uno.md"));
    let device = std::fs::read_to_string(test.path("config/device-id")).unwrap();
    assert_eq!(written["daily"][0]["byDevice"][&device]["words"], 4);
    test.click("stats.week");
    assert!(test.names("Label").contains(&"Attuale: 1".to_owned()));
    test.click("clear-goal");
    assert_eq!(test.settings_now().daily_word_goal, 0.);
}

#[gpui::test]
fn statistics_that_cannot_be_read_stay_as_they_are(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("config")).unwrap();
    std::fs::write(folder.path().join("config/writing-stats.json"), "{rotto").unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-n").write("una parola").wait(61.);
    assert_eq!(test.on_disk("config/writing-stats.json"), "{rotto");
}

#[gpui::test]
fn the_statistics_are_read_out_loud(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-\\");
    test.keys("mod-n").write("il lago e il lago").wait(1.).click("sidebar.stats").click("stats.week");
    let days = test.names("ListItem");
    assert_eq!(days.len(), 7);
    assert!(days[6].ends_with(": 5 parole") && days[5].ends_with(": 0 parole"), "{days:?}");
    test.keys("right");
    assert_eq!(test.names("ListItem").len(), 30);
    test.keys("right").wait(1.);
    assert_eq!(test.names("ListItem"), ["lago: 2, 100,0%"]);
}

#[gpui::test]
fn the_headings_lead_to_their_place(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-\\");
    test.put("uno.md", "# Uno\n\nuna parola\n\n## Due\n\ntesto\n\n# Tre\n");
    test.open("uno.md").wait(1.).click("sidebar.outline").click("heading-1").write("Il ");
    assert_eq!(test.shown(0), "Unouna parolaIl DuetestoTre");
    test.wait(1.);
    assert!(test.names("Button").contains(&"Il Due, 3 parole".to_owned()), "{:?}", test.names("Button"));
    test.click("fold-0");
    assert!(!test.names("Button").iter().any(|name| name.starts_with("Il Due")));
}

impl Test<'_> {
    /// Drags from the middle of something, that far.
    fn drag(&mut self, from: &'static str, (x, y): (f32, f32)) -> &mut Self {
        self.cx.run_until_parked();
        let start = self.cx.debug_bounds(from).unwrap().center();
        let end = start + gpui::point(gpui::px(x), gpui::px(y));
        let left = gpui::MouseButton::Left;
        self.cx.simulate_mouse_down(start, left, Default::default());
        self.cx.simulate_mouse_move(start + (end - start) * 0.5, left, Default::default());
        self.cx.simulate_mouse_move(end, left, Default::default());
        self.cx.simulate_mouse_up(end, left, Default::default());
        self.cx.run_until_parked();
        self
    }

    fn width(&mut self, of: &'static str) -> f32 {
        self.cx.run_until_parked();
        self.cx.debug_bounds(of).unwrap().size.width.into()
    }
}

#[gpui::test]
fn the_edges_are_dragged_and_have_keys(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.toggle_split(window, cx));
    let whole = test.width("pane-0") + test.width("pane-1");
    test.drag("panes-edge", (whole / 4., 0.));
    assert!((test.width("pane-0") / whole - 0.75).abs() < 0.01, "{}", test.width("pane-0") / whole);
    test.click("panes-edge").keys("home shift-right");
    assert!((test.width("pane-0") / whole - 0.6).abs() < 0.01);

    let wide = |test: &mut Test| test.settings_now().sidebar_width;
    test.window.update(test.cx, |this, cx| this.open_panel(crate::side::Panel::Files, cx));
    test.click("sidebar-edge").keys("left");
    assert_eq!(wide(&mut test), 244.);
    test.keys("shift-left shift-left shift-left");
    assert_eq!(wide(&mut test), 160.);
    test.drag("sidebar-edge", (40., 0.));
    // The edge is where the pointer is, that took it two points before its end.
    assert_eq!(wide(&mut test), 198.);
    test.keys("home");
    assert_eq!(wide(&mut test), 260.);

    // A closed sidebar has nothing for the keys nor for a screen reader.
    for there in [false, true] {
        test.window.update(test.cx, |this, cx| this.toggle_sidebar(cx));
        test.cx.run_until_parked();
        assert_eq!((test.names("Complementary").len() == 1, test.names("Splitter").len()), (there, 1 + usize::from(there)));
    }
}

impl Test<'_> {
}

#[gpui::test]
fn the_user_chooses_the_keys(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let bold = "keybindings.action.format.bold";
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-,");
    test.search_settings("");
    test.write("grassetto").click(bold);
    // The keys of another command: they are exchanged. What writes is not taken.
    test.keys("a mod-k");
    assert!(test.names("Status").iter().any(|said| said.contains("Scambiare con")), "{:?}", test.names("Status"));
    assert!(test.window.read_with(test.cx, |this, _| this.palette.is_none()));
    test.keys("enter");
    let file = test.on_disk("config/keybindings.json");
    assert_eq!(file, "{\n  \"view.commandPalette\": \"Mod+B\",\n  \"format.bold\": \"Mod+K\"\n}");
    // Second thoughts, with the keys and with the button that has them.
    test.press("enter").keys("mod-j escape").press("enter").keys("mod-j tab tab").press("enter");
    assert_eq!(test.on_disk("config/keybindings.json"), file);

    test.keys("escape mod-a mod-k").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "**uno**");
    test.keys("mod-b");
    assert!(test.window.read_with(test.cx, |this, _| this.palette.is_some()));
    // The next time they are the same.
    assert_eq!(Environment::load(folder.path().join("config")).shortcuts.len(), 2);

    test.keys("escape mod-,");
    test.search_settings("");
    test.write("grassetto").click("keybindings.action.format.bold-reset");
    // Also the command that had taken these keys.
    test.keys("escape mod-a mod-b").wait(2.1);
    assert!(test.window.read_with(test.cx, |this, _| this.palette.is_none()));
    assert_eq!(test.on_disk("uno.md"), "uno");
}

#[gpui::test]
fn every_command_that_says_its_keys_has_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let test = start(&folder, settings(), cx);
    let without = test.cx.update(|_, cx| {
        let keymap = cx.key_bindings();
        let keymap = keymap.borrow();
        let has = |shortcut: &crate::keys::Shortcut| {
            keymap.bindings().any(|binding| {
                let strokes = binding.keystrokes();
                shortcut.is(binding.action()) && strokes.len() == 1 && shortcut.strokes().into_iter().any(|keys| gpui::Keystroke::parse(String::leak(keys)).unwrap() == *strokes[0].inner())
            })
        };
        crate::keys::ALL.iter().filter(|shortcut| !has(shortcut)).map(|shortcut| shortcut.key).collect::<Vec<_>>()
    });
    assert_eq!(without, Vec::<&str>::new());
}

#[gpui::test]
fn all_the_keys_are_in_one_panel_and_are_changed_there(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-/");
    let spoken = test.spoken();
    let first = if cfg!(target_os = "macos") { "Elimina riga corrente: Cmd+Shift+Backspace" } else { "Elimina riga corrente: Ctrl+Shift+Backspace" };
    for words in ["Scorciatoie da tastiera", "TITOLI", "Modalità di scrittura", first, "Stampa il documento"] {
        assert!(spoken.to_lowercase().contains(&words.to_lowercase()), "{words}: {spoken}");
    }
    let bold = "shortcut-keybindings.action.format.bold";
    let waits = |test: &mut Test, name: &str| test.names(name).into_iter().find(|said| said.starts_with("Grassetto"));
    test.click(bold);
    assert_eq!(waits(&mut test, "Status").as_deref(), Some("Grassetto: Premi un tasto..."));
    // Those of another command are not taken, and nothing that has them starts.
    test.keys("mod-k");
    assert!(waits(&mut test, "Alert").unwrap().contains("Conflitto: "));
    assert!(test.window.read_with(test.cx, |this, _| this.palette.is_none() && this.shortcuts.is_some()));
    // Escape is of who waits, and then of the panel.
    test.keys("escape");
    assert!(test.window.read_with(test.cx, |this, _| this.shortcuts.is_some()));
    test.press("enter").keys("mod-j");
    assert_eq!(test.on_disk("config/keybindings.json"), "{\n  \"format.bold\": \"Mod+J\"\n}");
    test.keys("escape mod-a mod-j").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "**uno**");
    test.keys("mod-/").click("shortcut-reset-keybindings.action.format.bold");
    assert_eq!(test.on_disk("config/keybindings.json"), "{}");
    test.click("sheet-close").keys("mod-a mod-b").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "uno");
}

/// Opens a folder `libro` with some files, and gives the keys to the tree.
fn tree<'a>(folder: &'a TempDir, files: &[(&str, &str)], cx: &'a mut TestAppContext) -> Test<'a> {
    let test = start(folder, settings(), cx);
    for (name, text) in files {
        std::fs::create_dir_all(folder.path().join("libro").join(name).parent().unwrap()).unwrap();
        test.put(&format!("libro/{name}"), text);
    }
    let inside = test.path("libro");
    test.window.update_in(test.cx, |this, window, cx| {
        this.sidebar_open = true;
        this.open_folder(inside, cx);
        window.focus(&this.tree.focus, cx);
    });
    test.cx.run_until_parked();
    test
}

impl Test<'_> {
    /// What the tree shows.
    fn tree(&mut self) -> Vec<String> {
        self.cx.run_until_parked();
        let names = self.names("TreeItem");
        let mut places: Vec<_> = names
            .into_iter()
            .map(|name| {
                let file = String::leak(format!("file-{}", name.split(',').next().unwrap()));
                (self.cx.debug_bounds(file).unwrap().origin.y, name)
            })
            .collect();
        places.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
        places.into_iter().map(|(_, name)| name).collect()
    }

    /// Chooses from the menu of a file, by its name.
    fn choose(&mut self, file: &'static str, item: &str) -> &mut Self {
        self.cx.run_until_parked();
        let place = self.cx.debug_bounds(file).unwrap().center();
        self.cx.simulate_mouse_down(place, gpui::MouseButton::Right, Default::default());
        self.cx.simulate_mouse_up(place, gpui::MouseButton::Right, Default::default());
        self.cx.run_until_parked();
        let menu = self.window.read_with(self.cx, |this, cx| this.tree.menu.as_ref().unwrap().0.read(cx).labels());
        let at = menu.iter().position(|label| label.as_ref() == item).unwrap_or_else(|| panic!("{item} is not in {menu:?}"));
        self.click(String::leak(format!("menu-{at}")))
    }
}

#[gpui::test]
fn the_keys_go_around_the_tree(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &[("parte/a/b/c/d/fondo.md", "in fondo"), ("uno.md", "uno")], cx);
    // The folders of the first level are open.
    assert_eq!(test.tree(), ["parte", "a", "uno.md"]);
    test.keys("down right right right right right");
    test.cx.run_until_parked();
    test.keys("right");
    // This one was too deep: it is read now.
    test.cx.run_until_parked();
    test.keys("right right right enter");
    assert_eq!(test.shown(0), "in fondo");
    assert_eq!(test.tree(), ["parte", "a", "b", "c", "d", "fondo.md", "uno.md"]);
}

#[gpui::test]
fn files_are_made_and_named_in_the_tree(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &[("parte/uno.md", "uno"), ("due.md", "due")], cx);
    test.choose("file-parte", "Nuovo file").write("Cap. 1/2").keys("enter");
    assert_eq!(test.on_disk("libro/parte/Cap. 1-2.md"), "");
    assert_eq!((test.tabs(0), test.tree()), (vec!["Cap. 1-2".to_owned()], ["parte", "Cap. 1-2.md", "uno.md", "due.md"].map(String::from).to_vec()));
    test.write("testo").wait(2.1);
    // The folder has another name, and so do the files in it.
    test.choose("file-parte", "Rinomina").write("Parte 1.5").keys("enter");
    test.open("libro/Parte 1.5/Cap. 1-2.md").write(" e altro").wait(2.1);
    assert_eq!(test.on_disk("libro/Parte 1.5/Cap. 1-2.md"), "testo e altro");
    assert_eq!(test.tree(), ["Parte 1.5", "Cap. 1-2.md", "uno.md", "due.md"]);
    // A file keeps its extension, unless the name has another one.
    test.put("libro/note.md", "note");
    test.window.update_in(test.cx, |this, _, cx| this.read_files(cx));
    test.choose("file-note.md", "Rinomina").write("Note 1.2").keys("enter");
    test.choose("file-Note 1.2.md", "Rinomina").write("note.txt").keys("enter");
    test.cx.run_until_parked();
    assert_eq!(test.on_disk("libro/note.txt"), "note");
    std::fs::remove_file(folder.path().join("libro/note.txt")).unwrap();
    test.window.update_in(test.cx, |this, _, cx| this.read_files(cx));
    // The name of another file: nothing happens to it.
    test.choose("file-due.md", "Rinomina").write("tre").keys("escape");
    test.put("libro/tre.md", "tre");
    // By the menu there is a box, that stays if the name cannot be; with F2 it is in the row.
    test.choose("file-due.md", "Nuovo file").write("tre").keys("enter");
    assert!(test.cx.debug_bounds("name-box").is_some());
    assert_eq!(test.notices(), ["Impossibile creare «tre.md»"]);
    test.write("quattro").keys("escape");
    assert!(test.cx.debug_bounds("name-box").is_none());
    test.window.update_in(test.cx, |this, window, cx| {
        let keys: Vec<_> = this.notices.iter().map(|notice| notice.key.clone()).collect();
        keys.iter().for_each(|key| this.dismiss(key, cx));
        this.act(crate::files::Act::Rename, &format!("{}/due.md", this.folder.clone().unwrap()), false, window, cx);
    });
    test.cx.run_until_parked();
    assert!(test.cx.debug_bounds("name-box").is_none());
    test.keys("escape");
    test.choose("file-due.md", "Rinomina").write("tre").keys("enter");
    assert_eq!((test.on_disk("libro/tre.md"), test.on_disk("libro/due.md")), ("tre".into(), "due".into()));
    assert_eq!(test.notices(), ["Impossibile rinominare in «tre»"]);
}

#[gpui::test]
fn files_are_copied_moved_and_thrown_away(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &[("parte/uno.md", "uno"), ("due.md", "due"), ("senza cestino.md", "tre")], cx);
    std::fs::write(folder.path().join("libro/foto.png"), [0xFF, 0]).unwrap();
    test.window.update_in(test.cx, |this, _, cx| this.read_files(cx));
    test.choose("file-foto.png", "Duplica").choose("file-foto.png", "Duplica");
    assert_eq!(std::fs::read(folder.path().join("libro/foto (copia 2).png")).unwrap(), [0xFF, 0]);
    assert!(folder.path().join("libro/foto (copia).png").exists());
    // Into a folder, and back.
    test.open("libro/due.md");
    let (from, to) = (test.path("libro/due.md"), test.path("libro/parte"));
    test.window.update_in(test.cx, |this, window, cx| this.move_into(&from, &to, window, cx));
    test.cx.run_until_parked();
    assert_eq!(test.on_disk("libro/parte/due.md"), "due");
    test.write("altro ").wait(2.1).remedy();
    test.cx.run_until_parked();
    assert_eq!(test.on_disk("libro/due.md"), "altro due");
    // The tab of a file that goes to the trash goes too, and nothing leads there any more.
    let is_known = |test: &mut Test| {
        test.cx.update(|_, cx| {
            let settings = &cx.global::<Environment>().settings;
            (settings.recent_files.iter().any(|file| file.path.ends_with("due.md")), settings.pinned_files.iter().any(|path| path.ends_with("due.md")))
        })
    };
    test.cx.update(|_, cx| {
        cx.global_mut::<Environment>().change(|settings| {
            let due = settings.recent_files.iter().find(|file| file.path.ends_with("due.md")).unwrap().path.clone();
            settings.pinned_files.push(due);
        });
    });
    assert_eq!(is_known(&mut test), (true, true));
    test.choose("file-due.md", "Elimina").answer("Sposta nel Cestino");
    assert_eq!(is_known(&mut test), (false, false));
    assert!(!folder.path().join("libro/due.md").exists() && test.tabs(0).is_empty());
    // What no file has any more stays, and does not make the file again.
    test.put("libro/tre.md", "tre");
    test.window.update_in(test.cx, |this, _, cx| this.read_files(cx));
    test.open("libro/tre.md").write("mie ").choose("file-tre.md", "Elimina").answer("Sposta nel Cestino").wait(3.);
    assert!(!folder.path().join("libro/tre.md").exists());
    assert_eq!((test.tabs(0), test.shown(0)), (vec!["tre*".to_owned()], "mie tre".into()));
    // Without a trash, only if the user says so again.
    test.choose("file-senza cestino.md", "Elimina").answer("Sposta nel Cestino").answer("Annulla");
    assert_eq!(test.on_disk("libro/senza cestino.md"), "tre");
    test.choose("file-senza cestino.md", "Elimina").answer("Sposta nel Cestino").answer("Elimina per sempre");
    assert!(!folder.path().join("libro/senza cestino.md").exists());
}

impl Test<'_> {
    /// Clicks a file with some keys held.
    fn click_with(&mut self, file: &'static str, modifiers: gpui::Modifiers) -> &mut Self {
        self.cx.run_until_parked();
        let place = self.cx.debug_bounds(file).unwrap().center();
        self.cx.simulate_click(place, modifiers);
        self.cx.run_until_parked();
        self
    }

    fn pinned(&mut self) -> Vec<String> {
        let files = self.cx.update(|_, cx| cx.global::<Environment>().settings.pinned_files.clone());
        files.iter().map(|path| path.rsplit(std::path::MAIN_SEPARATOR).next().unwrap().to_owned()).collect()
    }
}

#[gpui::test]
fn several_files_are_chosen_and_thrown_away_together(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let files = [("a.md", "a"), ("b.md", "b"), ("c.md", "c"), ("d.md", "d"), ("parte/x.md", "x"), ("senza cestino.md", "s")];
    let mut test = tree(&folder, &files, cx);
    let (command, shift) = (test.cx.update(|_, cx| gpui::Modifiers::secondary_key(cx)), gpui::Modifiers::shift());
    // Those already there stay.
    test.choose("file-b.md", "Metti in evidenza");
    test.click("file-a.md").click_with("file-c.md", shift).choose("file-c.md", "Metti in evidenza");
    assert_eq!(test.pinned(), ["b.md", "a.md", "c.md"]);
    // To choose is not to open.
    assert_eq!(test.tabs(0), ["a"]);
    test.click_with("file-b.md", command).choose("file-a.md", "Elimina (2)").answer("Annulla");
    assert_eq!(test.tree().len(), 7);
    test.choose("file-a.md", "Elimina (2)").answer("Sposta nel Cestino");
    assert_eq!(test.tree(), ["parte", "x.md", "b.md", "d.md", "senza cestino.md"]);
    assert!(test.tabs(0).is_empty());
    assert_eq!(test.notices(), ["Spostato nel Cestino"]);
    // One of them has no trash: the user is asked only for that one.
    test.click("file-b.md").write("altro ").click_with("file-senza cestino.md", command);
    test.choose("file-b.md", "Elimina (2)").answer("Sposta nel Cestino").answer("Annulla").wait(3.);
    assert_eq!(test.tree(), ["parte", "x.md", "d.md", "senza cestino.md"]);
    assert!(!folder.path().join("libro/b.md").exists());
    // A file that is not one of them has its own menu.
    test.click("file-d.md").click_with("file-senza cestino.md", command).click_with("file-d.md", command);
    test.choose("file-d.md", "Elimina").answer("Sposta nel Cestino");
    assert_eq!(test.tree(), ["parte", "x.md", "senza cestino.md"]);
}

#[gpui::test]
fn the_keys_choose_several_files(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &[("a.md", "a"), ("b.md", "b"), ("c.md", "c"), ("d.md", "d")], cx);
    test.keys("down down shift-down shift-down shift-up delete").answer("Sposta nel Cestino");
    assert_eq!(test.tree(), ["a.md", "d.md"]);
    // The arrow alone begins again.
    test.keys("home shift-down up delete").answer("Sposta nel Cestino");
    assert_eq!(test.tree(), ["d.md"]);
}

#[gpui::test]
fn the_tree_is_filtered_and_sorted(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &[("parte/Lago.md", ""), ("alba.md", ""), ("zolla.md", "")], cx);
    test.choose("file-zolla.md", "Metti in evidenza");
    assert!(test.names("Group").contains(&"In evidenza".to_owned()));
    test.click("tree-sort").click("menu-1");
    assert_eq!(test.tree(), ["parte", "Lago.md", "zolla.md", "alba.md"]);
    let filter = test.window.read_with(test.cx, |this, cx| this.tree.filter_focus(cx).unwrap());
    test.cx.update(|window, cx| window.focus(&filter, cx));
    test.write("lago");
    assert_eq!(test.tree(), ["parte", "Lago.md"]);
}

#[gpui::test]
fn the_files_can_be_cards_with_their_first_lines(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &[("parte/Lago.md", "# Il lago\n\nEra fermo."), ("alba.txt", "Prima luce"), ("lungo.md", &"a".repeat(3000))], cx);
    test.click("files-view");
    assert_eq!(test.settings_now().sidebar_file_view, lettera_config::settings::SidebarFileView::Card);
    let previews = |test: &mut Test| test.window.read_with(test.cx, |this, _| this.tree.previews());
    assert_eq!(previews(&mut test)[..2], ["Il lago Era fermo.", "Prima luce"]);
    assert!(test.names("Button").contains(&"Lago.md, Oggi".to_owned()), "{:?}", test.names("Button"));
    // A folder closes, and a card opens its file.
    test.click("file-parte").click("file-alba.txt");
    assert_eq!(test.tabs(0), ["alba"]);
    assert!(!test.names("Button").contains(&"Lago.md, Oggi".to_owned()));
    // The largest is the first.
    test.click("files-view").click("tree-sort").click("menu-4");
    assert_eq!(test.tree(), ["parte", "lungo.md", "alba.txt"]);
}

#[gpui::test]
fn with_a_chapter_comes_its_project(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir_all(folder.path().join("libro/capitoli")).unwrap();
    test.put("libro/lettera.json", r#"{"binderVersion": "1", "title": "Il lago", "tree": []}"#);
    test.put("libro/capitoli/uno.md", "uno");
    test.open("libro/capitoli/uno.md");
    assert_eq!(test.tree(), ["capitoli", "uno.md", "lettera.json"]);
    let title = test.window.read_with(test.cx, |this, _| this.tree.title());
    assert_eq!(title.as_deref(), Some("Il lago"));
    // Another one does not take its place.
    std::fs::create_dir(folder.path().join("altro")).unwrap();
    test.put("altro/lettera.json", r#"{"binderVersion": "1", "title": "Altro", "tree": []}"#);
    test.put("altro/due.md", "due");
    test.open("altro/due.md");
    assert_eq!(test.tree().len(), 3);
}

#[gpui::test]
fn only_the_rows_on_the_screen_are_made(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..400).map(|n| format!("{n:03}.md")).collect();
    let files: Vec<(&str, &str)> = names.iter().map(|name| (name.as_str(), "")).collect();
    let mut test = tree(&folder, &files, cx);
    assert!(test.tree().len() < 100);
    test.keys("end");
    let seen = test.tree();
    assert!(seen.len() < 100 && seen.last().is_some_and(|name| name == "399.md"), "{seen:?}");
    let last = test.cx.debug_bounds("file-399.md").unwrap();
    let height = test.cx.update(|window, _| window.viewport_size().height);
    assert!(last.bottom() <= height, "{last:?}");
    test.keys("home");
    assert_eq!(test.tree()[0], "000.md");
}

#[gpui::test]
fn a_folder_among_the_files_is_the_folder_of_the_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir(folder.path().join("libro")).unwrap();
    let paths = vec![test.path("libro"), test.put("uno.md", "uno")];
    test.window.update_in(test.cx, |this, window, cx| this.start(Start::Files(paths), window, cx));
    test.cx.run_until_parked();
    assert_eq!(test.shown(0), "uno");
    let inside = test.path("libro");
    test.window.read_with(test.cx, |this, _| assert_eq!(this.folder.as_deref(), Some(inside.as_str())));
}

#[gpui::test]
fn a_text_is_found_in_all_the_folder(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir(folder.path().join("libro")).unwrap();
    test.put("libro/due.md", "# Titolo\n\nIl lago era fermo.\n\nPerché **il lago** di notte è 🙂 un lago.\n\nIl lago era fermo.\n");
    test.put("libro/uno.md", "nessuno");
    test.put("libro/codice.rs", "// lago");
    test.put("libro/tre.txt", "Laghi e LAGO");
    test.keys("mod-shift-f");
    assert!(test.names("Status").iter().any(|text| text.starts_with("Apri una cartella")));
    let inside = test.path("libro");
    test.window.update_in(test.cx, |this, _, cx| this.open_folder(inside, cx));
    test.keys("mod-shift-f").write("lago").wait(1.);
    let hits = |test: &mut Test| -> Vec<String> {
        let buttons = test.names("Button");
        buttons.into_iter().filter(|name| name.chars().next().is_some_and(char::is_numeric)).collect()
    };
    assert_eq!(hits(&mut test).len(), 5, "{:?}", test.names("Button"));
    assert!(test.names("Status").contains(&"5 risultati in 2 file".to_owned()), "{:?}", test.names("Status"));
    // The second «lago» of the paragraph, then the line that is the same as the first one.
    test.click("hit-2").write("mare");
    assert_eq!(test.shown(0), "TitoloIl lago era fermo.Perché il lago di notte è 🙂 un mare.Il lago era fermo.");
    test.click("hit-3").write("fiume");
    assert_eq!(test.shown(0), "TitoloIl lago era fermo.Perché il lago di notte è 🙂 un mare.Il fiume era fermo.");
    test.click("workspaceSearch.options.caseSensitive").wait(1.);
    assert!(!hits(&mut test).iter().any(|name| name.contains("LAGO")));
    // An expression that is not finished finds nothing, and the text that is not there says so.
    test.click("workspaceSearch.options.regex").keys("mod-shift-f").write("(").wait(1.);
    assert_eq!(hits(&mut test).len(), 0);
    assert!(test.names("Status").contains(&"Nessun risultato".to_owned()));
}

#[gpui::test]
fn the_pages_go_to_the_printer_with_their_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("Capitolo.md", "# Uno\n\ntesto");
    test.put("codice.rs", "fn a() {}");
    test.open("codice.rs").keys("mod-p").open("Capitolo.md").write("Il ").keys("mod-p");
    test.cx.run_until_parked();
    let printed = test.cx.update(|_, cx| std::mem::take(&mut cx.default_global::<crate::print::Printed>().0));
    assert_eq!(printed.len(), 1);
    assert_eq!(printed[0].0, "Capitolo");
    assert!(printed[0].1.starts_with(b"%PDF"));
    // Printing does not save, nor changes the document.
    assert_eq!(test.shown(0), "Il Unotesto");
}

fn a_picture() -> gpui::Image {
    let mut data = std::io::Cursor::new(Vec::new());
    image::RgbaImage::new(3, 2).write_to(&mut data, image::ImageFormat::Png).unwrap();
    gpui::Image::from_bytes(gpui::ImageFormat::Png, data.into_inner())
}

#[gpui::test]
fn a_picture_goes_where_it_was_pasted(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno\n\ndue");
    test.put("altro.md", "altro");
    test.open("altro.md").open("uno.md");
    test.cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_image(&a_picture())));
    test.window.update_in(test.cx, |this, window, cx| {
        let id = this.panes.active().unwrap().id();
        let view = this.view(id, window, cx).unwrap();
        view.update(cx, |view, cx| view.select(lettera_doc::Selection::cursor(4), window, cx));
    });
    test.cx.dispatch_action(lettera_editor::actions::Paste);
    test.wait(2.1);
    let text = test.on_disk("uno.md");
    let picture = text.lines().nth(2).unwrap();
    assert!(text.starts_with("uno\n\n![](assets/") && text.ends_with("-image.png)\n\ndue"), "{text}");
    let src = picture.strip_prefix("![](").and_then(|src| src.strip_suffix(')')).unwrap();
    assert_eq!(std::fs::read(folder.path().join(src)).unwrap(), a_picture().bytes);
    assert_eq!(test.on_disk("altro.md"), "altro");
}

#[gpui::test]
fn a_picture_that_is_late_goes_with_its_text(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno\n\ndue");
    test.open("uno.md");
    let view = test.window.update_in(test.cx, |this, window, cx| {
        let id = this.panes.active().unwrap().id();
        this.view(id, window, cx).unwrap()
    });
    let markdown = |view: &lettera_editor::EditorView| {
        lettera_formats::markdown::write(&view.editor().state().doc().to_model(), None).unwrap()
    };
    view.update_in(test.cx, |view, window, cx| {
        let cursor = |at| lettera_doc::Selection::cursor(at);
        view.select(cursor(4), window, cx);
        let place = view.keep_place(None).unwrap();
        let none = view.keep_place(None).unwrap();
        view.select(cursor(1), window, cx);
        view.run(window, cx, |tr| tr.insert_text("prima ").map(|()| true));
        // The other pane has the same document, and changes it too.
        let other = crate::document::Document::parse("zero prima uno\n\ndue").unwrap();
        view.follow(&other.doc, window, cx);
        assert!(!view.insert_pictures(none, &[], window, cx));
        assert!(view.insert_pictures(place, &["a.png", "b.png"].map(lettera_doc::commands::picture), window, cx));
        assert_eq!(markdown(view), "zero prima uno\n\n![](a.png)![](b.png)\n\ndue");
        // Only once.
        assert!(!view.insert_pictures(place, &[lettera_doc::commands::picture("c.png")], window, cx));
        view.run(window, cx, |tr| tr.insert_text("!").map(|()| true));
        assert!(markdown(view).starts_with("zero prima !uno"), "the cursor stays where the user is");
    });
}

#[gpui::test]
fn files_are_dropped_on_the_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::write(test.path("foto.png"), a_picture().bytes).unwrap();
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    let drop = |test: &mut Test, names: &[&str]| {
        let files = names.iter().map(|name| PathBuf::from(test.path(name))).collect();
        let position = gpui::point(gpui::px(500.), gpui::px(300.));
        use gpui::FileDropEvent::{Entered, Pending, Submit};
        for event in [Entered { position, paths: gpui::ExternalPaths(files) }, Pending { position }, Submit { position }] {
            test.cx.simulate_event(event);
        }
        test.cx.run_until_parked();
    };
    // Without a document a picture opens by itself: it is not a text.
    drop(&mut test, &["foto.png"]);
    assert_eq!(test.tabs(0), ["foto"]);
    assert!(test.cx.debug_bounds("picture").is_some());
    let told = "3 × 2  ·  PNG  ·  ";
    assert!(test.names("Label").iter().any(|name| name.starts_with(told)), "{:?}", test.names("Label"));
    test.write("niente").keys("mod-s").wait(2.1);
    assert_eq!(std::fs::read(test.path("foto.png")).unwrap(), a_picture().bytes);
    // A text is opened; on a text, a picture is added to it.
    drop(&mut test, &["uno.md"]);
    drop(&mut test, &["foto.png", "due.md"]);
    test.wait(2.1);
    assert_eq!(test.tabs(0), ["foto", "uno", "due"]);
    assert!(test.on_disk("uno.md").contains("![](assets/"), "{}", test.on_disk("uno.md"));
}

#[gpui::test]
fn a_picture_that_cannot_be_read_is_said(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    let files = gpui::ExternalPaths([PathBuf::from(test.path("manca.png"))].into_iter().collect());
    test.cx.update(|_, cx| cx.write_to_clipboard(gpui::ClipboardItem { entries: vec![gpui::ClipboardEntry::ExternalPaths(files)] }));
    test.cx.dispatch_action(lettera_editor::actions::Paste);
    test.wait(2.1);
    assert!(test.notices().iter().any(|notice| notice.contains("Impossibile aggiungere")), "{:?}", test.notices());
    assert_eq!(test.on_disk("uno.md"), "uno");
}

#[gpui::test]
fn a_picture_chosen_for_a_document_goes_in_that_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let foto = PathBuf::from(test.path("foto.png"));
    std::fs::write(&foto, a_picture().bytes).unwrap();
    for name in ["qui", "altrove"] {
        std::fs::create_dir(test.path(name)).unwrap();
        test.put(&format!("{name}/uno.md"), name);
    }
    // Two documents in two panes: the panel was asked for the second one.
    test.open("qui/uno.md");
    test.cx.dispatch_action(crate::menus::ToggleSplit);
    test.window.update(test.cx, |this, _| this.panes.focus(1));
    test.open("altrove/uno.md");
    test.cx.dispatch_action(crate::menus::InsertPictures);
    test.window.update_in(test.cx, |this, window, cx| this.focus_pane(0, window, cx));
    test.cx.simulate_path_prompt_response(|_| Some(vec![foto]));
    test.wait(2.1);
    assert!(test.on_disk("altrove/uno.md").contains("![](assets/"));
    assert_eq!(test.on_disk("qui/uno.md"), "qui");
    assert_eq!(std::fs::read_dir(test.path("altrove/assets")).unwrap().count(), 1);
    assert!(!folder.path().join("qui/assets").exists());
    // Nobody chose anything.
    test.cx.dispatch_action(crate::menus::InsertPictures);
    test.cx.simulate_path_prompt_response(|_| None);
    test.wait(2.1);
    assert_eq!(test.on_disk("qui/uno.md"), "qui");
}

// The preview of a source.

impl Test<'_> {
    /// The first block that a pane shows.
    fn top(&mut self, pane: usize) -> f32 {
        // What one frame moves is seen in the next.
        self.cx.update(|window, _| window.refresh());
        self.cx.run_until_parked();
        self.window.update_in(self.cx, |this, window, cx| {
            let id = this.panes.panes()[pane].active().unwrap().id();
            this.view(id, window, cx).unwrap().read(cx).first_shown()
        })
    }

    fn kinds(&mut self) -> [Vec<Kind>; 2] {
        self.window.read_with(self.cx, |this, _| {
            [0, 1].map(|pane| this.panes.panes()[pane].tabs().iter().map(|tab| tab.kind).collect())
        })
    }
}

#[gpui::test]
fn a_document_becomes_its_source_with_the_preview(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    // As someone wrote it, and not as the app would.
    let source = "---\na: 1\n---\n\nTitolo\n======\n\n* **uno**\n* due\n";
    test.put("uno.md", source);
    test.open("uno.md").keys("mod-alt-p");
    let id = test.active();
    assert_eq!(test.kinds(), [vec![Kind::Code], vec![Kind::Preview(id)]]);
    assert_eq!(test.shown(0), source.replace('\n', ""));
    assert_eq!(test.shown(1), "Titolounodue");
    assert_eq!((test.tabs(0), test.on_disk("uno.md")), (vec!["uno".to_owned()], source.trim_end().to_owned()));
    assert!(test.spoken().contains("Anteprima Markdown"));

    // What is written is seen after a pause, once.
    test.keys("mod-down").write("* tre").wait(0.1);
    assert_eq!(test.shown(1), "Titolounodue");
    test.write("!").wait(0.1);
    assert_eq!(test.shown(1), "Titolounodue", "the pause starts again");
    test.wait(0.1);
    assert_eq!(test.shown(1), "Titolounoduetre!");
    assert_eq!((test.tabs(0), test.tabs(1)), (vec!["uno*".to_owned()], vec!["uno".to_owned()]));
    test.keys("mod-z").wait(0.2);
    assert_eq!(test.shown(1), "Titolounodue", "undoing is a change too");
    test.write("* tre");

    // Going back writes the file as it is, and the document has all of it.
    test.keys("mod-alt-p");
    assert_eq!(test.on_disk("uno.md"), format!("{source}* tre"));
    assert_eq!(test.kinds(), [vec![Kind::Rich], vec![]]);
    assert_eq!((test.shown(0), test.tabs(0)), ("Titolounoduetre".into(), vec!["uno".to_owned()]));
    test.write("Il ").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "---\na: 1\n---\n\n# Il Titolo\n\n-   **uno**\n    \n-   due\n    \n-   tre");
}

#[gpui::test]
fn a_preview_finds_the_pictures_of_its_document(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir(test.path("note")).unwrap();
    test.put("note/uno.md", "![](foto/due%20gatti.png) ![](https://esempio.it/a.png)");
    test.open("note/uno.md").keys("mod-alt-p");
    let sources = test.window.update_in(test.cx, |this, window, cx| {
        let id = this.panes.panes()[1].active().unwrap().id();
        let view = this.view(id, window, cx).unwrap();
        let view = view.read(cx);
        let mut found = Vec::new();
        view.editor().state().doc().descendants(|node, _| {
            if node.kind() == &lettera_model::NodeType::Image {
                found.push(view.picture_source(node));
            }
            true
        });
        found
    });
    let [Some(gpui::Resource::Path(file)), Some(gpui::Resource::Embedded(address))] = &sources[..] else {
        panic!("{} pictures", sources.len())
    };
    assert_eq!(**file, *folder.path().join("note/foto/due gatti.png"));
    assert_eq!(address, "https://esempio.it/a.png");
}

#[gpui::test]
fn a_preview_is_only_read(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "- [ ] uno\n\ndue");
    test.open("uno.md").keys("mod-alt-p");
    test.window.update_in(test.cx, |this, window, cx| this.focus_pane(1, window, cx));
    test.write("no").keys("backspace enter mod-b mod-a mod-x mod-v mod-z delete").wait(5.);
    assert_eq!((test.shown(1), test.tabs(1)), ("unodue".into(), vec!["uno".to_owned()]));
    assert_eq!(test.on_disk("uno.md"), "- [ ] uno\n\ndue");
    // What was selected can be copied.
    test.keys("mod-a mod-c");
    let copied = test.cx.read_from_clipboard().and_then(|item| item.text()).unwrap();
    assert!(copied.contains("due"), "{copied}");
    // Saving from here saves the source, and going back works from here too.
    test.window.update_in(test.cx, |this, window, cx| this.focus_pane(0, window, cx));
    test.write("# ");
    test.window.update_in(test.cx, |this, window, cx| this.focus_pane(1, window, cx));
    test.keys("mod-s");
    assert_eq!(test.on_disk("uno.md"), "# - [ ] uno\n\ndue");
    test.keys("mod-alt-p");
    assert_eq!(test.kinds(), [vec![Kind::Rich], vec![]]);
}

#[gpui::test]
fn a_document_without_a_file_has_its_preview(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-n").write("ciao").keys("mod-alt-p");
    assert_eq!((test.shown(0), test.shown(1), test.tabs(0)), ("ciao".into(), "ciao".into(), vec!["Senza titolo*".to_owned()]));
    test.write("# ").keys("mod-alt-p");
    assert_eq!(test.tabs(0), ["Senza titolo*"]);
    test.keys("mod-alt-p").keys("mod-s");
    test.save_panel("nuovo.md");
    assert_eq!((test.on_disk("nuovo.md"), test.tabs(0), test.tabs(1)), ("# ciao".into(), vec!["nuovo".to_owned()], vec!["nuovo".to_owned()]));
}

#[gpui::test]
fn closing_a_preview_gives_the_document_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "# uno");
    test.open("uno.md").keys("mod-alt-p");
    let preview = test.window.read_with(test.cx, |this, _| this.panes.panes()[1].active().unwrap().id());
    test.window.update_in(test.cx, |this, window, cx| this.close(preview, window, cx));
    assert_eq!((test.kinds(), test.shown(0)), ([vec![Kind::Rich], vec![]], "uno".into()));

    // With something to save the source stays, and it can have its preview again.
    test.keys("mod-alt-p").write("#");
    let preview = test.window.read_with(test.cx, |this, _| this.panes.panes()[1].active().unwrap().id());
    test.window.update_in(test.cx, |this, window, cx| this.close(preview, window, cx));
    assert_eq!((test.kinds(), test.shown(0)), ([vec![Kind::Code], vec![]], "## uno".into()));
    test.keys("mod-alt-p");
    assert_eq!((test.shown(1), test.tabs(0)), ("uno".into(), vec!["uno*".to_owned()]));

    // Closing the source closes the preview.
    test.wait(2.1);
    let source = test.active();
    test.window.update_in(test.cx, |this, window, cx| this.close(source, window, cx));
    assert_eq!(test.kinds(), [vec![], vec![]]);
}

#[gpui::test]
fn a_source_changed_by_another_app_is_read_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "# uno");
    test.open("uno.md").keys("mod-alt-p");
    test.put_from_outside("uno.md", "# *due*");
    test.cx.deactivate_window();
    test.cx.update(|window, _| window.activate_window());
    test.wait(0.2);
    assert_eq!((test.shown(0), test.shown(1)), ("# *due*".into(), "due".into()));
    // A file that cannot be written: nothing changes.
    test.write("x");
    test.put_from_outside("uno.md", "tre");
    test.keys("mod-alt-p").answer("Annulla");
    assert_eq!(test.kinds()[0], [Kind::Code]);
    assert_eq!(test.on_disk("uno.md"), "tre");
}

#[gpui::test]
fn the_session_has_no_previews(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "# uno");
    test.open("uno.md").keys("mod-alt-p").wait(5.);
    assert!(test.close_window());
    let settings = test.cx.read(|cx| cx.global::<Environment>().settings.clone());
    let mut test = start(&folder, settings, &mut test.cx.cx);
    test.wait(1.);
    assert_eq!((test.kinds()[0].as_slice(), test.shown(0)), ([Kind::Rich].as_slice(), "uno".into()));
}

#[gpui::test]
fn a_preview_scrolls_with_its_source(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let part = |name: &str| format!("# {name}\n\n{}", "testo\n\n".repeat(100));
    test.put("uno.md", &["uno", "due", "tre"].map(part).concat());
    test.open("uno.md").keys("mod-alt-p");
    let scroll = |test: &mut Test, pane: usize, by: f32| {
        test.top(pane);
        test.window.update_in(test.cx, |this, window, cx| {
            let id = this.panes.panes()[pane].active().unwrap().id();
            this.view(id, window, cx).unwrap().update(cx, |view, cx| view.scroll_by(gpui::px(by), cx));
        });
        test.cx.run_until_parked();
    };
    let go = |test: &mut Test, line: usize| {
        test.window.update_in(test.cx, |this, window, cx| {
            let id = this.panes.panes()[0].active().unwrap().id();
            let view = this.view(id, window, cx).unwrap();
            view.update(cx, |view, cx| view.scroll_to_block(line - 1, gpui::px(0.), window, cx));
        });
        test.cx.run_until_parked();
    };
    assert_eq!((test.top(0), test.top(1)), (0., 0.));
    // The second heading is at line 203, and is the block 101 of the preview.
    go(&mut test, 203);
    assert_eq!(test.top(1).round(), 101.);
    go(&mut test, 304);
    assert!((150. ..153.).contains(&test.top(1)), "{}", test.top(1));
    // Not the other way round.
    scroll(&mut test, 1, -2000.);
    assert!(test.top(1) < 150.);
    assert_eq!(test.top(0), 303.);
    // Writing brings the preview back to where the source is.
    test.window.update_in(test.cx, |this, window, cx| {
        let id = this.panes.active().unwrap().id();
        let view = this.view(id, window, cx).unwrap();
        view.update(cx, |view, cx| view.go_to_line(306, window, cx));
    });
    test.write("x").wait(0.2);
    assert!((150. ..153.).contains(&test.top(1)), "{}", test.top(1));

    // On its own.
    test.click("follow-source");
    assert!(!test.settings_now().markdown_preview_scroll_sync);
    go(&mut test, 1);
    assert!(test.top(1) > 150.);
    test.click("follow-source");
    assert_eq!(test.top(1), 0.);
}

#[gpui::test]
fn a_document_that_cannot_be_saved_or_read_has_no_preview(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("mio ");
    test.put_from_outside("uno.md", "altro");
    test.keys("mod-alt-p").answer("Annulla");
    assert_eq!((test.kinds(), test.shown(0)), ([vec![Kind::Rich], vec![]], "mio uno".into()));
    test.put("due.md", "due");
    test.open("due.md");
    std::fs::remove_file(test.path("due.md")).unwrap();
    test.keys("mod-alt-p");
    assert_eq!((test.kinds()[0].len(), test.kinds()[1].len(), test.shown(0)), (2, 0, "due".into()));
    assert!(test.notices().iter().any(|text| text.contains("Impossibile aprire")), "{:?}", test.notices());
}

#[gpui::test]
fn nothing_typed_during_the_change_is_lost(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "");
    test.open("uno.md");
    let mut written = String::new();
    for round in 0..40 {
        let press = |test: &mut Test| test.window.update_in(test.cx, |this, window, cx| this.toggle_preview(window, cx));
        press(&mut test);
        for _ in 0..round % 10 {
            test.cx.executor().tick();
        }
        test.window.update_in(test.cx, |this, window, cx| {
            let id = this.panes.active().unwrap().id();
            let view = this.view(id, window, cx).unwrap();
            view.update(cx, |view, cx| {
                view.go_to_end(window, cx);
                view.run(window, cx, |tr| tr.insert_text("a").map(|()| true));
            });
        });
        // It is already changing: this does nothing.
        if test.window.read_with(test.cx, |this, _| this.switching) {
            press(&mut test);
        }
        test.cx.run_until_parked();
        written.push('a');
        assert_eq!(test.shown(0).trim_end(), written, "round {round}");
        assert_eq!(test.kinds()[1].len(), 1 - round % 2, "round {round}");
    }
    test.wait(3.);
    assert_eq!(test.on_disk("uno.md"), written);
}

#[gpui::test]
fn the_versions_of_a_source_are_its_text_as_it_is(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { backup_folder: String::new(), ..with_vault(&folder) }, cx);
    test.put("vault/uno.md", "Titolo\n======");
    test.open("vault/uno.md").keys("mod-alt-p").keys("mod-down").write("\n\n* a").wait(2.1).wait(60.1);
    test.write(&" b".repeat(200)).wait(2.1);
    // Asked from the preview, they are those of the source.
    test.window.update_in(test.cx, |this, window, cx| {
        this.focus_pane(1, window, cx);
        this.show_versions(window, cx);
    });
    test.click("version-restore-1").answer("Ripristina questa versione").wait(0.2);
    assert_eq!((test.shown(0), test.shown(1)), ("Titolo======* a".into(), "Titoloa".into()));
    assert_eq!((test.tabs(0), test.tabs(1)), (vec!["uno*".to_owned()], vec!["uno".to_owned()]));
}

#[gpui::test]
fn the_ways_of_writing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "Uno.\n\n«Ciao» disse. Poi uscì.");
    test.put("due.rs", "fn main() {}");
    test.open("due.rs").open("uno.md");
    let now = |test: &mut Test| {
        test.window.read_with(test.cx, |this, cx| {
            let view = this.shown_view(this.panes.active().unwrap().id(), cx).unwrap();
            let view = view.read(cx);
            (this.modes.mode, view.fade().map(|fade| format!("{:?}", fade.lit)), view.typewriter().is_some())
        })
    };
    assert_eq!(now(&mut test), (Mode::Normal, None, false));
    test.keys("mod-alt-f");
    assert_eq!(now(&mut test), (Mode::Focus, Some("Block".into()), false));
    // The typewriter goes with any of them; the others take the place of each other.
    test.keys("mod-alt-t").keys("mod-alt-d");
    assert_eq!(now(&mut test), (Mode::Dialogue, Some("Parts".into()), true));
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.focus_mode_scope = FocusScope::Sentence));
    test.keys("mod-alt-f");
    assert_eq!(now(&mut test), (Mode::Focus, Some("Around".into()), true));
    // Another tab is written the same way, but not a file of code.
    test.put("tre.md", "tre");
    test.open("tre.md");
    assert_eq!(now(&mut test).1.as_deref(), Some("Around"));
    test.open("due.rs");
    assert_eq!(now(&mut test), (Mode::Focus, None, false));
    test.open("uno.md").keys("mod-alt-f mod-alt-t");
    assert_eq!(now(&mut test), (Mode::Normal, None, false));

    // From the status bar, and then one goes on writing.
    test.click("mode");
    test.keys("down down enter").write("x").wait(2.1);
    assert_eq!(now(&mut test).0, Mode::Dialogue);
    assert!(test.on_disk("uno.md").starts_with("xUno"));
}

#[test]
fn the_keys_are_drawn_as_the_system_does() {
    let mac = cfg!(target_os = "macos");
    for (keys, on_mac, elsewhere) in [("Mod+O", "⌘O", "Ctrl+O"), ("Mod+Shift+O", "⇧⌘O", "Ctrl+Shift+O"), ("Mod+Alt+T", "⌥⌘T", "Ctrl+Alt+T")] {
        assert_eq!(crate::keys::shown(keys), if mac { on_mac } else { elsewhere });
    }
}

#[gpui::test]
fn only_the_page(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-alt-enter");
    let bars = |test: &mut Test| {
        (test.names("TabList").len(), test.names("Group").iter().filter(|name| *name == "Barra di stato").count())
    };
    let has_controls = |test: &mut Test| test.cx.debug_bounds("page-exit").is_some();
    // The controls with the way back are there for a while.
    assert_eq!((bars(&mut test), has_controls(&mut test)), ((0, 0), true));
    test.wait(3.1);
    assert_eq!((bars(&mut test), has_controls(&mut test)), ((0, 0), false));
    let size = test.cx.update(|window, _| window.viewport_size());
    let at = |y: f32| gpui::point(gpui::px(300.), if y < 0. { size.height + gpui::px(y) } else { gpui::px(y) });
    // They come back at the edges, and stay while the mouse is on them.
    for (y, shown) in [(30., (0, 0)), (10., (1, 0)), (35., (1, 0)), (60., (0, 0)), (-26., (0, 0)), (-5., (0, 1)), (-26., (0, 1)), (-60., (0, 0))] {
        test.cx.simulate_mouse_move(at(y), None, gpui::Modifiers::default());
        assert_eq!(bars(&mut test), shown, "{y}");
    }
    // The controls do the same in their corner. What they change is there at once, and then one goes on writing.
    let corner = gpui::point(size.width - gpui::px(100.), size.height - gpui::px(100.));
    test.cx.simulate_mouse_move(corner, None, gpui::Modifiers::default());
    assert!(has_controls(&mut test));
    let (text, width) = (test.settings_now().distraction_free_font_size, test.settings_now().distraction_free_width);
    test.click("page-text").keys("right").click("page-width").keys("home");
    let now = test.settings_now();
    assert_eq!((now.distraction_free_font_size, now.distraction_free_width), (26., 500.));
    test.cx.simulate_mouse_move(at(-60.), None, gpui::Modifiers::default());
    assert!(!has_controls(&mut test));
    test.cx.update(|_, cx| {
        crate::settings_panel::change(cx, |settings| (settings.distraction_free_font_size, settings.distraction_free_width) = (text, width));
    });
    test.keys("mod-alt-=").keys("mod-alt-shift--");
    let settings = test.settings_now();
    assert_eq!((settings.distraction_free_font_size, settings.distraction_free_width), (22., 680.));
    assert_eq!(test.notices(), ["680 px"]);
    // Escape closes what is open, and then it goes back.
    test.keys("mod-f").keys("escape");
    assert_eq!(bars(&mut test), (0, 0));
    test.keys("mod-k").keys("escape");
    assert_eq!(bars(&mut test), (0, 0));
    test.keys("escape");
    assert_eq!(bars(&mut test), (1, 1));
    test.write("x").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "xuno");
}

// The manuscript of a project.

impl Test<'_> {
    fn chapters(&mut self) -> Vec<String> {
        self.names("ListBoxOption")
    }

    /// Chooses in one of the menus of the panel.
    fn in_compile(&mut self, menu: &'static str, wanted: &str) -> &mut Self {
        self.click(menu);
        let labels = self.window.read_with(self.cx, |this, cx| this.compile.as_ref().unwrap().0.read(cx).menu(cx).unwrap());
        let at = labels.iter().position(|label| label.as_ref() == wanted).unwrap_or_else(|| panic!("{wanted} is not in {labels:?}"));
        self.keys("home");
        for _ in 0..at {
            self.keys("down");
        }
        self.press("enter")
    }
}

const CHAPTERS: [(&str, &str); 2] = [("Alba.md", "Due parole"), ("Notte.md", "Ciao {{nome}}, bene")];

#[gpui::test]
fn a_folder_becomes_a_project_and_its_chapters_one_file(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &CHAPTERS, cx);
    test.cx.dispatch_action(crate::menus::CompileProject);
    test.cx.run_until_parked();
    assert!(!folder.path().join("libro/lettera.json").exists(), "it asks before it writes");
    test.remedy();
    assert_eq!(test.notices(), ["Progetto \"libro\" creato"]);
    assert_eq!(test.chapters(), ["Alba, 2 parole", "Notte, 3 parole"]);
    // The order, with the keys and with the buttons; and where it went, for who does not see it.
    test.keys("alt-down");
    assert_eq!(test.chapters(), ["Notte, 3 parole", "Alba, 2 parole"]);
    assert!(test.names("Status").contains(&"Alba: posizione 2 di 2".into()), "{:?}", test.names("Status"));
    test.click("chapter-up-1").click("chapter-down-0");
    assert_eq!(test.chapters(), ["Notte, 3 parole", "Alba, 2 parole"]);
    assert_eq!(test.names("Button").iter().filter(|name| name.starts_with("Sposta")).count(), 4);
    test.in_compile("compile.separator", "Riga orizzontale").in_compile("compile.headingLevel", "H2");
    test.window.update_in(test.cx, |this, window, cx| {
        let field = this.compile.as_ref().unwrap().0.read(cx).new_focus(0, cx);
        window.focus(&field, cx);
    });
    test.write("no me!").keys("tab").write("Ada").keys("tab").press("enter");
    // Beside the project: inside, it would be one more chapter the next time.
    let (project, path) = (PathBuf::from(test.path("libro")), PathBuf::from(test.path("libro.md")));
    test.in_compile("compile-formats", "Markdown");
    test.cx.simulate_new_path_selection(|place| {
        assert_eq!(Some(place), project.parent());
        Some(path)
    });
    test.cx.run_until_parked();
    assert_eq!(test.on_disk("libro.md"), "## Notte\n\nCiao {{nome}}, bene\n\n---\n\n## Alba\n\nDue parole");
    test.in_compile("compile-formats", "HTML").save_panel("libro.html");
    assert!(test.on_disk("libro.html").contains("Ciao Ada, bene"));
    // Without chapters there is nothing to make.
    test.click("chapters-all");
    test.click("compile-export").click("compile-formats");
    assert!(!test.cx.did_prompt_for_new_path());
    assert!(test.window.read_with(test.cx, |this, cx| this.compile.as_ref().unwrap().0.read(cx).menu(cx).is_none()));
    test.click("chapter-1");
    // Asked again with the panel open, it does not forget it.
    test.cx.dispatch_action(crate::menus::CompileProject);
    test.keys("escape");
    assert!(test.window.read_with(test.cx, |this, _| this.compile.is_none()));
    // The next time it is all there, with what is only in the window.
    test.open("libro/Alba.md").write("Tre ");
    test.click("project");
    assert_eq!(test.chapters(), ["Notte, 3 parole", "Alba, 3 parole"]);
    let (chosen, style) = test.window.read_with(test.cx, |this, cx| {
        let project = this.compile.as_ref().unwrap().0.read(cx).project();
        (project.wanted().iter().map(|chapter| chapter.file.title.clone()).collect::<Vec<_>>(), project.style.clone())
    });
    assert_eq!((chosen, style.level, style.variables["nome"].as_str()), (vec!["Alba".into()], 2, "Ada"));
}

#[gpui::test]
fn a_chapter_that_is_gone_is_said_with_words(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &CHAPTERS, cx);
    test.click("project").keys("escape");
    std::fs::remove_file(folder.path().join("libro/Alba.md")).unwrap();
    test.open("libro/Notte.md");
    test.cx.dispatch_action(crate::menus::CompileProject);
    test.cx.run_until_parked();
    assert_eq!(test.chapters(), ["Alba, file mancante", "Notte, 3 parole"]);
}

#[gpui::test]
fn a_ruined_project_is_said_and_left_alone(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &CHAPTERS, cx);
    test.put("libro/lettera.json", "{ rovinato");
    test.cx.dispatch_action(crate::menus::CreateProject);
    test.cx.run_until_parked();
    assert_eq!(test.notices(), ["Il file lettera.json di questo progetto non si legge: è rimasto com'era"]);
    assert_eq!(test.on_disk("libro/lettera.json"), "{ rovinato");
}

#[gpui::test]
fn the_pages_of_a_manuscript_follow_what_is_chosen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &CHAPTERS, cx);
    test.cx.executor().allow_parking();
    let count = |test: &mut Test| test.window.read_with(test.cx, |this, cx| this.compile.as_ref().unwrap().0.read(cx).count_pages(cx));
    test.click("project");
    assert_eq!(count(&mut test), None);
    assert!(test.names("Status").contains(&"Impaginazione del volume in corso...".into()));
    test.wait(1.);
    assert_eq!(count(&mut test), Some(2));
    test.wait(0.1);
    assert_eq!(test.names("Image"), ["1 / 2"]);
    test.click("manuscript-pages").keys("end");
    assert!(test.names("Image").contains(&"2 / 2".into()));
    test.in_compile("compile.separator", "Riga orizzontale").wait(1.);
    assert_eq!(count(&mut test), Some(1));
    test.click("chapters-all").wait(1.);
    assert_eq!(count(&mut test), None);
    assert!(test.names("Status").contains(&"Nessun documento selezionato".into()));
}

#[gpui::test]
fn a_manuscript_can_be_made_in_a_small_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &CHAPTERS, cx);
    test.click("project");
    for (width, height) in [(1200., 700.), (480., 320.)] {
        test.cx.simulate_resize(gpui::size(gpui::px(width), gpui::px(height)));
        test.cx.run_until_parked();
        for name in ["compile-export", "compile-formats", "sheet-close", "chapter-0"] {
            let place = test.cx.debug_bounds(name).unwrap();
            assert!(place.top() >= gpui::px(0.) && place.bottom() <= gpui::px(height) && place.right() <= gpui::px(width), "{name} {place:?}");
        }
    }
}

#[gpui::test]
fn a_folder_inside_a_project_is_not_another_one(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let test = tree(&folder, &[("lettera.json", r#"{"title":"Tutto","tree":[]}"#), ("parte/uno.md", "uno")], cx);
    let inside = test.path("libro/parte");
    test.window.update_in(test.cx, |this, _, cx| this.open_folder(inside, cx));
    test.cx.run_until_parked();
    test.cx.dispatch_action(crate::menus::CreateProject);
    test.cx.run_until_parked();
    assert!(!folder.path().join("libro/parte/lettera.json").exists());
    assert_eq!(test.window.read_with(test.cx, |this, cx| this.compile.as_ref().unwrap().0.read(cx).project().title.clone()), "Tutto");
}

// The synonyms and the language.

impl Test<'_> {
    /// The synonyms on the screen, and which one the keys are at.
    fn synonyms(&mut self) -> Option<(Vec<String>, usize)> {
        self.cx.run_until_parked();
        self.window.read_with(self.cx, |this, cx| {
            let panel = this.synonyms.as_ref()?.0.read(cx);
            Some((panel.words(), panel.selected()))
        })
    }

    fn language(&mut self) -> &'static str {
        self.cx.update(|_, cx| cx.global::<Environment>().settings.spellcheck_language.as_str())
    }
}

fn italian() -> Settings {
    Settings { spellcheck_language: lettera_config::settings::SpellcheckLanguage::It, ..settings() }
}

#[gpui::test]
fn a_synonym_takes_the_place_of_the_word(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, italian(), cx);
    test.put("uno.md", "**Cantavamo** forte");
    test.open("uno.md").keys("mod-shift-t");
    let (words, at) = test.synonyms().unwrap();
    assert!(words.len() > 2 && at == 0, "{words:?}");
    assert!(words.iter().all(|word| word.starts_with(char::is_uppercase)), "{words:?}");
    assert!(words.contains(&"Canticchiavamo".to_owned()), "{words:?}");
    assert!(test.names("Status").iter().any(|said| said.contains(&words.len().to_string())), "{:?}", test.names("Status"));
    test.keys("down down up");
    assert_eq!(test.synonyms().unwrap().1, 1);
    test.keys("enter").wait(2.1);
    assert_eq!(test.synonyms(), None);
    assert_eq!(test.on_disk("uno.md"), format!("**{}** forte", words[1]));
    assert!(test.names("Status").iter().any(|said| said.starts_with("«Cantavamo» sostituito")), "{:?}", test.names("Status"));
    // It is undone alone, and the keys are in the text again.
    test.write("!").keys("mod-z").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), format!("**{}** forte", words[1]));
    test.keys("mod-z").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "**Cantavamo** forte");
}

#[gpui::test]
fn the_keys_jump_between_the_meanings(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, italian(), cx);
    test.put("uno.md", "calcio");
    test.open("uno.md").keys("mod-shift-t").keys("pagedown");
    let (words, second) = test.synonyms().unwrap();
    assert!(second > 0, "{words:?}");
    test.keys("pagedown pageup");
    assert_eq!(test.synonyms().unwrap().1, second);
    test.keys("pageup");
    assert_eq!(test.synonyms().unwrap().1, 0);
    test.keys("end");
    assert_eq!(test.synonyms().unwrap().1, words.len() - 1);
    test.keys("pagedown down");
    assert_eq!(test.synonyms().unwrap().1, words.len() - 1);
    test.keys("home escape").write("x").wait(2.1);
    assert_eq!((test.synonyms(), test.on_disk("uno.md")), (None, "xcalcio".into()));
}

#[gpui::test]
fn a_language_without_synonyms_is_said_and_another_is_chosen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let french = lettera_config::settings::SpellcheckLanguage::Fr;
    let mut test = start(&folder, Settings { spellcheck_language: french, ..settings() }, cx);
    test.put("uno.md", "house");
    test.put("due.md", "zzyzx");
    test.open("uno.md").keys("mod-shift-t");
    assert_eq!(test.synonyms(), Some((vec![], 0)));
    assert!(test.names("Status").iter().any(|said| said.contains("sembra in francese")), "{:?}", test.names("Status"));
    // The language of now, for a word that both could have.
    test.click("synonyms-language-1");
    assert!(test.synonyms().unwrap().0.contains(&"home".to_owned()), "{:?}", test.synonyms());
    test.keys("escape").open("due.md").keys("mod-shift-t").click("synonyms-language-0");
    assert!(test.names("Status").iter().any(|said| said.starts_with("Nessun sinonimo per «zzyzx»")), "{:?}", test.names("Status"));
}

#[gpui::test]
fn the_synonyms_go_when_the_user_goes_elsewhere(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, italian(), cx);
    test.put("uno.md", "calcio");
    test.put("due.md", "");
    test.put("codice.rs", "calcio");
    test.open("uno.md").keys("mod-shift-t").click("tab-0-0");
    assert_eq!(test.synonyms(), None);
    test.keys("mod-shift-t mod-k");
    assert!(test.synonyms().is_none() && test.found().is_some());
    test.keys("escape mod-shift-t").open("due.md");
    assert_eq!(test.synonyms(), None);
    // Nothing to look up, and nothing at all in a file of code.
    test.keys("mod-shift-t");
    assert_eq!((test.synonyms(), test.notices().len()), (None, 1));
    test.wait(10.).open("codice.rs").keys("mod-shift-t");
    assert_eq!((test.synonyms(), test.notices().len()), (None, 0));
}

#[gpui::test]
fn the_language_follows_the_text(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", &"Era una notte buia e tempestosa, e la pioggia cadeva a torrenti sulla città. ".repeat(3));
    test.put("due.md", &"It was a dark and stormy night, and the rain fell in torrents on the city. ".repeat(3));
    assert_eq!(test.language(), "en");
    assert_eq!(test.open("uno.md").wait(1.).language(), "it");
    assert_eq!(test.open("due.md").wait(1.).language(), "en");
    // Who chooses one keeps it for a while, and who wants none has none.
    test.click("language").click("menu-3");
    assert_eq!(test.language(), "fr");
    assert_eq!(test.open("uno.md").wait(1.).language(), "fr");
    test.cx.update(|_, cx| cx.global_mut::<Environment>().language_chosen = None);
    assert_eq!(test.open("due.md").wait(1.).language(), "en");
    test.click("language").click("menu-0");
    test.cx.update(|_, cx| cx.global_mut::<Environment>().language_chosen = None);
    assert_eq!(test.open("uno.md").wait(1.).language(), "disabled");
}

#[gpui::test]
fn a_markdown_escaped_by_mistake_has_a_good_copy(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let bad = r"\#\# Introduzione Testo con \*\*grassetto\*\*. \#\# Dati \| a \| b \| \| --- \| --- \| \| 1 \| 2 \|";
    test.put("chat.md", bad);
    test.put("chat_clean.md", "mia");
    test.put("buona.md", r"Vedi \[1\], \[2\], \[3\] e \[4\].");
    test.open("buona.md");
    assert!(test.notices().is_empty());
    test.open("chat.md").remedy();
    assert_eq!(test.tabs(0), ["buona", "chat", "chat_clean 2"]);
    assert!(test.on_disk("chat_clean 2.md").starts_with("## Introduzione Testo con **grassetto**.\n\n## Dati\n\n| a | b |\n"));
    assert_eq!((test.on_disk("chat.md"), test.on_disk("chat_clean.md")), (bad.to_owned(), "mia".into()));
}

#[gpui::test]
fn after_escape_tab_goes_out_of_the_document(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    let writing = |test: &mut Test| {
        let view = test.window.read_with(test.cx, |this, cx| this.shown_view(this.panes.active().unwrap().id(), cx).unwrap());
        test.cx.update(|window, cx| gpui::Focusable::focus_handle(&view, cx).is_focused(window))
    };
    test.open("uno.md").keys("tab escape x tab").wait(2.1);
    assert_eq!((test.on_disk("uno.md"), writing(&mut test)), ("&#9;x\tuno".into(), true));
    test.keys("escape tab");
    assert!(!writing(&mut test));
    test.open("uno.md").keys("escape shift-tab").wait(2.1);
    assert_eq!((test.on_disk("uno.md"), writing(&mut test)), ("&#9;x\tuno".into(), false));
}

#[gpui::test]
fn each_file_opens_as_what_it_is(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir_all(folder.path().join("libro/parte")).unwrap();
    test.put("libro/lettera.json", r#"{"binderVersion": "1", "title": "Libro", "tree": []}"#);
    let kinds = [
        ("uno.md", Kind::Rich),
        ("uno.txt", Kind::Code),
        ("uno.py", Kind::Code),
        ("uno.html", Kind::Code),
        ("libro/uno.txt", Kind::Rich),
        ("libro/parte/due.txt", Kind::Rich),
        ("libro/uno.py", Kind::Code),
    ];
    for (name, kind) in kinds {
        test.put(name, "<p>*uno*</p>");
        test.open(name);
        test.window.read_with(test.cx, |this, _| assert_eq!(this.panes.active().unwrap().kind, kind, "{name}"));
    }
    // A chapter is written as one, and a file of code as it is.
    test.write("x").open("libro/parte/due.txt").keys("mod-a").write("**due** ").wait(2.1);
    assert_eq!((test.on_disk("libro/uno.py"), test.on_disk("libro/parte/due.txt")), ("x<p>*uno*</p>".into(), "**due**".into()));
}

#[gpui::test]
fn a_file_asked_for_twice_opens_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let path = test.put("uno.md", "---\ntitolo: Uno\n---\n\nuno");
    test.window.update_in(test.cx, |this, window, cx| {
        this.open(&path, None, window, cx).detach();
        this.open(&path, None, window, cx).detach();
    });
    test.cx.run_until_parked();
    assert_eq!(test.tabs(0), ["uno"]);
    // Its head goes away if it is not in the file any more.
    test.cx.deactivate_window();
    test.put_from_outside("uno.md", "due");
    test.cx.update(|window, _| window.activate_window());
    test.cx.run_until_parked();
    test.write("e ").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "e due");
}

#[gpui::test]
fn every_file_that_cannot_be_written_is_said(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { auto_save_interval: 0., ..settings() }, cx);
    let lock = |path: &str, locked: bool| {
        let mut permissions = std::fs::metadata(path).unwrap().permissions();
        permissions.set_readonly(locked);
        std::fs::set_permissions(path, permissions).unwrap();
    };
    for name in ["uno.md", "due.rs", "tre.md", "chiuso.md"] {
        let path = test.put(name, "a");
        lock(&path, name != "tre.md");
    }
    test.open("uno.md").write("1").open("due.rs").write("2").open("tre.md").write("3");
    assert!(!test.close_window());
    test.answer("Salva e chiudi");
    assert!(test.is_open());
    let said = test.notices();
    assert!(said.len() == 2 && ["uno.md", "due.rs"].iter().all(|name| said.iter().any(|text| text.contains(name))), "{said:?}");
    assert_eq!((test.on_disk("tre.md"), test.tabs(0)), ("3a".into(), vec!["uno*".to_owned(), "due*".into(), "tre".into()]));
    // The same with another name.
    test.wait(10.).keys("mod-shift-s").save_panel("chiuso.md");
    assert!(test.notices().iter().any(|text| text.contains("chiuso.md")), "{:?}", test.notices());
    assert_eq!((test.on_disk("chiuso.md"), test.tabs(0)[2].as_str()), ("a".into(), "tre"));
    for name in ["uno.md", "due.rs", "chiuso.md"] {
        lock(&test.path(name), false);
    }
}

#[gpui::test]
fn the_palette_tells_which_command_is_chosen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-k");
    let found = test.found().unwrap();
    test.keys("down down");
    assert!(test.names("Status").contains(&found[2]), "{:?}", test.names("Status"));
}

#[gpui::test]
fn the_palette_is_read_out_loud_and_has_the_preview_where_it_can_be(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.rs", "due");
    test.open("due.rs").keys("mod-k").write("anteprima");
    assert_eq!(test.found(), Some(vec![]));
    test.keys("escape").open("uno.md").keys("mod-k").write("anteprima");
    let found = test.found().unwrap();
    assert_eq!(found.len(), 1);
    // Not over the letter that a screen reader is saying.
    assert!(!test.names("Status").iter().any(|said| said.contains("risultat")), "{:?}", test.names("Status"));
    test.wait(1.);
    assert!(test.names("Dialog").contains(&"Palette dei comandi".to_owned()), "{:?}", test.names("Dialog"));
    assert_eq!((test.names("ListBoxOption"), test.names("Status").contains(&"1 risultato. Anteprima Markdown".to_owned())), (found, true), "{:?}", test.names("Status"));
    test.keys("enter").keys("mod-k").write("scorrimento");
    assert_eq!(test.found().unwrap().len(), 1);
    let follows = |test: &mut Test| test.cx.update(|_, cx| cx.global::<Environment>().settings.markdown_preview_scroll_sync);
    let before = follows(&mut test);
    test.keys("enter");
    assert_eq!(follows(&mut test), !before);
}

// The sounds.

const OGG: &[u8] = include_bytes!("../../../src-tauri/src/commands/testdata/ambient-test.ogg");

impl Test<'_> {
    /// How loud the next tenth of a second is.
    fn loudness(&mut self) -> f32 {
        self.cx.update(|_, cx| cx.global::<Sounds>().render(4800).iter().flatten().fold(0f32, |peak, sample| peak.max(sample.abs())))
    }

    /// A network that has a short recording in the place of each one, while it is there.
    fn network(&mut self) -> Arc<AtomicBool> {
        let there = Arc::new(AtomicBool::new(true));
        let is_there = there.clone();
        let source = Source {
            fetch: Arc::new(move |_, progress| {
                progress(1);
                if is_there.load(Ordering::Relaxed) { Ok(OGG.to_vec()) } else { Err("no network".into()) }
            }),
            is: |_, bytes| bytes == OGG,
            decode: |_, bytes| files::ogg(bytes, 11025),
        };
        let folder = self.folder.path().join("recordings");
        self.cx.update(|_, cx| sound::install(false, folder, source, cx));
        self.cx.run_until_parked();
        there
    }

    fn mix(&mut self) -> Settings {
        self.cx.update(|_, cx| cx.global::<Environment>().settings.clone())
    }

    fn status(&mut self, channel: Channel) -> Status {
        self.cx.update(|_, cx| cx.global::<Sounds>().status(channel))
    }

    fn has_mixer(&mut self) -> bool {
        self.window.read_with(self.cx, |this, _| this.mixer.is_some())
    }
}

#[gpui::test]
fn the_keyboard_clicks_at_each_key(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { typing_sound: TypingSound::CherryMx, ..settings() }, cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    assert_eq!(test.loudness(), 0., "opening is not writing");
    let hush = |test: &mut Test| while test.loudness() > 0. {};
    for key in ["a", "è", "backspace", "enter", "cmd-b"] {
        test.keys(key);
        assert!(test.loudness() > 0., "{key}");
        hush(&mut test);
        // The system repeats a key that is held.
        test.keys(key);
        assert_eq!(test.loudness(), 0., "{key}");
        let mut keystroke = gpui::Keystroke::parse(key).unwrap();
        keystroke.modifiers = Default::default();
        test.cx.simulate_event(gpui::KeyUpEvent { keystroke });
        assert!(test.loudness() > 0., "{key} comes up");
        hush(&mut test);
    }
    let shift = |down: bool| gpui::ModifiersChangedEvent { modifiers: gpui::Modifiers { shift: down, ..Default::default() }, ..Default::default() };
    test.cx.simulate_event(shift(true));
    assert!(test.loudness() > 0.);
    hush(&mut test);
    test.cx.simulate_event(shift(false));
    assert!(test.loudness() > 0.);
    // The capitals, locked and then not.
    for on in [true, false] {
        hush(&mut test);
        test.cx.simulate_event(gpui::ModifiersChangedEvent { capslock: gpui::Capslock { on }, ..Default::default() });
        assert!(test.loudness() > 0.);
    }
    // A key that is down when another window comes in front.
    test.keys("x").cx.deactivate_window();
    test.cx.update(|window, _| window.activate_window());
    test.cx.run_until_parked();
    hush(&mut test);
    test.keys("x");
    assert!(test.loudness() > 0.);
}

#[gpui::test]
fn who_chooses_a_keyboard_hears_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").write("a");
    assert_eq!(test.loudness(), 0.);
    test.keys("mod-,").click("settings.tabs.sounds").click("settings.experience.typingSound-2");
    assert!(test.loudness() > 0.);
    while test.loudness() > 0. {}
    test.keys("tab left");
    assert!(test.loudness() > 0.);
    let now = test.mix();
    assert_eq!((now.typing_sound, now.typing_volume), (TypingSound::CherryMxBrown, 0.45));
    while test.loudness() > 0. {}
    test.click("settings.experience.typingSound-0").keys("escape").write("a");
    assert_eq!(test.loudness(), 0.);
}

#[gpui::test]
fn a_sound_is_downloaded_and_then_plays(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(1600.)));
    test.open("uno.md");
    let network = test.network();
    network.store(false, Ordering::Relaxed);
    test.click("sounds");
    assert!(test.names("Dialog").contains(&"Suoni ambientali".to_owned()));
    let switches = test.names("Switch");
    assert_eq!(switches.len(), 7);
    assert!(switches.contains(&"Pioggia, da scaricare (0,8 MB)".to_owned()) && switches.contains(&"Rumore".to_owned()), "{switches:?}");
    // It does not come: nothing changes, and one can try again.
    test.click("mixer-rain");
    assert!(test.names("Alert").contains(&"Pioggia: Download non riuscito".to_owned()), "{:?}", test.names("Alert"));
    assert!(!test.mix().ambient_mix[Channel::Rain].on);
    network.store(true, Ordering::Relaxed);
    test.click("mixer-rain-again");
    assert_eq!((test.status(Channel::Rain), test.names("Alert").len()), (Status::Playing, 0));
    let now = test.mix();
    assert!(now.ambient_playing && now.ambient_mix[Channel::Rain].on);
    assert!(test.loudness() > 0.);
    assert!(test.names("Button").contains(&"Suoni ambientali, 1 suono attivo".to_owned()), "{:?}", test.names("Button"));
    // Another take of it, and a noise, that has nothing to download.
    test.click("mixer-rain-take-1").turn_the_wheel("mixer-rain", -5000.).click("mixer-noise").click("mixer-noise-volume").keys("right");
    let mix = test.mix().ambient_mix;
    assert_eq!((mix[Channel::Rain].variant.id(), mix[Channel::Noise].volume), ("rain-courtyard", 0.55));
    assert_eq!((test.status(Channel::Rain), test.status(Channel::Noise)), (Status::Playing, Status::Playing));
    // Off: it fades away.
    test.turn_the_wheel("mixer-noise", 5000.).click("mixer-play");
    for _ in 0..10 {
        test.loudness();
    }
    assert_eq!(test.loudness(), 0.);
    // The next time what was downloaded is there without a network.
    network.store(false, Ordering::Relaxed);
    test.click("mixer-play");
    assert_eq!(test.status(Channel::Rain), Status::Playing);
}

#[gpui::test]
fn a_sound_that_was_already_on_is_tried_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    let network = test.network();
    network.store(false, Ordering::Relaxed);
    // As when the app starts with the sounds of the last time, and they are not here any more.
    test.cx.update(|_, cx| {
        crate::settings_panel::change(cx, |settings| {
            settings.ambient_mix[Channel::Rain].on = true;
            settings.ambient_playing = true;
        });
    });
    test.cx.run_until_parked();
    assert_eq!(test.status(Channel::Rain), Status::Failed);
    network.store(true, Ordering::Relaxed);
    test.click("sounds").click("mixer-rain-again");
    assert_eq!(test.status(Channel::Rain), Status::Playing);
    // The two panels of the status bar are in the same place.
    test.click("pomodoro");
    assert!(!test.has_mixer());
    test.click("sounds");
    assert!(test.has_mixer() && !test.names("Dialog").contains(&"Timer Pomodoro".to_owned()), "{:?}", test.names("Dialog"));
}

#[gpui::test]
fn a_take_that_does_not_come_leaves_the_one_of_before(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    let network = test.network();
    test.click("sounds").click("mixer-rain");
    network.store(false, Ordering::Relaxed);
    test.click("mixer-rain-take-1");
    assert!(test.names("Alert").contains(&"Pioggia: Download non riuscito".to_owned()));
    assert_eq!((test.mix().ambient_mix[Channel::Rain].variant.id(), test.status(Channel::Rain)), ("rain-countryside", Status::Playing));
    // Back to it: there is nothing wrong any more.
    test.click("mixer-rain-take-0");
    assert!(test.names("Alert").is_empty(), "{:?}", test.names("Alert"));
    // Second thoughts while it is on its way: it comes, but it is not wanted any more.
    network.store(true, Ordering::Relaxed);
    test.cx.update(|_, cx| {
        crate::mixer::choose(Variant::RainCourtyard, cx);
        crate::mixer::choose(Variant::RainCountryside, cx);
    });
    test.cx.run_until_parked();
    assert_eq!(test.mix().ambient_mix[Channel::Rain].variant, Variant::RainCountryside);
    assert!(folder.path().join("recordings/rain-courtyard.ogg").exists());
}

#[gpui::test]
fn the_panel_of_the_sounds_closes_as_the_others(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").click("sounds");
    assert!(test.has_mixer());
    // The keys go around in it.
    test.keys(&"tab ".repeat(40)).keys("escape");
    assert!(!test.has_mixer());
    test.write("1 ").click("sounds").click("sounds");
    assert!(!test.has_mixer());
    test.write("2 ").click("sounds");
    test.cx.simulate_click(gpui::point(gpui::px(500.), gpui::px(200.)), Default::default());
    assert!(!test.has_mixer());
    assert_eq!(test.shown(0), "1 2 uno");
    test.keys("mod-k").write("mixer").keys("enter");
    assert!(test.has_mixer());
}

#[gpui::test]
fn a_mix_is_saved_with_a_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut with_noise = settings();
    with_noise.ambient_mix[Channel::Noise].on = true;
    let mut test = start(&folder, with_noise, cx);
    let names = |test: &mut Test| test.mix().ambient_mixes.iter().map(|mix| mix.name.lossy().into_owned()).collect::<Vec<_>>();
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-,").click("settings.tabs.sounds").click("mixes").click("menu-0").keys("enter");
    assert_eq!(names(&mut test), ["Mix 1"]);
    let change = |test: &mut Test, change: fn(&mut Settings)| {
        test.cx.update(|_, cx| crate::settings_panel::change(cx, change));
        test.cx.run_until_parked();
    };
    change(&mut test, |settings| settings.ambient_mix[Channel::Noise].volume = 0.8);
    test.click("mixes").click("menu-1").write("mix 1").keys("enter");
    assert!(test.names("Dialog").contains(&"Salva il mix".to_owned()));
    assert!(test.names("Alert").contains(&"Esiste già un mix con questo nome.".to_owned()));
    // Escape is for the name, and not for the settings.
    test.keys("escape");
    assert!(test.has_settings());
    test.click("mixes").click("menu-1").write("Forte").keys("enter");
    // The saved ones are at the end of the page.
    test.turn_the_wheel("mixes", -5000.).click("mix-0");
    assert_eq!((names(&mut test), test.mix().ambient_mix[Channel::Noise].volume), (vec!["Mix 1".to_owned(), "Forte".into()], 0.5));
    // F2 is for what has the keys, and not for the tab.
    test.keys("f2").write("Piano").keys("enter").click("mix-rename-1").write("Altro").keys("escape").click("mix-delete-0");
    assert_eq!(names(&mut test), ["Forte"]);
    test.click("mix-undo");
    assert_eq!(names(&mut test), ["Piano", "Forte"]);
    assert_eq!(Environment::load(folder.path().join("config")).settings.ambient_mixes.len(), 2);
    change(&mut test, |settings| settings.ambient_mix[Channel::Noise].on = false);
    test.turn_the_wheel("mix-0", 5000.).click("mixes").click("menu-2").press("up enter").keys("escape");
    assert_eq!(names(&mut test).len(), 2, "there is nothing to save");
    assert!(test.has_settings(), "the menu closed, and not the settings");
    test.click("mixes").click("menu-1");
    assert_eq!(test.mix().ambient_mix[Channel::Noise].volume, 0.8);
}

// The Pomodoro.

impl Test<'_> {
    /// As if these minutes had gone by.
    fn after(&mut self, minutes: i64) {
        let now = crate::time::now_ms() + minutes * 60_000;
        let cx: &mut TestAppContext = self.cx;
        cx.update(|cx| crate::pomodoro::tick(now, cx));
        cx.run_until_parked();
    }

    /// The button of the status bar, as a screen reader has it.
    fn timer(&mut self) -> String {
        self.names("Button").into_iter().find(|name| name.starts_with("Pomodoro")).unwrap()
    }
}

#[gpui::test]
fn the_pomodoro_goes_from_the_session_to_the_break(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { pomodoro_sessions_until_long_break: 2., ..settings() }, cx);
    test.put("uno.md", "uno");
    test.put("due.rs", "fn main() {}");
    test.cx.update(|_, cx| cx.set_app_identity("com.lettera.test", "Lettera"));
    test.open("uno.md");
    assert_eq!(test.timer(), "Pomodoro");
    test.click("pomodoro").click("pomodoro-first");
    assert_eq!(test.timer(), "Pomodoro, Sessione 1/2, 25:00");
    // It is of the app, and not of a document.
    test.open("due.rs");
    assert_eq!(test.timer(), "Pomodoro, Sessione 1/2, 25:00");
    test.open("uno.md").after(26);
    assert_eq!(test.timer(), "Pomodoro, Pausa breve, 05:00");
    // The next one begins when the clock is looked at, 26 minutes from now.
    test.after(32);
    assert_eq!(test.timer(), "Pomodoro, Sessione 2/2, 25:00");
    test.after(58);
    assert_eq!(test.timer(), "Pomodoro, Pausa lunga, 15:00");
    let said: Vec<_> = test.cx.shown_system_notifications().iter().map(|shown| shown.body.to_string()).collect();
    assert_eq!(said, ["Sessione finita: pausa breve.", "Pausa finita: si torna a scrivere.", "Sessione finita: pausa lunga."]);
    // What is finished is in the statistics, with its document.
    let stats: serde_json::Value = serde_json::from_slice(&std::fs::read(folder.path().join("config/writing-stats.json")).unwrap()).unwrap();
    assert_eq!(stats["daily"][0]["pomodorosCompleted"].as_f64(), Some(2.), "{stats}");
    assert!(stats["daily"][0]["filesWorkedOn"].to_string().contains("uno.md"), "{stats}");
}

#[gpui::test]
fn the_pomodoro_is_paused_and_stopped_from_its_panel(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-k").write("pomodoro").keys("enter");
    assert!(test.names("Dialog").contains(&"Timer Pomodoro".to_owned()));
    // The first button has the keys, and keeps them while it changes.
    test.press("space").press("space");
    assert_eq!(test.timer(), "Pomodoro, In pausa, 25:00");
    test.after(40);
    assert_eq!(test.timer(), "Pomodoro, In pausa, 25:00");
    test.press("space").click("pomodoro-stop");
    assert_eq!(test.timer(), "Pomodoro");
    test.after(40);
    assert_eq!((test.timer(), test.cx.shown_system_notifications().len()), ("Pomodoro".into(), 0));
    // The numbers are those of the settings.
    test.click("settings.pomodoro.workDuration+").click("settings.pomodoro.sessionsUntilLongBreak−");
    let now = test.mix();
    assert_eq!((now.pomodoro_work_duration, now.pomodoro_sessions_until_long_break), (26., 3.));
    test.click("pomodoro-first");
    assert_eq!(test.timer(), "Pomodoro, Sessione 1/3, 26:00");
    test.keys("escape").write("1 ");
    assert_eq!(test.shown(0), "1 uno");
    assert!(!test.names("Dialog").contains(&"Timer Pomodoro".to_owned()));
}

// The snippets.

#[gpui::test]
fn a_snippet_is_made_in_the_settings_and_written_in_the_document(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-,").click("settings.tabs.snippets").click("snippet-add");
    // The fields are one after the other, and the last one has lines.
    test.write(";s").keys("tab").write("Saluti").keys("tab").write("Cordiali **saluti**").keys("enter enter").write("Ada").keys("tab");
    test.click("snippet-save");
    let saved = std::fs::read_to_string(folder.path().join("config/snippets.json")).unwrap();
    assert!(saved.contains(r#""content": "Cordiali **saluti**\n\nAda""#), "{saved}");
    assert!(test.names("Button").contains(&"Modifica Saluti".to_owned()), "{:?}", test.names("Button"));
    // The document that is open has it at once.
    test.keys("escape");
    assert!(!test.has_settings());
    test.write(";s").keys("tab").write(" ").keys("mod-s");
    assert_eq!(std::fs::read_to_string(folder.path().join("uno.md")).unwrap().trim_end(), "Cordiali **saluti**\n\nAda uno");
    // And who starts the app again has it too.
    let again = Environment::load(folder.path().join("config")).snippets;
    assert_eq!((again.len(), again[0].trigger.as_str(), again[0].label.as_deref()), (1, ";s", Some("Saluti")));
}

#[gpui::test]
fn a_snippet_is_found_again_after_another_window_changed_the_others(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("config")).unwrap();
    let file = folder.path().join("config/snippets.json");
    std::fs::write(&file, r#"[{"trigger":";a","content":"alfa"},{"trigger":";b","content":"beta"},{"trigger":";c","content":"gamma"}]"#).unwrap();
    let mut test = start(&folder, settings(), cx);
    let snippets = Environment::load(folder.path().join("config")).snippets;
    test.cx.update(|_, cx| cx.global_mut::<Environment>().snippets = snippets);
    test.keys("mod-,").click("settings.tabs.snippets").click("snippet-edit-1").write(";x");
    test.cx.update(|_, cx| drop(cx.global_mut::<Environment>().snippets.remove(0)));
    test.keys("enter");
    let now = test.cx.update(|_, cx| cx.global::<Environment>().snippets.iter().map(|s| (s.trigger.clone(), s.content.clone())).collect::<Vec<_>>());
    assert_eq!(now, [(";x".to_owned(), "beta".to_owned()), (";c".into(), "gamma".into())]);
}

#[gpui::test]
fn a_snippet_is_changed_and_deleted(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("config")).unwrap();
    let file = folder.path().join("config/snippets.json");
    // The second one has something that this version does not know, and no name.
    std::fs::write(&file, r#"[{"id":"a","trigger":";a","content":"alfa","label":"Alfa"},{"trigger":";b","content":"beta","x":1}]"#).unwrap();
    let mut test = start(&folder, settings(), cx);
    let snippets = Environment::load(folder.path().join("config")).snippets;
    test.cx.update(|_, cx| cx.global_mut::<Environment>().snippets = snippets);
    test.keys("mod-,").click("settings.tabs.snippets").click("snippet-edit-1").write(";a").click("snippet-save");
    assert!(test.names("Alert").contains(&"Questa attivazione è già in uso.".to_owned()), "{:?} {}", test.names("Alert"), std::fs::read_to_string(&file).unwrap());
    test.write("due parole").click("snippet-save");
    assert!(test.names("Alert").contains(&"L'attivazione deve avere 1-20 caratteri senza spazi.".to_owned()), "{:?}", test.names("Alert"));
    // Escape is for what is being written, and not for the settings.
    test.keys("escape");
    assert!(test.has_settings());
    test.click("snippet-edit-1").write(";c").keys("enter");
    let read = || std::fs::read_to_string(&file).unwrap().split_whitespace().collect::<String>();
    assert!(read().contains(r#"{"trigger":";c","content":"beta","label":";c","x":1}"#), "{}", read());
    test.click("snippet-delete-0");
    assert!(!read().contains("alfa") && read().contains("beta"), "{}", read());
}

#[gpui::test]
fn what_has_the_keys_is_in_sight(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-,");
    test.cx.simulate_resize(gpui::size(gpui::px(1000.), gpui::px(480.)));
    test.click("settings.tabs.sounds");
    let height = test.cx.update(|window, _| window.viewport_size().height);
    assert!(test.cx.debug_bounds("mixer-noise").unwrap().top() > height, "it is below");
    // The switch of the last channel, with its key.
    for _ in 0..60 {
        test.press("tab");
        let tree: serde_json::Value = serde_json::from_str(&test.spoken()).unwrap();
        let focus = tree["gpui_focus"].to_string();
        if tree["nodes"][focus.trim_matches('"')]["aria"]["label"] == "Rumore" {
            let switch = test.cx.debug_bounds("mixer-noise").unwrap();
            assert!(switch.top() > gpui::px(0.) && switch.bottom() < height, "{switch:?}");
            return;
        }
    }
    panic!("the keys do not arrive there: {}", &test.spoken()[..400]);
}

#[gpui::test]
fn a_translation_of_the_community_is_a_language_as_the_others(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let vault = folder.path().join("vault");
    std::fs::create_dir_all(vault.join(".lettera/locales")).unwrap();
    std::fs::write(vault.join(".lettera/locales/de.json"), r#"{"settings.title":"Einstellungen"}"#).unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-,").click("settings.tabs.language");
    assert!(!test.names("Button").contains(&"Deutsch".to_owned()));
    // The vault that has it is chosen, and then the language.
    let vault = vault.to_string_lossy().into_owned();
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.vault_folder = vault));
    test.cx.run_until_parked();
    test.click("settings.language.community-0");
    assert_eq!(test.mix().language, "de");
    // What it does not say is in English.
    let settings = test.names("Main");
    assert!(settings.contains(&"Einstellungen".to_owned()), "{settings:?}");
    assert!(test.names("Tab").contains(&"General".to_owned()));
}

#[gpui::test]
fn a_file_with_some_words_changes_only_those(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("config/locales")).unwrap();
    std::fs::write(folder.path().join("config/locales/it.json"), r#"{"settings.title":"Preferenze"}"#).unwrap();
    let mut test = start(&folder, settings(), cx);
    test.cx.update(|_, cx| cx.global_mut::<Environment>().find_languages());
    test.keys("mod-,").click("settings.tabs.language");
    assert!(test.names("Main").contains(&"Preferenze".to_owned()));
    assert!(test.names("Tab").contains(&"Generali".to_owned()), "{:?}", test.names("Tab"));
    assert!(test.cx.debug_bounds("settings.language.community-0").is_none(), "it is not another language");
    // The settings cover the document: its link is not for now.
    test.keys("mod-shift-k shift-f10");
    assert_eq!((test.names("Toolbar").len(), test.names("MenuItem").len()), (0, 0));
}

#[gpui::test]
fn the_app_says_what_it_is_and_whom_it_owes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-,").click("settings.tabs.about");
    let version = crate::settings_rows::version();
    assert!(version.starts_with("0.") && version != env!("CARGO_PKG_VERSION"), "{version}");
    assert_eq!(test.names("Link"), ["Download e versioni", "Guida all'installazione", "Codice sorgente"]);
    test.click("about.links.source");
    assert_eq!(test.cx.opened_url().as_deref(), Some("https://github.com/ManoloZocco/Lettera"));
    // The search finds them.
    test.click("settings-search").write("wikizionario");
    assert_eq!(test.rows().len(), 1);
}

impl Test<'_> {
    /// Where the bar for the selected text is, if it is there.
    fn bar(&mut self) -> Option<gpui::Bounds<gpui::Pixels>> {
        self.cx.run_until_parked();
        // What was drawn in the frames before is not there any more.
        self.names("Toolbar").contains(&"Formattazione del testo selezionato".to_owned()).then(|| self.cx.debug_bounds("format-bar").unwrap())
    }

    /// The buttons of the bar that are on.
    fn on(&mut self) -> Vec<String> {
        let tree: serde_json::Value = serde_json::from_str(&self.spoken()).unwrap();
        let nodes = tree["nodes"].as_object().unwrap().values().map(|node| &node["aria"]);
        let mut on: Vec<_> =
            nodes.filter(|node| node["role"] == "Button" && node["toggled"] == "True").map(|node| node["label"].as_str().unwrap().to_owned()).collect();
        on.sort();
        on
    }
}

#[gpui::test]
fn the_selected_text_has_a_bar(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "Ciao [mondo](https://x.it)");
    test.put("codice.rs", "fn main() {}");
    test.open("uno.md");
    assert_eq!(test.bar(), None);
    test.keys("mod-a");
    assert!(test.bar().is_some());
    // As in the app of today, no button is on until someone chooses how the lines are placed.
    assert_eq!(test.on(), Vec::<String>::new());
    // It follows the text at once, also when the keys change it, and the keys stay there.
    test.click("format-bold");
    assert_eq!(test.on(), ["Grassetto"]);
    test.keys("mod-i").click("format-align-center").click("format-highlighter").wait(2.1);
    assert_eq!(test.on(), ["Allinea al centro", "Corsivo", "Evidenzia", "Grassetto"]);
    // Without how it looks, the link is still a link.
    test.click("format-eraser").click("format-align-left").wait(2.1);
    assert_eq!(test.on(), ["Allinea a sinistra"]);
    assert_eq!(test.on_disk("uno.md"), "Ciao [mondo](https://x.it)");
    test.click("format-pilcrow").click("menu-1").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "# Ciao [mondo](https://x.it)");
    assert!(test.bar().is_some());
    test.keys("up shift-end").write("Via").wait(2.1);
    assert_eq!((test.bar(), test.on_disk("uno.md")), (None, "# Via".into()));
    // Not in a file of code, nor when the user is elsewhere.
    test.open("codice.rs").keys("mod-a");
    assert_eq!(test.bar(), None);
    test.open("uno.md").keys("mod-a mod-k");
    assert_eq!(test.bar(), None);
    test.keys("escape");
    assert!(test.bar().is_some());
}

#[gpui::test]
fn the_keys_reach_the_bar_and_come_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "casa");
    test.open("uno.md").keys("alt-f10").write("x").keys("backspace mod-a alt-f10");
    assert!(test.spoken().contains("format-bar"), "{}", test.spoken());
    // Round from the first to the last, and back.
    test.keys("left right right").press("enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "*casa*");
    test.keys("home shift-end alt-f10 end escape").write("y").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "*y*");
    // The last is for the synonyms.
    test.keys("mod-a").write("casa").keys("shift-home alt-f10 end").press("enter");
    assert!(test.synonyms().is_some());
    assert_eq!(test.bar(), None);
}

#[gpui::test]
fn a_link_is_made_changed_followed_and_removed(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno due");
    test.open("uno.md").keys("mod-a mod-shift-k").write("https://a.it ").keys("enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "[uno due](https://a.it)");
    // With only the cursor in it, the whole link changes, and the cursor stays there.
    test.keys("home right right mod-enter");
    assert_eq!(test.cx.opened_url().as_deref(), Some("https://a.it"));
    assert_eq!(test.on(), ["Collegamento"]);
    test.click("format-link").keys("mod-a").write("https://b.it").click("format-link-set").write("X").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "[unXo due](https://b.it)");
    // What runs is not an address, and who changes their mind keeps the one of before.
    test.keys("mod-shift-k").write("javascript:alert(1)").keys("enter");
    assert!(test.names("TextInput").contains(&"Indirizzo del collegamento".to_owned()), "{:?}", test.names("TextInput"));
    test.keys("escape").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "[unXo due](https://b.it)");
    test.keys("mod-shift-k backspace enter").wait(2.1);
    assert_eq!((test.on_disk("uno.md"), test.bar()), ("unXo due".into(), None));
    // Without a text, it is the address.
    test.keys("end").write(" ").keys("mod-shift-k").write("https://c.it").keys("enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "unXo due [https://c.it](https://c.it)");
}

#[gpui::test]
fn the_bar_stays_by_the_text_and_in_the_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", &"Una riga.\n\n".repeat(200));
    test.open("uno.md").keys("shift-right");
    let first = test.bar().unwrap();
    assert!(first.left() >= gpui::px(8.), "{first:?}");
    test.keys("down down down shift-end");
    assert!(test.bar().unwrap().top() > first.bottom());
    // At the bottom there is no room under the text.
    test.keys("mod-down shift-home");
    let height = test.cx.update(|window, _| window.viewport_size().height);
    let last = test.bar().unwrap();
    assert!(last.bottom() < height - crate::modes::STATUS_HEIGHT && last.top() > gpui::px(0.), "{last:?}");
    // It goes away with the text, and comes back with it.
    let middle = gpui::point(gpui::px(500.), height / 2.);
    let turn = |test: &mut Test, by: f32| {
        test.cx.simulate_event(gpui::ScrollEvent { position: middle, delta: gpui::ScrollDelta::Pixels(gpui::point(gpui::px(0.), gpui::px(by))), ..Default::default() });
        test.wait(0.1);
    };
    turn(&mut test, 3000.);
    assert_eq!(test.bar(), None);
    turn(&mut test, -3000.);
    let now = test.cx.debug_bounds("format-bar");
    assert!(now.is_some());
    // Where the text is now, not where it was in the frame before.
    assert_eq!(test.bar(), now);
}

#[gpui::test]
fn from_the_whole_text_the_keys_go_to_its_ends(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno\n\ndue");
    test.open("uno.md");
    for (key, mark) in [("home", "a"), ("end", "b"), ("up", "c"), ("down", "d")] {
        test.keys("mod-a").keys(key).write(mark);
    }
    test.wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "cauno\n\nduebd");
}

#[gpui::test]
fn the_bar_is_there_for_the_cells_of_a_table(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "| a | b |\n| --- | --- |\n| c | d |");
    test.open("uno.md").keys("shift-right shift-right shift-right");
    let bar = test.bar();
    assert!(bar.is_some());
    test.click("format-italic").wait(2.1);
    assert!(test.on_disk("uno.md").contains("*a*"), "{}", test.on_disk("uno.md"));
}

impl Test<'_> {
    /// The table of a document, as rows of texts.
    fn table(&mut self) -> Vec<Vec<String>> {
        self.window.read_with(self.cx, |this, cx| {
            let view = this.shown_view(this.panes.active().unwrap().id(), cx).unwrap();
            let table = crate::tables::table_of(view.read(cx)).unwrap();
            table.content().iter().map(|row| row.content().iter().map(|cell| cell.text_content()).collect()).collect()
        })
    }

    fn look(&mut self, name: &str) -> lettera_model::Value {
        self.window.read_with(self.cx, |this, cx| {
            let view = this.shown_view(this.panes.active().unwrap().id(), cx).unwrap();
            crate::tables::table_of(view.read(cx)).unwrap().attrs().get(name).unwrap().clone()
        })
    }

    /// Chooses something of the menu that is open.
    fn pick(&mut self, wanted: &str) -> &mut Self {
        let names = self.names("MenuItem");
        let at = names.iter().position(|name| name == wanted).unwrap_or_else(|| panic!("{names:?}"));
        self.keys("home");
        for _ in 0..at {
            self.keys("down");
        }
        self.press("enter")
    }

    /// Opens the menu of the table and chooses in it.
    fn in_menu(&mut self, wanted: &str) -> &mut Self {
        self.click("table-menu");
        let label: gpui::SharedString = wanted.into();
        let at = self.names("MenuItem").len();
        let labels = crate::tables::EDITS.map(|(_, name, _)| self.cx.update(|_, cx| cx.global::<Environment>().texts.get(name)));
        assert_eq!(at, labels.len());
        let at = labels.iter().position(|name| *name == label).unwrap();
        self.keys("home");
        for _ in 0..at {
            self.keys("down");
        }
        self.press("enter")
    }
}

#[gpui::test]
fn a_table_is_made_grows_and_goes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "");
    test.open("uno.md").keys("mod-k").write("tabella 3x2");
    assert_eq!(test.found(), Some(vec!["Tabella 3 x 2".to_owned()]));
    test.keys("enter").write("a").keys("tab").write("b").keys("tab").write("c");
    let row = |a: &str, b: &str| vec![a.to_owned(), b.to_owned()];
    assert_eq!(test.table(), [row("a", "b"), row("c", ""), row("", "")]);
    test.in_menu("Duplica riga");
    assert_eq!(test.table(), [row("a", "b"), row("c", ""), row("c", ""), row("", "")]);
    test.in_menu("Inserisci riga sopra").click("table-row").click("table-column");
    assert_eq!((test.table().len(), test.table()[0].len()), (6, 3));
    test.in_menu("Elimina riga").in_menu("Duplica colonna");
    assert_eq!((test.table().len(), test.table()[0].clone()), (5, vec!["a".to_owned(), "a".into(), String::new(), "b".into()]));
    // One thing at a time to undo.
    test.keys("mod-z");
    assert_eq!(test.table()[0], ["a", "", "b"]);
    test.in_menu("Svuota contenuto colonna").wait(2.1);
    assert!(!test.on_disk("uno.md").contains('a'), "{}", test.on_disk("uno.md"));
    // The cells that were emptied are still selected: the bar is that of the text.
    test.keys("left").in_menu("Elimina tabella").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "");
    assert_eq!(test.names("Toolbar"), Vec::<String>::new());
}

#[gpui::test]
fn the_keys_take_away_the_parts_of_a_table(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "");
    test.open("uno.md").keys("mod-k").write("tabella 3x3");
    test.keys("enter").keys("mod-shift-backspace");
    assert_eq!((test.table().len(), test.table()[0].len()), (2, 3));
    test.keys("mod-alt-backspace");
    assert_eq!((test.table().len(), test.table()[0].len()), (2, 2));
    test.keys("mod-alt-shift-backspace").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "");
    // Out of a table they are of the text.
    test.write("due parole").keys(if cfg!(target_os = "macos") { "mod-backspace" } else { "mod-a delete" }).write("tre").keys("mod-shift-backspace").wait(2.1);
    assert!(["tre", ""].contains(&test.on_disk("uno.md").as_str()));
}

#[gpui::test]
fn the_buttons_of_a_table_come_with_the_pointer_and_are_dragged(cx: &mut TestAppContext) {
    use gpui::{Modifiers, MouseButton, point, px};
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "fuori\n\n| a | b |\n| --- | --- |\n| c | d |");
    test.open("uno.md");
    let place = |test: &mut Test, name: &'static str| test.cx.debug_bounds(name).map(|bounds| bounds.center());
    assert_eq!(place(&mut test, "table-row"), None, "the cursor is elsewhere");
    let view = test.window.update_in(test.cx, |this, window, cx| this.active_view(window, cx)).unwrap();
    let cell = |test: &mut Test, text: &str| {
        view.read_with(test.cx, |view, _| {
            let doc = view.editor().state().doc();
            let at = (0..doc.content().size()).find(|at| doc.node_at(*at).is_some_and(|node| node.kind() == &lettera_model::NodeType::TableCell && node.text_content() == text));
            view.cell_place(at.unwrap()).unwrap()
        })
    };
    let at = cell(&mut test, "c");
    test.cx.simulate_mouse_move(at.cell.center(), None, Modifiers::default());
    test.cx.run_until_parked();
    let row = place(&mut test, "table-row").unwrap();
    assert!((row.y - at.table.bottom()).abs() < px(1.) && (row.x - at.table.center().x).abs() < px(1.));
    let menu = place(&mut test, "table-menu").unwrap();
    assert!((menu.y - at.cell.top()).abs() < px(1.) && (menu.x - at.cell.center().x).abs() < px(1.));

    let pull = |test: &mut Test, name: &'static str, to: gpui::Point<gpui::Pixels>| {
        let from = place(test, name).unwrap();
        test.cx.simulate_mouse_move(from, None, Modifiers::default());
        test.cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::default());
        test.cx.simulate_mouse_move(from + to, MouseButton::Left, Modifiers::default());
        test.cx.run_until_parked();
        test.cx.simulate_mouse_up(from + to, MouseButton::Left, Modifiers::default());
        test.cx.run_until_parked();
    };
    let high = at.table.size.height / 2.;
    pull(&mut test, "table-row", point(px(0.), high * 3.));
    assert_eq!(test.table().len(), 5);
    // Back: only what is empty goes.
    pull(&mut test, "table-row", point(px(0.), -high * 9.));
    assert_eq!(test.table(), [["a", "b"], ["c", "d"]]);
    test.keys("mod-z");
    assert_eq!(test.table().len(), 5, "one thing to undo");
    test.keys("mod-z").click("table-both");
    assert_eq!((test.table().len(), test.table()[0].len()), (3, 3));
    test.cx.simulate_mouse_move(at.table.origin - point(px(0.), px(40.)), None, Modifiers::default());
    test.keys("mod-up");
    assert_eq!(place(&mut test, "table-row"), None);
}

#[gpui::test]
fn a_table_has_its_look(cx: &mut TestAppContext) {
    use lettera_model::Value;
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "| a | b |\n| --- | --- |\n| c | d |\n\nfuori");
    test.open("uno.md");
    if !test.window.read_with(test.cx, |this, _| this.sidebar_open) {
        test.keys("mod-\\");
    }
    // The panel does not come by itself: it is there for who wants it.
    assert!(test.names("Tab").contains(&"Tabella".to_owned()), "{:?}", test.names("Tab"));
    assert!(test.cx.debug_bounds("table.settings.padding+").is_none());
    test.in_menu("Impostazioni tabella...").click("table.settings.padding+").click("table.settings.lineHeight+");
    assert_eq!((test.look("padding"), test.look("lineHeight")), (Value::Number(9.), Value::Number(1.5)));
    test.click("table.settings.align-1").click("table.settings.valign-2").click("table.settings.borderColor-3").click("table.settings.borderWidth+");
    let text = |text: &str| Value::String(text.into());
    assert_eq!((test.look("align"), test.look("valign")), (text("center"), text("bottom")));
    assert_eq!((test.look("borderColor"), test.look("borderWidth")), (text("#2563eb"), Value::Number(2.)));
    // Without lines, their colour and width are there but cannot be changed.
    test.click("table.settings.borderStyle-2");
    assert_eq!(test.look("borderStyle"), text("none"));
    test.click("table.settings.borderColor-1").click("table.settings.borderWidth+");
    assert_eq!((test.look("borderColor"), test.look("borderWidth")), (text("#2563eb"), Value::Number(2.)));
    // Out of the table the panel goes, and it is there again for who comes back.
    test.open("uno.md").keys("mod-down");
    assert!(!test.names("Tab").contains(&"Tabella".to_owned()));
    test.keys("mod-up");
    assert!(test.spoken().contains("Stile bordo"));
}

impl Test<'_> {
    /// Chooses a row of the menu of a tab.
    fn in_tab_menu(&mut self, tab: &'static str, wanted: &str) -> &mut Self {
        let at = self.cx.debug_bounds(tab).unwrap().center();
        self.cx.simulate_mouse_down(at, gpui::MouseButton::Right, Default::default());
        self.cx.simulate_mouse_up(at, gpui::MouseButton::Right, Default::default());
        self.cx.run_until_parked();
        let labels = self.window.read_with(self.cx, |this, cx| this.modes.menu.as_ref().unwrap().0.read(cx).labels());
        let at = labels.iter().position(|label| label == wanted).unwrap_or_else(|| panic!("{wanted} is not in {labels:?}"));
        self.keys("home");
        for _ in 0..at {
            self.keys("down");
        }
        self.press("enter")
    }

    /// Which row of the menu that is open is chosen.
    fn lit(&mut self) -> Option<usize> {
        self.window.read_with(self.cx, |this, cx| this.modes.menu.as_ref().unwrap().0.read(cx).lit())
    }

    fn renamed(&mut self) -> bool {
        self.window.read_with(self.cx, |this, _| this.renaming.is_some())
    }
}

#[gpui::test]
fn a_tab_has_a_menu(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").open("due.md");
    test.in_tab_menu("tab-0-0", "Apri nell'altro pannello");
    assert_eq!((test.tabs(0), test.tabs(1)), (vec!["uno".into(), "due".into()], vec!["due".into(), "uno".into()]));
    assert_eq!(test.window.read_with(test.cx, |this, _| (this.panes.focused(), this.panes.active().unwrap().title.clone())), (1, "uno".into()));
    test.in_tab_menu("tab-1-0", "Sposta nell'altro pannello");
    assert_eq!((test.tabs(0).len(), test.tabs(1)), (3, vec!["uno".into()]));
    test.in_tab_menu("tab-1-0", "Chiudi scheda");
    assert_eq!(test.tabs(1), Vec::<String>::new());
}

#[gpui::test]
fn a_menu_opened_with_the_mouse_has_nothing_chosen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    let at = test.cx.debug_bounds("tab-0-0").unwrap().center();
    test.cx.simulate_mouse_down(at, gpui::MouseButton::Right, Default::default());
    test.cx.simulate_mouse_up(at, gpui::MouseButton::Right, Default::default());
    test.cx.run_until_parked();
    assert_eq!(test.lit(), None);
    test.keys("enter");
    assert_eq!((test.lit(), test.tabs(0)), (None, vec!["uno".into()]));
    test.keys("down");
    assert_eq!(test.lit(), Some(0));
    test.keys("down");
    assert_eq!(test.lit(), Some(1));
}

#[gpui::test]
fn a_document_without_a_file_opens_in_the_other_pane_too(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.keys("mod-n").write("ciao");
    test.in_tab_menu("tab-0-0", "Apri nell'altro pannello");
    assert_eq!(test.tabs(0), test.tabs(1));
    // What is written in one is in the other.
    test.write("!");
    let texts = test.window.read_with(test.cx, |this, _| [0, 1].map(|pane| this.panes.panes()[pane].active().unwrap().unsaved));
    assert_eq!(texts, [true, true]);
}

#[gpui::test]
fn a_click_on_the_tab_in_front_changes_its_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").open("due.md").click("tab-0-0");
    assert!(!test.renamed(), "the first click shows it");
    test.click("tab-0-0");
    assert!(test.renamed());
    test.keys("escape").keys("mod-n").click("tab-0-2");
    assert!(!test.renamed(), "there is no file to rename");
}

#[gpui::test]
fn the_title_bar_has_the_buttons_of_the_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").click("button Attiva/disattiva vista divisa");
    assert_eq!(test.tabs(1), ["uno"]);
    test.click("button Attiva/disattiva vista divisa").click("button Anteprima Markdown");
    assert_eq!(test.tabs(1).len(), 1);
    test.click("button Anteprima Markdown").click("button Impostazioni");
    assert!(test.has_settings());
}

#[gpui::test]
fn the_text_has_a_menu(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "casa");
    test.put("codice.rs", "fn main() {}");
    test.open("uno.md").keys("shift-end shift-f10");
    let mut expected = vec!["Taglia", "Copia", "Incolla", "Incolla senza formattazione", "Collegamento", "Sinonimi"];
    // Only a Mac with macOS 15.2 or later, that can run them, has these.
    #[cfg(target_os = "macos")]
    let has_tools = lettera_editor::macos::has_writing_tools();
    #[cfg(not(target_os = "macos"))]
    let has_tools = false;
    if has_tools {
        expected.push("Strumenti di scrittura…");
    }
    assert_eq!(test.names("MenuItem"), expected);
    // What is selected is what the menu is about, and the keys are in the text again.
    test.press("enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "");
    test.write("via").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "via");
    let place = test.cx.debug_bounds("pane-0").unwrap().center();
    test.cx.simulate_mouse_down(place, gpui::MouseButton::Right, Default::default());
    test.cx.simulate_mouse_up(place, gpui::MouseButton::Right, Default::default());
    assert!(test.names("MenuItem").contains(&"Incolla".to_owned()));
    test.keys("escape").open("codice.rs").keys("shift-f10");
    assert_eq!(test.names("MenuItem"), ["Incolla".to_owned()]);
}

#[gpui::test]
fn a_formula_is_put_in_the_line_and_written_in_its_field(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "Vale a+b sempre");
    test.put("due.md", "due");
    test.open("uno.md").keys("right right right right right shift-right shift-right shift-right");
    test.cx.dispatch_action(crate::menus::InsertFormula);
    test.cx.run_until_parked();
    assert!(test.names("TextInput").contains(&"Codice LaTeX della formula".to_owned()), "{:?}", test.names("TextInput"));
    // The formula changes with what is written, and then one goes on after it.
    test.write("=c").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "Vale $a+b=c$ sempre");
    test.press("enter").write("!").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "Vale $a+b=c$! sempre");
    // One with nothing in it does not stay.
    test.cx.dispatch_action(crate::menus::InsertFormula);
    test.cx.run_until_parked();
    test.keys("escape").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "Vale $a+b=c$! sempre");
    test.cx.dispatch_action(crate::menus::InsertFormula);
    test.cx.run_until_parked();
    test.open("due.md").open("uno.md").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "Vale $a+b=c$! sempre");
    // What is undone in the field is undone in the text.
    test.cx.dispatch_action(crate::menus::InsertFormula);
    test.cx.run_until_parked();
    test.write("y").wait(2.1).keys("mod-z enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "Vale $a+b=c$! sempre");
    // From the keyboard, the one that is selected.
    test.window.update_in(test.cx, |this, window, cx| {
        let view = this.active_view(window, cx).unwrap();
        view.update(cx, |view, cx| view.select(lettera_doc::Selection::Node(6), window, cx));
        this.insert_formula(window, cx);
    });
    test.cx.run_until_parked();
    test.keys("mod-a").write("x").keys("escape").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "Vale $x$! sempre");
}

#[gpui::test]
fn a_block_becomes_a_formula_or_a_diagram(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "E = mc^2");
    test.open("uno.md").keys("mod-shift-m").write("x").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "$$\nxE = mc^2\n$$");
    test.keys("mod-z mod-z").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "E = mc^2");
    test.keys("mod-a").write("graph TD").keys("mod-k").write("diagramma").keys("enter").wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "```mermaid\ngraph TD\n```");
}

#[gpui::test]
fn a_diagram_shows_its_source_too_if_the_settings_say_so(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "```mermaid\ngraph TD\n  A --> B\n```\n\ndopo");
    test.open("uno.md").keys("mod-down").wait(1.);
    let height = |test: &mut Test| {
        test.window.update_in(test.cx, |this, window, cx| {
            let view = this.active_view(window, cx).unwrap();
            view.update(cx, |view, _| view.heights(0..1, window).unwrap().1)
        })
    };
    let closed = height(&mut test);
    test.keys("mod-,");
    test.search_settings("diagrammi");
    assert_eq!(test.rows(), ["Diagrammi: mostra codice e anteprima"]);
    test.click("settings.editor.mermaidSplitView").keys("escape").wait(1.);
    assert!(test.settings_now().mermaid_split_view);
    assert!(height(&mut test) > closed + gpui::px(60.));
}

// What today's app promises, and had no proof here.

#[gpui::test]
fn a_file_read_again_leaves_the_keys_where_they_are(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").keys("mod-f").write("al");
    test.cx.deactivate_window();
    test.put_from_outside("uno.md", "altro");
    test.cx.update(|window, _| window.activate_window());
    test.cx.run_until_parked();
    assert_eq!(test.notices(), ["Aggiornato dal disco"]);
    test.write("t").wait(2.1);
    assert_eq!((test.shown(0), test.on_disk("uno.md")), ("altro".into(), "altro".into()));
}

/// Lets a task go on for some steps, and not to its end.
fn steps(test: &mut Test, count: usize) {
    for _ in 0..count {
        test.cx.executor().tick();
    }
}

#[gpui::test]
fn at_any_point_of_a_save_nothing_is_lost(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir(folder.path().join("libro")).unwrap();
    for count in 0..10 {
        // A tab that is thrown away before the write is not written.
        let name = format!("chiuso {count}.md");
        test.put(&name, "prima");
        test.open(&name).write("x");
        let id = test.active();
        test.window.update_in(test.cx, |this, window, cx| this.save(id, window, cx).detach());
        steps(&mut test, count);
        let is_writing = test.window.update_in(test.cx, |this, window, cx| {
            let is_writing = this.saving > 0 || !this.panes.tab(id).unwrap().unsaved;
            this.panes.close(id);
            this.tabs_changed(window, cx);
            is_writing
        });
        test.cx.run_until_parked();
        let written = test.on_disk(&name);
        assert!(written == "prima" || is_writing, "{count}: {written}");

        // One that gets another name is saved, and the old name does not come back.
        let (name, other) = (format!("vecchio {count}.md"), format!("nuovo {count}.md"));
        test.put(&name, "prima");
        test.open(&name).write("x");
        let (id, old, new) = (test.active(), test.path(&name), test.path(&other));
        test.window.update_in(test.cx, |this, window, cx| this.save(id, window, cx).detach());
        steps(&mut test, count);
        let failed = ("fileMenu.renameFailed", String::new());
        test.window.update_in(test.cx, |this, window, cx| this.relocate(old, new, failed, false, window, cx));
        test.cx.run_until_parked();
        test.wait(2.1);
        assert!(!folder.path().join(&name).exists(), "{count}");
        assert_eq!(test.on_disk(&other), "xprima", "{count}");
        assert!(test.tabs(0).contains(&format!("nuovo {count}")), "{count}: {:?}", test.tabs(0));

        // What is typed while the file is read again stays, and the user is asked.
        let name = format!("riletto {count}.md");
        test.put(&name, "prima");
        test.open(&name);
        test.cx.deactivate_window();
        test.put_from_outside(&name, "altro");
        test.cx.update(|window, _| window.activate_window());
        steps(&mut test, count);
        test.window.update_in(test.cx, |this, window, cx| {
            let view = this.active_view(window, cx).unwrap();
            view.update(cx, |view, cx| view.run(window, cx, |tr| tr.insert_text("mio ").map(|()| true)));
        });
        test.cx.run_until_parked();
        assert!(test.shown(0).contains("mio "), "{count}: {}", test.shown(0));
        // Or it would ask what to do, and the next round would wait for the answer.
        let id = test.active();
        test.window.update_in(test.cx, |this, window, cx| {
            this.panes.close(id);
            this.tabs_changed(window, cx);
        });
    }
}

#[gpui::test]
fn the_session_is_written_when_it_changes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").wait(1.);
    assert!(test.on_disk("config/session.json").contains("uno.md"));
    let file = folder.path().join("config/session.json");
    let before = SystemTime::now() - Duration::from_secs(3600);
    std::fs::File::options().write(true).open(&file).unwrap().set_modified(before).unwrap();
    let date = std::fs::metadata(&file).unwrap().modified().unwrap();
    test.window.update_in(test.cx, |this, _, cx| this.remember(cx));
    assert_eq!(std::fs::metadata(&file).unwrap().modified().unwrap(), date);
    test.put("due.md", "due");
    test.open("due.md").wait(1.);
    assert!(test.on_disk("config/session.json").contains("due.md"));
}

impl Test<'_> {
    /// If a command of the menus can be chosen now.
    fn can(&mut self, action: &dyn gpui::Action) -> bool {
        self.cx.run_until_parked();
        self.cx.update(|window, cx| window.is_action_available(action, cx))
    }
}

#[gpui::test]
fn the_menus_have_only_what_can_be_done(cx: &mut TestAppContext) {
    use lettera_editor::actions as editor;
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    assert!(!test.can(&crate::menus::Save) && !test.can(&crate::menus::SaveAs) && !test.can(&crate::menus::Find));
    test.put("uno.md", "uno");
    test.put("due.rs", "fn due() {}");
    test.open("uno.md");
    let of_a_document: [&dyn gpui::Action; 4] = [&editor::Bold, &crate::menus::ExportPdf, &crate::menus::InsertFormula, &crate::menus::TogglePreview];
    let of_a_text: [&dyn gpui::Action; 5] = [&editor::Undo, &editor::Paste, &crate::menus::Find, &crate::menus::Save, &crate::menus::SaveAs];
    for action in of_a_document.iter().chain(&of_a_text) {
        assert!(test.can(*action), "{}", action.name());
    }
    test.open("due.rs").write("x");
    assert!(of_a_document.iter().all(|action| !test.can(*action)));
    assert!(of_a_text.iter().all(|action| test.can(*action)));
    // A blank sheet has nothing to save.
    test.keys("mod-n");
    assert!(!test.can(&crate::menus::Save) && test.can(&crate::menus::SaveAs));
    test.write("x");
    assert!(test.can(&crate::menus::Save));
}

#[gpui::test]
fn each_pane_has_its_keys_and_its_counts(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "una sola riga");
    test.put("due.rs", "fn due() {}");
    test.open("uno.md").write("e ").keys("mod-shift-\\");
    test.window.update_in(test.cx, |this, window, cx| this.focus_pane(1, window, cx));
    test.open("due.rs").write("x").wait(1.);
    test.keys("mod-z");
    assert_eq!((test.shown(0), test.shown(1)), ("e una sola riga".into(), "fn due() {}".into()));
    test.keys("mod-shift-z");
    assert_eq!(test.shown(1), "xfn due() {}");
    // The status bar follows the pane.
    test.window.update_in(test.cx, |this, window, cx| this.focus_pane(0, window, cx));
    test.wait(1.);
    test.window.read_with(test.cx, |this, _| assert_eq!(this.status.counts.unwrap().words, 4));
    test.wait(2.1);
    assert!(test.close_window());
    // A file of code that opens in the other pane does not take the keys.
    let mut again = start(&folder, settings(), cx);
    again.write("ed ").wait(2.1);
    assert_eq!((again.on_disk("uno.md"), again.on_disk("due.rs")), ("ed e una sola riga".into(), "xfn due() {}".into()));
    // Without the other pane the editor is the same, with what can be undone.
    again.keys("mod-shift-\\ mod-z");
    assert_eq!(again.shown(0), "e una sola riga");
}

#[gpui::test]
fn a_line_of_code_is_found_from_the_folder(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir(folder.path().join("libro")).unwrap();
    test.put("libro/note.txt", "prima\nseconda\nil lago\nultima");
    let inside = test.path("libro");
    test.window.update_in(test.cx, |this, _, cx| this.open_folder(inside, cx));
    test.keys("mod-shift-f").write("lago").wait(1.);
    test.click("hit-0").write("mare").wait(2.1);
    assert_eq!(test.on_disk("libro/note.txt"), "prima\nseconda\nil mare\nultima");
}

#[gpui::test]
fn files_from_the_system_are_the_only_ones(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, Settings { skip_start_screen: true, ..settings() }, cx);
    test.put("uno.md", "uno");
    test.put("due.md", "due");
    test.open("uno.md").wait(1.);
    assert!(test.close_window());
    let due = test.path("due.md");
    let config = folder.path().join("config");
    cx.update(|cx| prepare(Environment::new(config, settings()), cx));
    let (window, cx) = cx.add_window_view(LetteraWindow::new);
    window.update_in(cx, |this, window, cx| this.start(crate::Start::Files(vec![due]), window, cx));
    cx.run_until_parked();
    let mut test = whole(window, cx, &folder);
    assert_eq!(test.tabs(0), ["due"]);
}

#[gpui::test]
fn saving_and_closing_keeps_what_is_before_the_text(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "---\ntitolo: Uno\n---\n\ndopo");
    test.open("uno.md").write("prima e ");
    assert!(!test.close_window());
    test.answer("Salva e chiudi");
    assert_eq!(test.on_disk("uno.md"), "---\ntitolo: Uno\n---\n\nprima e dopo");
    assert!(!test.is_open());
}

#[gpui::test]
fn a_menu_is_chosen_from_the_keyboard_or_left(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "casa");
    assert!(test.names("Heading").contains(&"Lettera".to_owned()));
    test.open("uno.md").keys("shift-f10");
    assert!(!test.names("MenuItem").is_empty());
    test.keys("escape");
    assert!(test.names("MenuItem").is_empty());
    let button = |test: &mut Test| test.names("Button").into_iter().find(|name| name.contains("Inglese") || name.contains("Francese"));
    assert!(button(&mut test).is_some_and(|name| name.ends_with(": Inglese")), "{:?}", test.names("Button"));
    test.click("language");
    assert_eq!(test.names("MenuItemRadio").len(), 7, "{:?}", test.names("MenuItemRadio"));
    test.keys("down").press("enter");
    assert_eq!(test.names("MenuItemRadio").len(), 0);
    assert_eq!(test.language(), "it");
}

#[test]
fn every_word_of_the_app_is_in_the_two_languages() {
    let words = |source: &str| -> std::collections::BTreeSet<String> {
        let words: serde_json::Value = serde_json::from_str(source).unwrap();
        words.as_object().unwrap().keys().cloned().collect()
    };
    let italian = words(include_str!("../../../src/locales/it.json"));
    assert_eq!(italian, words(include_str!("../../../src/locales/en.json")));
    // The names in the sources that begin as one of them, and are none.
    let first = |key: &str| key.split('.').next().unwrap().to_owned();
    let sections: std::collections::BTreeSet<String> = italian.iter().map(|key| first(key)).collect();
    let mut wrong = Vec::new();
    for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".rs") || name == "tests.rs" {
            continue;
        }
        let source = std::fs::read_to_string(file.path()).unwrap();
        for call in ["get(\"", "with(\"", "t(\"", "add(\""] {
            for (at, _) in source.match_indices(call) {
                let key = source[at + call.len()..].split('"').next().unwrap();
                if key.contains('.') && !key.ends_with('.') && sections.contains(&first(key)) && !italian.contains(key) {
                    wrong.push(format!("{name}: {key}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:?}");
}

#[gpui::test]
fn every_button_is_large_enough(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &[("uno.md", "uno")], cx);
    let mut measured = 0;
    for keys in ["", "mod-f", "escape mod-,", "down down", "escape"] {
        test.open("libro/uno.md").keys(keys);
        for name in test.names("Button") {
            let place = test.cx.debug_bounds(String::leak(format!("button {name}")));
            if let Some(size) = place.map(|place| place.size).filter(|size| size.width > gpui::px(0.)) {
                assert!(size.width >= gpui::px(24.) && size.height >= gpui::px(24.), "{name}: {size:?}");
                measured += 1;
            }
        }
    }
    assert!(measured > 10, "{measured}");
}

#[gpui::test]
fn the_page_has_the_font_that_was_chosen(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    let font = |test: &mut Test| {
        test.window.update_in(test.cx, |this, window, cx| {
            let view = this.active_view(window, cx).unwrap();
            view.read(cx).style().font.to_string()
        })
    };
    test.open("uno.md");
    assert!(font(&mut test).contains("Literata"));
    test.keys("mod-, down down tab").press("enter").keys("home down enter escape");
    assert_eq!(font(&mut test), "Inter");
    // One that this computer does not have.
    test.cx.update(|_, cx| {
        assert!(crate::fonts::is_here("Special Elite", cx) && !crate::fonts::is_here("No such font", cx));
    });
}

#[gpui::test]
fn the_keys_with_option_are_those_that_were_pressed(_: &mut TestAppContext) {
    // macOS writes another character.
    let press = |keys: &'static str, written: &str| {
        let mut keystroke = gpui::Keystroke::parse(keys).unwrap();
        keystroke.key_char = Some(written.into());
        crate::keys::pressed(&keystroke, gpui::Modifiers::default())
    };
    let [letter, digit] = if cfg!(target_os = "macos") { ["cmd-alt-t", "cmd-alt-1"] } else { ["ctrl-alt-t", "ctrl-alt-1"] };
    assert_eq!(press(letter, "™").as_deref(), Some("Mod+Alt+T"));
    assert_eq!(press(digit, "«").as_deref(), Some("Mod+Alt+1"));
}

#[gpui::test]
fn a_file_that_cannot_be_written_is_told_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir(folder.path().join("chiusa")).unwrap();
    test.put("chiusa/uno.md", "uno");
    test.open("chiusa/uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.toggle_split(window, cx));
    test.open("chiusa/uno.md").write("x");
    assert_eq!((test.tabs(0), test.tabs(1)), (vec!["uno*".to_owned()], vec!["uno*".to_owned()]));
    std::fs::remove_dir_all(folder.path().join("chiusa")).unwrap();
    std::fs::write(folder.path().join("chiusa"), "").unwrap();
    test.wait(2.1).keys("mod-s").wait(2.1);
    assert_eq!(test.notices().len(), 1, "{:?}", test.notices());
}

#[gpui::test]
fn the_language_waits_for_who_writes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "");
    let italian = "Era una notte buia e tempestosa, e la pioggia cadeva a torrenti sulla città. ".repeat(3);
    test.open("uno.md").wait(1.);
    test.write(&italian);
    assert_eq!(test.language(), "en", "not at each key");
    assert_eq!(test.wait(2.1).language(), "it");
    // Half an hour after a choice, the text decides again.
    test.click("language").click("menu-3").write(&italian).wait(2.1);
    assert_eq!(test.language(), "fr");
    let ago = |test: &mut Test, minutes: i64| {
        test.cx.update(|_, cx| {
            let chosen = &mut cx.global_mut::<Environment>().language_chosen;
            *chosen = Some(chosen.unwrap() - minutes * 60_000);
        });
    };
    ago(&mut test, 29);
    assert_eq!(test.write(&italian).wait(2.1).language(), "fr");
    ago(&mut test, 2);
    assert_eq!(test.write(&italian).wait(2.1).language(), "it");
}

#[gpui::test]
fn a_wrong_word_is_corrected_from_the_menu_or_taught(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = Settings { spellcheck: true, spellcheck_language: lettera_config::settings::SpellcheckLanguage::It, ..settings() };
    let mut test = start(&folder, settings, cx);
    test.put("uno.md", "propio **Zorblax**, `coddice`");
    test.open("uno.md");
    let wrong = |test: &mut Test| {
        test.window.update_in(test.cx, |this, window, cx| {
            let view = this.active_view(window, cx).unwrap();
            view.update(cx, |view, cx| {
                let mut words = Vec::new();
                for at in [1, 10, 21] {
                    view.select(lettera_doc::Selection::cursor(at), window, cx);
                    words.extend(view.wrong_word(window).map(|(_, _, word)| word));
                }
                words
            })
        })
    };
    // The dictionary comes a moment later.
    for _ in 0..100 {
        test.cx.run_until_parked();
        if !wrong(&mut test).is_empty() {
            break;
        }
    }
    assert_eq!(wrong(&mut test), ["propio", "Zorblax"]);

    test.keys("mod-up").keys("shift-f10");
    let names = test.names("MenuItem");
    assert_eq!(names[0], "proprio");
    assert!(names.contains(&"Aggiungi al dizionario".to_owned()), "{names:?}");
    test.keys("enter");
    assert_eq!(wrong(&mut test), ["Zorblax"]);

    // The name of someone is taught, and stays for the next time.
    test.keys("mod-up right right right right right right right right right right shift-f10").pick("Aggiungi al dizionario");
    assert_eq!(wrong(&mut test), [""; 0]);
    let file = folder.path().join("config/dictionary.txt");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "Zorblax\n");
    test.keys("mod-up right right right right right right right right right right shift-f10").pick("Togli dal dizionario");
    assert_eq!(wrong(&mut test), ["Zorblax"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "");
    test.keys("mod-s");
    assert_eq!(test.on_disk("uno.md").trim(), "proprio **Zorblax**, `coddice`");

    // Off: nothing is wrong.
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |s| s.spellcheck = false));
    test.cx.run_until_parked();
    assert_eq!(wrong(&mut test), [""; 0]);
}

#[gpui::test]
fn a_save_that_waits_writes_what_is_there_when_its_turn_comes(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "testo");
    test.open("uno.md").write("vecchio ");
    let turn = test.window.read_with(test.cx, |this, _| this.turn.clone());
    let held = turn.try_lock().unwrap();
    test.keys("mod-s").write("e nuovo ").keys("mod-s");
    assert_eq!(test.on_disk("uno.md"), "testo");
    drop(held);
    test.cx.run_until_parked();
    assert_eq!((test.on_disk("uno.md"), test.tabs(0)), ("vecchio e nuovo testo".into(), vec!["uno".to_owned()]));

    // Closing writes also what is typed in the meantime.
    test.write("prima ");
    let held = turn.try_lock().unwrap();
    test.close_window();
    test.answer("Salva e chiudi").write("dopo ");
    drop(held);
    test.cx.run_until_parked();
    assert!(!test.is_open());
    assert_eq!(test.on_disk("uno.md"), "vecchio e nuovo prima dopo testo");
}

#[gpui::test]
fn a_file_that_is_thrown_away_during_a_save_does_not_come_back(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = tree(&folder, &[("uno.md", "uno"), ("due.md", "due")], cx);
    test.open("libro/uno.md").write("x ");
    let turn = test.window.read_with(test.cx, |this, _| this.turn.clone());
    let held = turn.try_lock().unwrap();
    test.keys("mod-s");
    test.choose("file-uno.md", "Elimina").answer("Sposta nel Cestino");
    // Another one, after the trash.
    test.window.update_in(test.cx, |this, window, cx| this.save_active(window, cx));
    drop(held);
    test.wait(60.);
    assert!(!folder.path().join("libro/uno.md").exists());
    assert_eq!(test.tabs(0), [""; 0]);
}

#[gpui::test]
fn code_has_no_spelling(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = Settings { spellcheck: true, spellcheck_language: lettera_config::settings::SpellcheckLanguage::It, ..settings() };
    let mut test = start(&folder, settings, cx);
    test.put("uno.ini", "; caza\r\nk = propio");
    test.open("uno.ini");
    let [first, second, third] = ["line 1", "line 2", "line 3"].map(|line| test.cx.debug_bounds(line));
    assert!(first.unwrap().top() < second.unwrap().top() && third.is_none());
    // The line of the cursor is lit, and the bar says where it is.
    let lit = |test: &mut Test| test.cx.debug_bounds("current line").unwrap().top();
    assert_eq!(lit(&mut test), first.unwrap().top());
    assert!(test.names("Button").iter().any(|name| name.ends_with("Rg 1, Col 1")), "{:?}", test.names("Button"));
    test.keys("down");
    assert_eq!(lit(&mut test), second.unwrap().top());
    for at in [3, 12] {
        let wrong = test.window.update_in(test.cx, |this, window, cx| {
            let view = this.active_view(window, cx).unwrap();
            view.update(cx, |view, cx| {
                view.select(lettera_doc::Selection::cursor(at), window, cx);
                view.wrong_word(window)
            })
        });
        assert_eq!(wrong, None);
    }
}

#[gpui::test]
fn the_news_are_shown_once_after_a_new_version(cx: &mut TestAppContext) {
    use crate::news::are_to_show;
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let current = crate::settings_rows::version();
    let ask = |test: &mut Test| {
        let shown = test.cx.update(|_, cx| are_to_show(cx));
        test.cx.run_until_parked();
        shown
    };
    // Who opens it for the first time knows no other version.
    assert!(!ask(&mut test));
    assert_eq!(test.settings_now().last_seen_version.as_deref(), Some(current));

    test.cx.update(|_, cx| crate::settings_panel::change(cx, |s| s.last_seen_version = Some("0.2.0".into())));
    assert!(ask(&mut test));
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.window.update_in(test.cx, |this, window, cx| this.show_news(window, cx));
    test.cx.run_until_parked();
    let title = &test.names("Dialog")[0];
    assert!(title.starts_with("Novità di Lettera 0.2."), "{title}");
    test.click("news-all");
    assert_eq!(test.cx.opened_url().as_deref(), Some("https://github.com/ManoloZocco/Lettera/releases"));
    // The keys are for the panel, and not for the document under it.
    test.keys("pagedown end home down x").keys("escape");
    assert_eq!((test.names("Dialog").len(), test.shown(0)), (0, "uno".into()));
    assert!(!ask(&mut test));
}

/// How many times the app was opened again by an update.
#[derive(Default)]
struct Restarts(usize);
impl gpui::Global for Restarts {}

/// A server with a new version, `1.2.0`. `answers` changes what it gives; `installed` has what was installed.
struct Server {
    installed: Arc<std::sync::Mutex<Vec<usize>>>,
    asked: Arc<std::sync::Mutex<Vec<String>>>,
    app: Arc<std::sync::Mutex<Result<Vec<u8>, String>>>,
}

const UPDATE: &[u8] = include_bytes!("../../lettera-update/tests/data/app.tar.gz");

impl Test<'_> {
    fn serve(&mut self, current: &'static str) -> Server {
        let server = Server { installed: Arc::default(), asked: Arc::default(), app: Arc::new(std::sync::Mutex::new(Ok(UPDATE.to_vec()))) };
        let url = "https://github.com/ManoloZocco/lettera/releases/download/v1.2.0/app";
        let signature = include_str!("../../lettera-update/tests/data/app.tar.gz.sig");
        let manifest = serde_json::json!({ "version": "1.2.0", "platforms": { "qui": { "url": url, "signature": signature } } });
        let (asked, app, installed) = (server.asked.clone(), server.app.clone(), server.installed.clone());
        let source = crate::update::Source {
            get: Arc::new(move |url, _, progress| {
                asked.lock().unwrap().push(url.to_owned());
                if url.ends_with("latest.json") {
                    return Ok(manifest.to_string().into_bytes());
                }
                let app = app.lock().unwrap().clone()?;
                progress(app.len() as u64, Some(app.len() as u64));
                Ok(app)
            }),
            key: include_str!("../../lettera-update/tests/data/test.pub"),
            current,
            targets: Arc::new(|| vec!["qui".into()]),
            install: Arc::new(move |bytes| {
                installed.lock().unwrap().push(bytes.len());
                Ok(None)
            }),
            restart: |_, cx| cx.default_global::<Restarts>().0 += 1,
        };
        self.cx.update(|_, cx| crate::update::follow(source, cx));
        server
    }

    fn restarts(&mut self) -> usize {
        self.cx.update(|_, cx| cx.default_global::<Restarts>().0)
    }

    fn banner(&mut self) -> bool {
        self.cx.run_until_parked();
        self.cx.debug_bounds("update").is_some()
    }
}

#[gpui::test]
fn a_new_version_is_offered_and_installed_after_saving(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    let server = test.serve("1.1.0");
    assert!(!test.banner());
    test.wait(3.1);
    assert!(test.banner());
    // Nobody asked: nothing is said, and nothing is taken.
    assert_eq!((test.notices().len(), server.installed.lock().unwrap().len()), (0, 0));

    test.write("1 ").click("update-go");
    assert_eq!(*server.installed.lock().unwrap(), [UPDATE.len()]);
    // The app does not open again without a word about what is not saved.
    assert_eq!(test.restarts(), 0);
    test.answer("Annulla");
    assert_eq!((test.restarts(), test.tabs(0)), (0, vec!["uno*".to_owned()]));
    // The version is there already: this time it is only to open again.
    test.click("update-go").answer("Salva e chiudi");
    assert_eq!((test.restarts(), server.installed.lock().unwrap().len()), (1, 1));
    assert_eq!(test.on_disk("uno.md"), "1 uno");
}

#[gpui::test]
fn a_sheet_without_a_file_stops_the_restart(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.serve("1.1.0");
    test.wait(3.1);
    test.keys("mod-n").write("solo qui").click("update-go").answer("Salva e chiudi");
    // It asks where to put it, and without an answer the app stays.
    assert_eq!(test.restarts(), 0);
    test.cx.simulate_new_path_selection(|_| None);
    test.cx.run_until_parked();
    assert_eq!(test.restarts(), 0);
    assert_eq!(test.tabs(0).len(), 1);
}

#[gpui::test]
fn an_update_that_goes_wrong_is_said_and_can_be_tried_again(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let server = test.serve("1.1.0");
    test.wait(3.1);
    *server.app.lock().unwrap() = Err("niente rete".into());
    test.click("update-go");
    assert!(test.spoken().contains("Aggiornamento non riuscito"));
    // Something that we did not sign.
    *server.app.lock().unwrap() = Ok(b"altro".to_vec());
    test.click("update-go");
    assert!(test.banner());
    assert!(server.installed.lock().unwrap().is_empty());
    assert_eq!(test.restarts(), 0);
    *server.app.lock().unwrap() = Ok(UPDATE.to_vec());
    test.click("update-go");
    assert_eq!((test.restarts(), server.installed.lock().unwrap().len()), (1, 1));
}

#[gpui::test]
fn who_looks_for_an_update_has_an_answer(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let server = test.serve("1.2.0");
    test.wait(3.1);
    assert_eq!((test.banner(), test.notices().len()), (false, 0));
    test.cx.dispatch_action(crate::menus::CheckForUpdates);
    test.cx.run_until_parked();
    assert_eq!(test.notices(), ["Hai già la versione più recente."]);
    assert_eq!(server.asked.lock().unwrap().len(), 2);
    assert!(server.installed.lock().unwrap().is_empty());

    // It can be put off, and looked for again.
    test.serve("1.1.0");
    test.wait(3.1);
    test.click("update-close");
    assert!(!test.banner());
    test.cx.dispatch_action(crate::menus::CheckForUpdates);
    assert!(test.banner());
    assert!(test.notices()[0].starts_with("È disponibile Lettera 1.2.0"));
}

#[gpui::test]
#[cfg(unix)]
fn every_document_that_cannot_be_saved_stops_the_restart_by_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.serve("1.1.0");
    test.wait(3.1);
    for name in ["uno.md", "due.md"] {
        test.put(name, "testo");
        test.open(name);
        let mut permissions = std::fs::metadata(test.path(name)).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(test.path(name), permissions).unwrap();
        test.write("1 ");
    }
    test.click("update-go").answer("Salva e chiudi");
    assert_eq!(test.restarts(), 0);
    let notices = test.notices().join("\n");
    assert!(notices.contains("uno") && notices.contains("due"), "{notices}");
    assert_eq!(test.tabs(0), ["uno*", "due*"]);
}

impl Test<'_> {
    /// Selects the first picture of the document.
    fn select_picture(&mut self) -> &mut Self {
        self.window.update_in(self.cx, |this, window, cx| {
            let view = this.view(this.panes.active().unwrap().id(), window, cx).unwrap();
            view.update(cx, |view, cx| {
                let mut found = None;
                view.editor().state().doc().descendants(|node, pos| {
                    if node.kind() == &lettera_model::NodeType::Image {
                        found.get_or_insert(pos);
                    }
                    true
                });
                view.select(lettera_doc::Selection::Node(found.unwrap()), window, cx);
            });
        });
        self.cx.run_until_parked();
        self
    }

    fn edit_picture(&mut self, what: crate::picture_edit::Edit) -> &mut Self {
        self.cx.dispatch_action(crate::picture_edit::EditPicture(what));
        self.cx.run_until_parked();
        self
    }

    /// A web where every address has these bytes.
    fn serve_picture(&mut self, bytes: Result<Vec<u8>, String>) {
        self.cx.update(|_, cx| cx.set_global(crate::web::Web(Arc::new(move |_, _, _| bytes.clone()))));
    }
}

#[gpui::test]
fn a_picture_has_its_texts_and_its_width(cx: &mut TestAppContext) {
    use crate::picture_edit::Edit;
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::write(test.path("foto.png"), a_picture().bytes).unwrap();
    test.put("uno.md", "uno\n\n![](foto.png)\n\ndue");
    test.open("uno.md").select_picture().press("shift-f10");
    assert!(test.names("MenuItem").contains(&"Sostituisci da URL…".to_owned()), "{:?}", test.names("MenuItem"));
    assert_eq!(test.names("MenuItemRadio"), ["Larghezza ampia", "Larghezza piena"]);
    test.keys("escape");
    // From the button over the picture: one that is there is not replaced.
    test.click("picture-menu");
    assert_eq!(test.names("MenuItem"), ["Modifica immagine", "Modifica didascalia", "Modifica testo alternativo", "Elimina immagine"]);
    // The field is under the picture, with the keys already in it.
    test.click("menu-1").write("Il gatto");
    assert!(test.cx.debug_bounds("picture-text").is_some());
    test.keys("escape");
    assert!(test.cx.debug_bounds("picture-text").is_none());
    // Or in the panel, if it is there.
    test.window.update(test.cx, |this, cx| this.open_panel(Panel::Picture, cx));
    test.edit_picture(Edit::Alt).write("Un gatto");
    assert!(test.cx.debug_bounds("picture-text").is_none());
    test.wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "uno\n\n![Un gatto](foto.png)<!-- img:{\"caption\":\"Il gatto\"} -->\n\ndue");
    // Written one letter at a time, and undone together.
    for letter in ["!", "!", "!"] {
        test.write(letter);
    }
    test.window.update_in(test.cx, |this, window, cx| this.give_keys(window, cx));
    test.keys("mod-z").wait(2.1);
    assert!(!test.on_disk("uno.md").contains("gatto!"), "{}", test.on_disk("uno.md"));
    test.keys("shift-mod-z").wait(2.1);
    assert!(test.on_disk("uno.md").contains("Un gatto!!!"), "{}", test.on_disk("uno.md"));
    test.select_picture().edit_picture(Edit::Wide).wait(2.1);
    assert!(test.on_disk("uno.md").contains("\"widthPreset\":\"wide\""));
    // A step from there, and back to its own.
    test.click("picture-width−").wait(2.1);
    assert!(test.on_disk("uno.md").contains("\"width\":115") && !test.on_disk("uno.md").contains("Preset"), "{}", test.on_disk("uno.md"));
    test.click("picture-preset-2").wait(2.1);
    assert!(!test.on_disk("uno.md").contains("width"));
    // The texts go back too, in the panel as in the document.
    test.edit_picture(Edit::Delete).wait(2.1);
    assert!(!test.on_disk("uno.md").contains("foto"));
    assert!(test.cx.debug_bounds("picture-width−").is_none());
}

#[gpui::test]
fn a_picture_comes_from_the_web(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.serve_picture(Ok(a_picture().bytes));
    let ask = |test: &mut Test| {
        test.cx.dispatch_action(crate::picture_edit::InsertFromWeb);
        test.cx.run_until_parked();
    };
    ask(&mut test);
    // What is not an address is said, and nothing happens.
    test.write("gatto").keys("enter");
    assert_eq!(test.names("Alert"), ["Inserisci un URL http(s) valido"]);
    test.keys("mod-a").write("https://esempio.it/un%20gatto.php?x=1").keys("enter").wait(2.1);
    let text = test.on_disk("uno.md");
    assert!(text.starts_with("![](assets/") && text.ends_with("-un_gatto.png)\n\nuno"), "{text}");
    assert_eq!(std::fs::read_dir(test.path("assets")).unwrap().count(), 1);
    assert!(test.names("Dialog").is_empty());

    // Only its address.
    ask(&mut test);
    test.write("https://esempio.it/b.png").click("picture-keeps-1").click("picture-yes").wait(2.1);
    assert!(test.on_disk("uno.md").contains("![](https://esempio.it/b.png)"), "{}", test.on_disk("uno.md"));

    // A page is not a picture; who changes their mind leaves nothing.
    let before = test.on_disk("uno.md");
    test.serve_picture(Ok(b"<html><p>niente</p></html>".to_vec()));
    ask(&mut test);
    test.write("https://esempio.it/c.png").keys("enter");
    assert_eq!(test.names("Alert"), ["this is not a picture"]);
    test.keys("escape").wait(2.1);
    assert!(test.names("Dialog").is_empty());
    assert_eq!((test.on_disk("uno.md"), std::fs::read_dir(test.path("assets")).unwrap().count()), (before, 1));
}

#[gpui::test]
fn a_picture_that_was_put_off_leaves_nothing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.serve_picture(Ok(a_picture().bytes));
    test.cx.dispatch_action(crate::picture_edit::InsertFromWeb);
    test.cx.run_until_parked();
    test.write("https://esempio.it/a.png");
    // Asked, and closed before anything could come.
    test.window.update_in(test.cx, |this, _, cx| {
        let dialog = this.picture_dialog.as_ref().unwrap().0.clone();
        dialog.update(cx, |dialog, cx| {
            dialog.confirm(cx);
            cx.emit(crate::picture_dialog::Answer(None));
        });
    });
    test.wait(2.1);
    assert_eq!(test.on_disk("uno.md"), "uno");
    assert!(!folder.path().join("assets").exists());
}

#[gpui::test]
fn a_place_is_kept_for_a_picture_that_will_come(cx: &mut TestAppContext) {
    use crate::picture_edit::Edit;
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::write(test.path("foto.png"), a_picture().bytes).unwrap();
    test.put("uno.md", "uno");
    test.open("uno.md");
    test.cx.dispatch_action(crate::picture_edit::InsertPlaceholder);
    test.cx.run_until_parked();
    test.click("picture-size-2").click("imageInsert.widthPx").keys("mod-a").write("1050").click("picture-yes").wait(2.1);
    let text = test.on_disk("uno.md");
    assert!(text.contains("\"placeholder\":true,\"phWidth\":1050,\"phHeight\":1000"), "{text}");
    // Then the picture comes.
    test.select_picture().edit_picture(Edit::FromFile);
    let foto = PathBuf::from(test.path("foto.png"));
    test.cx.simulate_path_prompt_response(|_| Some(vec![foto]));
    test.wait(2.1);
    let text = test.on_disk("uno.md");
    assert!(text.contains("-foto.png)") && !text.contains("placeholder") && !text.contains("phWidth"), "{text}");
}

#[gpui::test]
fn a_picture_is_cut_beside_its_document(cx: &mut TestAppContext) {
    use crate::picture_edit::Edit;
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(200, 100).write_to(&mut png, image::ImageFormat::Png).unwrap();
    std::fs::write(test.path("foto.png"), png.into_inner()).unwrap();
    test.put("uno.md", "uno\n\n![Gatto](foto.png)\n\ndue");
    test.open("uno.md").select_picture().edit_picture(Edit::Cut);
    // Over the picture, and not in a dialog.
    assert_eq!((test.names("Dialog"), test.names("Group").contains(&"Area di ritaglio".to_owned())), (Vec::new(), true));
    let area = |test: &mut Test| test.window.read_with(test.cx, |this, cx| this.picture_dialog.as_ref().unwrap().0.read(cx).area());
    assert_eq!(area(&mut test), (0., 0., 200., 100.));
    // With the keys: smaller, then more to the right.
    test.keys("shift-left shift-left shift-up right alt-down");
    assert_eq!(area(&mut test), (10., 1., 180., 90.));
    // With the mouse, from the last corner.
    let corner = test.cx.debug_bounds("crop-handle-4").unwrap().center();
    let left = gpui::MouseButton::Left;
    test.cx.simulate_mouse_down(corner, left, Default::default());
    for by in [10., 40.] {
        test.cx.simulate_mouse_move(corner - gpui::point(gpui::px(by), gpui::px(by)), left, Default::default());
    }
    test.cx.simulate_mouse_up(corner - gpui::point(gpui::px(40.), gpui::px(40.)), left, Default::default());
    assert_eq!(area(&mut test), (10., 1., 140., 50.));
    test.keys("enter").wait(2.1);
    let text = test.on_disk("uno.md");
    let src = text.split(['(', ')']).nth(1).unwrap().to_owned();
    assert!(src.starts_with("assets/") && src.ends_with("-cropped-foto.png") && text.contains("![Gatto]"), "{text}");
    let new = image::open(folder.path().join(src)).unwrap();
    assert_eq!((new.width(), new.height()), (140, 50));
    // The one that was there stays.
    assert!(folder.path().join("foto.png").exists());
    assert_eq!(test.names("Dialog"), Vec::<String>::new());
}

#[gpui::test]
fn who_clicks_elsewhere_does_not_cut(cx: &mut TestAppContext) {
    use crate::picture_edit::Edit;
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let mut png = std::io::Cursor::new(Vec::new());
    image::DynamicImage::new_rgb8(200, 100).write_to(&mut png, image::ImageFormat::Png).unwrap();
    std::fs::write(test.path("foto.png"), png.into_inner()).unwrap();
    test.put("uno.md", "uno\n\n![Gatto](foto.png)\n\ndue");
    test.open("uno.md").select_picture().edit_picture(Edit::Cut);
    let picture = test.cx.debug_bounds("picture-cut").unwrap();
    assert_eq!(picture.size, gpui::size(gpui::px(200.), gpui::px(100.)));
    let outside = picture.bottom_left() + gpui::point(gpui::px(-20.), gpui::px(60.));
    test.cx.simulate_click(outside, Default::default());
    test.cx.run_until_parked();
    assert!(test.cx.debug_bounds("picture-cut").is_none());
    assert!(!folder.path().join("assets").exists());
    assert!(test.on_disk("uno.md").contains("foto.png"));
}

// The other devices.

/// A network without a network: the documents are real, and what the others do is told by hand.
struct Swarm {
    here: sync_core::DocumentStore,
    there: sync_core::DocumentStore,
    events: std::sync::Mutex<Option<futures::channel::mpsc::UnboundedSender<sync_core::SyncEvent>>>,
    asked: std::sync::Mutex<Vec<crate::sync::Go>>,
    /// What the next thing that is asked to the network waits for.
    slow: std::sync::Mutex<Option<futures::channel::oneshot::Receiver<()>>>,
}

impl crate::sync::Backend for Arc<Swarm> {
    fn go(&self, what: crate::sync::Go, events: futures::channel::mpsc::UnboundedSender<sync_core::SyncEvent>) -> futures::future::BoxFuture<'static, Result<Option<String>, String>> {
        self.asked.lock().unwrap().push(what.clone());
        let (swarm, slow) = (self.clone(), self.slow.lock().unwrap().take());
        Box::pin(async move {
            if let Some(slow) = slow {
                slow.await.ok();
            }
            swarm.goes(what, events)
        })
    }

    fn status(&self) -> Result<sync_core::SyncStatus, String> {
        let running = self.events.lock().unwrap().is_some();
        Ok(sync_core::SyncStatus { space_id: running.then(|| "spazio".into()), peer_count: 1, running })
    }

    fn upsert(&self, key: &str, text: &str) -> Result<(), String> {
        let changed = self.here.upsert_by_path(key, text)?;
        changed.map_or(Ok(()), |(_, bytes)| self.there.merge_remote(&bytes).map(drop))
    }

    fn use_vault(&self, folder: &str) -> Result<(), String> {
        self.here.use_vault(folder)
    }

    fn is_there(&self, folder: &str) -> bool {
        self.here.vault_is_there(folder).unwrap()
    }

    fn has_another(&self, folder: &str) -> Result<bool, String> {
        self.here.has_another_vault(folder)
    }

    fn forget(&self) -> Result<(), String> {
        self.here.forget_vault()
    }

    fn mirror(&self, key: &str, on_disk: Option<&str>, create: bool) -> Result<Option<sync_core::Mirrored>, String> {
        let mut file = self.here.mirror_by_path(key, on_disk, create)?;
        if let Some(bytes) = file.as_mut().and_then(|file| file.change.take()) {
            self.lands(&bytes)?;
        }
        Ok(file)
    }

    fn written(&self, file: &sync_core::Mirrored) -> Result<(), String> {
        self.here.file_written(&file.id, &file.heads)
    }

    fn moves(&self) -> Result<Vec<(String, String)>, String> {
        self.here.moves()
    }

    fn followed(&self, from: &str, to: Option<&str>) -> Result<(), String> {
        self.here.file_moved(from, to)
    }

    fn rename(&self, from: &str, to: &str) -> Result<(), String> {
        self.here.rename_path(from, to)?.iter().try_for_each(|(_, bytes)| self.lands(bytes))
    }

    fn delete(&self, key: &str) -> Result<(), String> {
        self.here.delete_by_path(key)?.iter().try_for_each(|meta| self.there.delete_document(&meta.id).map(drop))
    }

    fn rename_folder(&self, from: &str, to: &str) -> Result<(), String> {
        self.here.keys_in(from)?.iter().try_for_each(|key| self.rename(key, &format!("{to}{}", &key[from.len()..])))
    }

    fn delete_folder(&self, folder: &str) -> Result<(), String> {
        self.here.keys_in(folder)?.iter().try_for_each(|key| self.delete(key))
    }

    fn get(&self, key: &str) -> Result<Option<String>, String> {
        Ok(self.here.get_by_path(key)?.map(|data| data.content))
    }

    fn keys(&self) -> Result<Vec<String>, String> {
        Ok(self.here.list_files()?.into_iter().filter_map(|meta| meta.path).collect())
    }
}

impl Swarm {
    fn new(folder: &TempDir) -> Arc<Self> {
        let store = |name: &str| sync_core::DocumentStore::new(&folder.path().join(name)).unwrap();
        Arc::new(Self { here: store("here"), there: store("there"), events: Default::default(), asked: Default::default(), slow: Default::default() })
    }

    fn goes(&self, what: crate::sync::Go, events: futures::channel::mpsc::UnboundedSender<sync_core::SyncEvent>) -> Result<Option<String>, String> {
        use crate::sync::Go;
        let ticket = match what {
            Go::Join(ticket) if ticket == "storto" => return Err("invalid ticket".into()),
            Go::Join(ticket) => Some(ticket),
            Go::Create => Some("primo".into()),
            Go::Rotate => Some("secondo".into()),
            Go::Stop => None,
        };
        *self.events.lock().unwrap() = ticket.is_some().then_some(events);
        Ok(ticket)
    }

    fn tell(&self, event: sync_core::SyncEvent) {
        self.events.lock().unwrap().as_ref().unwrap().unbounded_send(event).unwrap();
    }

    fn arrives(&self, bytes: &[u8]) {
        let merged = self.here.merge_remote(bytes).unwrap();
        self.says(merged);
    }

    /// The other device takes a change, and writes its file.
    fn lands(&self, bytes: &[u8]) -> Result<(), String> {
        let Some((meta, from)) = self.there.merge_remote(bytes)? else { return Ok(()) };
        let Some(key) = meta.path else { return Ok(()) };
        if let Some(from) = from {
            self.there.file_moved(&from, Some(&key))?;
        }
        let file = self.there.mirror_by_path(&key, None, false)?;
        file.map_or(Ok(()), |file| self.there.file_written(&file.id, &file.heads))
    }

    /// The event of what was merged, that can come later.
    fn says(&self, merged: Option<(sync_core::DocumentMeta, Option<String>)>) {
        let Some((meta, from)) = merged else { return };
        if let (Some(from), Some(to)) = (from, meta.path.clone()) {
            self.tell(sync_core::SyncEvent::DocumentMoved { from, to });
        }
        self.tell(sync_core::SyncEvent::DocumentUpdated(meta));
    }

    /// Somebody writes on the other device.
    fn writes(&self, key: &str, text: &str) {
        self.arrives(&self.there.upsert_by_path(key, text).unwrap().unwrap().1);
    }

    fn renames(&self, from: &str, to: &str) {
        self.there.rename_path(from, to).unwrap().iter().for_each(|(_, bytes)| self.arrives(bytes));
    }

    fn deletes(&self, key: &str) {
        for meta in self.there.delete_by_path(key).unwrap() {
            self.here.delete_document(&meta.id).unwrap();
            self.tell(sync_core::SyncEvent::DocumentDeleted(meta));
        }
    }

    /// The settings and the like that the other device has.
    fn file_of_the_app(&self, key: &str) -> String {
        self.there.get_by_path(key).unwrap().unwrap_or_else(|| panic!("{key} was not sent")).content
    }

    /// The files of the vault that the other device has.
    fn has(&self) -> Vec<(String, String)> {
        let keys = self.there.list_files().unwrap().into_iter().filter_map(|meta| meta.path);
        let keys = keys.filter(|key| lettera_config::location::parse_key(key).is_none());
        let mut files: Vec<_> = keys.map(|key| (key.clone(), self.there.get_by_path(&key).unwrap().unwrap().content.trim_end().to_owned())).collect();
        files.sort();
        // Two devices can have made a document each for one file.
        files.dedup();
        files
    }
}

/// A window with a vault, whose files are on another device too.
fn synced<'a>(folder: &'a TempDir, cx: &'a mut TestAppContext) -> (Test<'a>, Arc<Swarm>) {
    std::fs::create_dir_all(folder.path().join("vault/a")).unwrap();
    std::fs::write(folder.path().join("vault/uno.md"), "uno").unwrap();
    std::fs::write(folder.path().join("vault/a/due.md"), "due").unwrap();
    let vault = folder.path().join("vault").to_string_lossy().into_owned();
    let swarm = Swarm::new(folder);
    let test = start(folder, Settings { vault_folder: vault, ..settings() }, cx);
    let backend = Arc::new(swarm.clone());
    test.cx.update(|_, cx| {
        crate::sync::follow(backend, cx);
        crate::sync::go(crate::sync::Go::Create, cx);
    });
    test.cx.run_until_parked();
    (test, swarm)
}

fn files(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|(key, text)| ((*key).to_owned(), (*text).to_owned())).collect()
}

#[gpui::test]
fn what_is_done_here_goes_to_the_other_devices(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    assert_eq!(swarm.has(), files(&[("a/due.md", "due"), ("uno.md", "uno")]));
    test.open("vault/uno.md").write("Ecco ").wait(3.);
    assert_eq!(swarm.has()[1].1, "Ecco uno");
    let rename = |test: &mut Test, from: &str, to: &str| {
        let (from, to) = (test.path(from), test.path(to));
        test.window.update_in(test.cx, |this, window, cx| this.relocate(from, to, ("fileMenu.moveFailed", String::new()), false, window, cx));
        test.cx.run_until_parked();
    };
    rename(&mut test, "vault/uno.md", "vault/tre.md");
    rename(&mut test, "vault/a", "vault/b");
    assert_eq!(swarm.has(), files(&[("b/due.md", "due"), ("tre.md", "Ecco uno")]));
    rename(&mut test, "vault/b", "fuori");
    assert_eq!(swarm.has(), files(&[("tre.md", "Ecco uno")]), "it is not of the vault any more");
    rename(&mut test, "fuori", "vault/c");
    assert_eq!(swarm.has(), files(&[("c/due.md", "due"), ("tre.md", "Ecco uno")]));
}

#[gpui::test]
fn what_another_device_does_is_done_here(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    test.open("vault/uno.md");
    swarm.writes("uno.md", "uno e mezzo");
    test.cx.run_until_parked();
    assert_eq!((test.on_disk("vault/uno.md"), test.shown(0)), ("uno e mezzo".into(), "uno e mezzo".into()));
    assert_eq!(test.notices(), ["Aggiornato da un altro dispositivo"]);
    swarm.writes("nuova/tre.md", "tre");
    test.cx.run_until_parked();
    assert_eq!(test.on_disk("vault/nuova/tre.md"), "tre");
    // The tab follows the file, and the old one does not stay.
    swarm.renames("uno.md", "altro/quattro.md");
    test.cx.run_until_parked();
    assert_eq!((test.tabs(0), test.on_disk("vault/altro/quattro.md")), (vec!["quattro".to_owned()], "uno e mezzo".into()));
    assert!(!folder.path().join("vault/uno.md").exists());
    swarm.deletes("altro/quattro.md");
    test.cx.run_until_parked();
    assert!(!folder.path().join("vault/altro/quattro.md").exists());
    assert!(test.tabs(0).is_empty());
    assert!(test.notices().contains(&"Spostato nel cestino".to_owned()));
}

#[gpui::test]
fn what_is_being_written_is_not_lost_for_another_device(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    test.open("vault/uno.md").write("Ecco ");
    swarm.writes("uno.md", "uno di là");
    test.cx.run_until_parked();
    assert_eq!((test.shown(0), test.tabs(0)), ("Ecco uno".into(), vec!["uno*".to_owned()]));
    assert_eq!(test.notices(), ["Modifiche in arrivo mentre stai scrivendo"]);
    test.remedy();
    assert_eq!((test.shown(0), test.tabs(0)), ("uno di là".into(), vec!["uno".to_owned()]));
    // And the file that goes away there stays open here, to be saved again.
    test.write("Mio ");
    swarm.deletes("uno.md");
    test.cx.run_until_parked();
    assert_eq!((test.shown(0), test.tabs(0)), ("uno di làMio ".into(), vec!["uno*".to_owned()]));
}

#[gpui::test]
fn what_comes_and_what_is_saved_do_not_wait_for_a_slow_network(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    test.open("vault/uno.md");
    let (done, slow) = futures::channel::oneshot::channel();
    *swarm.slow.lock().unwrap() = Some(slow);
    test.cx.update(|_, cx| crate::sync::go(crate::sync::Go::Rotate, cx));
    swarm.writes("a/due.md", "due, di là");
    test.write("Ecco ").wait(3.);
    assert_eq!((test.on_disk("vault/uno.md"), test.on_disk("vault/a/due.md")), ("Ecco uno".into(), "due, di là".into()));
    assert!(test.cx.update(|_, cx| cx.global::<crate::sync::Sync>().busy));
    done.send(()).unwrap();
    test.wait(1.);
    assert!(!test.cx.update(|_, cx| cx.global::<crate::sync::Sync>().busy));
    assert_eq!(swarm.has(), files(&[("a/due.md", "due, di là"), ("uno.md", "Ecco uno")]));
}

#[gpui::test]
fn another_vault_is_mixed_with_the_first_one_only_if_the_user_says_so(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    let choose = |test: &mut Test, name: &str| {
        std::fs::create_dir_all(folder.path().join(name)).unwrap();
        std::fs::write(folder.path().join(name).join("tre.md"), "tre").unwrap();
        let path = folder.path().join(name);
        test.cx.update(|_, cx| crate::settings_panel::choose_folder(|settings, path| settings.vault_folder = path, cx));
        test.cx.simulate_path_prompt_response(|_| Some(vec![path]));
        test.cx.run_until_parked();
    };
    let first = files(&[("a/due.md", "due"), ("uno.md", "uno")]);
    choose(&mut test, "altro");
    test.answer("Annulla").wait(6.);
    assert_eq!((test.settings_now().vault_folder, swarm.has()), (test.path("vault"), first.clone()));

    // Out of the space: the others keep what they have, and nothing of the first vault goes in the second one.
    choose(&mut test, "altro");
    test.answer("Scollegati dallo spazio").wait(6.);
    assert_eq!((test.settings_now().vault_folder, swarm.has()), (test.path("altro"), first));
    assert!(!folder.path().join("config/sync-ticket").exists());
    std::fs::write(folder.path().join("altro/quattro.md"), "quattro").unwrap();
    test.cx.update(|_, cx| crate::sync::go(crate::sync::Go::Create, cx));
    test.wait(6.);
    assert_eq!(std::fs::read_dir(folder.path().join("altro")).unwrap().count(), 2);
    assert_eq!(test.on_disk("vault/uno.md"), "uno", "its files stay");

    // Together.
    choose(&mut test, "terzo");
    test.answer("Unisci").wait(6.);
    assert_eq!(test.settings_now().vault_folder, test.path("terzo"));
    assert_eq!((test.on_disk("terzo/tre.md"), test.on_disk("terzo/quattro.md")), ("tre".into(), "quattro".into()));
    assert!(!folder.path().join("terzo/uno.md").exists(), "that vault was left");
}

#[gpui::test]
fn without_a_space_another_vault_is_chosen_without_questions(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    test.cx.update(|_, cx| crate::sync::go(crate::sync::Go::Stop, cx));
    test.cx.run_until_parked();
    let path = folder.path().join("altro");
    std::fs::create_dir_all(&path).unwrap();
    test.cx.update(|_, cx| crate::settings_panel::choose_folder(|settings, path| settings.vault_folder = path, cx));
    test.cx.simulate_path_prompt_response(|_| Some(vec![path]));
    test.cx.run_until_parked();
    assert!(!test.cx.has_pending_prompt());
    assert_eq!(test.settings_now().vault_folder, test.path("altro"));
    assert!(swarm.here.list_files().unwrap().iter().all(|file| file.path.as_deref().is_some_and(|key| key.starts_with(".lettera-config"))));
}

#[gpui::test]
fn the_empty_place_of_a_disk_is_not_filled(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    let (vault, away) = (folder.path().join("vault"), folder.path().join("via"));
    std::fs::rename(&vault, &away).unwrap();
    std::fs::create_dir(&vault).unwrap();
    test.wait(6.);
    swarm.writes("uno.md", "uno, di là");
    test.wait(6.);
    assert_eq!(std::fs::read_dir(&vault).unwrap().count(), 0);
    assert_eq!(swarm.has(), files(&[("a/due.md", "due"), ("uno.md", "uno, di là")]));
    std::fs::remove_dir(&vault).unwrap();
    std::fs::rename(&away, &vault).unwrap();
    test.wait(6.);
    assert_eq!((test.on_disk("vault/uno.md"), test.on_disk("vault/a/due.md")), ("uno, di là".into(), "due".into()));
}

#[gpui::test]
fn a_vault_that_is_not_there_waits(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    let (vault, away) = (folder.path().join("vault"), folder.path().join("via"));
    // The state is under a document.
    test.put("fuori.md", "");
    test.open("fuori.md");
    std::fs::rename(&vault, &away).unwrap();
    swarm.writes("uno.md", "di là, uno");
    swarm.renames("a/due.md", "due.md");
    test.cx.run_until_parked();
    assert!(!vault.exists(), "the folder of a disk that is away is not made");
    let paused = "Sincronizzazione in pausa: il vault non è raggiungibile su questo dispositivo";
    assert!(test.spoken().contains(paused));
    test.wait(6.);
    assert_eq!(swarm.has(), files(&[("due.md", "due"), ("uno.md", "di là, uno")]), "nothing is deleted there");
    // Someone changed it where nothing is synchronized.
    std::fs::write(away.join("uno.md"), "uno sul disco").unwrap();
    std::fs::rename(&away, &vault).unwrap();
    test.wait(6.);
    assert_eq!((test.on_disk("vault/uno.md"), test.on_disk("vault/due.md")), ("di là, uno sul disco".into(), "due".into()));
    assert!(!vault.join("a/due.md").exists());
    let versions = std::fs::read_dir(vault.join(".lettera/history")).unwrap().flatten();
    let kept: Vec<_> = versions.flat_map(|of| std::fs::read_dir(of.path()).unwrap().flatten()).map(|file| std::fs::read_to_string(file.path()).unwrap()).collect();
    assert_eq!(kept, ["uno sul disco"]);
    assert_eq!(swarm.has()[1].1, "di là, uno sul disco");
    assert!(!test.spoken().contains(paused));
}

#[gpui::test]
fn what_this_app_would_not_send_is_not_taken(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (test, swarm) = synced(&folder, cx);
    for key in [".lettera/history/x.md", "programma.sh"] {
        swarm.writes(key, "no");
    }
    test.cx.run_until_parked();
    assert!(!folder.path().join("vault/.lettera/history/x.md").exists());
    assert!(!folder.path().join("vault/programma.sh").exists());
}

#[gpui::test]
fn the_settings_and_the_words_travel_too(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    let key = |file| lettera_config::location::sync_key(lettera_config::location::ConfigLocation::App, file);
    use lettera_config::location::ConfigFile;
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.daily_word_goal = 700.));
    test.cx.run_until_parked();
    let sent = swarm.file_of_the_app(&key(ConfigFile::Settings));
    assert!(sent.contains("\"dailyWordGoal\": 700") && !sent.contains("vaultFolder"));
    // One of another version says also where its backups go.
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.backup_folder = "/copie".into()));
    test.cx.run_until_parked();
    swarm.writes(&key(ConfigFile::Settings), &sent.replace("700", "900").replacen('{', r#"{"backupFolder": "","#, 1));
    swarm.writes(&key(ConfigFile::Snippets), r#"[{"id": "a", "trigger": ";ciao", "content": "Ciao!"}]"#);
    test.cx.run_until_parked();
    let now = test.settings_now();
    assert_eq!((now.daily_word_goal, now.vault_folder), (900., test.path("vault")));
    assert_eq!(now.backup_folder, "/copie");
    assert_eq!(test.cx.update(|_, cx| cx.global::<Environment>().snippets[0].trigger.clone()), ";ciao");

    // Each device has its own count of a day.
    test.open("vault/uno.md").write("tre parole nuove ").wait(3.);
    test.cx.update(|_, cx| crate::writing::keep(None, cx));
    test.cx.run_until_parked();
    let stats = key(ConfigFile::WritingStats);
    let sent = swarm.file_of_the_app(&stats);
    let device = test.on_disk("config/device-id");
    assert!(sent.contains(&device));
    let words = |test: &mut Test| test.cx.update(|_, cx| cx.global::<crate::writing::Writing>().words_today());
    let mine = words(&mut test);
    assert!(mine > 0);
    let mut both: serde_json::Value = serde_json::from_str(&sent).unwrap();
    let day = &mut both["daily"][0];
    day["byDevice"]["altro"] = day["byDevice"][&device].clone();
    day["wordsWritten"] = (2 * mine).into();
    swarm.writes(&stats, &both.to_string());
    test.cx.run_until_parked();
    assert_eq!(words(&mut test), 2 * mine);
}

#[gpui::test]
fn the_space_is_made_joined_changed_and_left_in_the_settings(cx: &mut TestAppContext) {
    use crate::sync::{Go, Sync};
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("config")).unwrap();
    std::fs::write(folder.path().join("config/sync-ticket"), "di prima\n").unwrap();
    let swarm = Swarm::new(&folder);
    let mut test = start(&folder, settings(), cx);
    let backend = Arc::new(swarm.clone());
    test.cx.update(|_, cx| crate::sync::follow(backend, cx));
    test.cx.run_until_parked();
    assert_eq!(*swarm.asked.lock().unwrap(), [Go::Join("di prima".into())], "the space of the last time");
    // Only its row, to have all of it in sight.
    test.keys("mod-,");
    test.search_settings("p2p");
    assert!(test.spoken().contains("Scegli prima una cartella vault"));
    test.click("sync-copy");
    assert_eq!(test.cx.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("spazio"));
    test.click("sync-rotate");
    assert_eq!(swarm.asked.lock().unwrap().len(), 1, "it asks first");
    test.click("sync-rotate");
    assert_eq!(test.on_disk("config/sync-ticket"), "secondo");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(test.path("config/sync-ticket")).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600, "who has it can read all");
    }
    // After the two buttons above it.
    test.keys("tab tab tab").press("enter");
    assert!(!folder.path().join("config/sync-ticket").exists());
    assert!(test.cx.update(|_, cx| !cx.global::<Sync>().status.running));
    test.click("sync-way-1").click("sync-ticket").write("storto").click("sync-join");
    assert!(test.spoken().contains("invalid ticket"));
    test.keys("mod-a").click("sync-ticket").keys("mod-a").write("buono").press("enter");
    assert_eq!(test.on_disk("config/sync-ticket"), "buono");
    let asked = [Go::Join("di prima".into()), Go::Rotate, Go::Stop, Go::Join("storto".into()), Go::Join("buono".into())];
    assert_eq!(*swarm.asked.lock().unwrap(), asked);
}

// The window as one sheet.

#[gpui::test]
fn the_bars_line_up_with_the_edges_of_the_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    let width = test.cx.update(|window, _| window.viewport_size().width);
    let inset = gpui::px(crate::ui::INSET);
    let at = |test: &mut Test, name: &'static str| test.cx.debug_bounds(name).unwrap_or_else(|| panic!("{name} is not there"));
    assert_eq!(at(&mut test, "status-start").left(), inset);
    assert_eq!(width - at(&mut test, "status-end").right(), inset);
    // The name of a button is where a plain text would be: the lines are as far from each side.
    let (sounds, place) = (at(&mut test, "sounds"), at(&mut test, "place"));
    assert_eq!(sounds.left() - place.right(), gpui::px(2. * 12. + 1. - 2. * 6.));
    assert_eq!(sounds.center().y, at(&mut test, "status-end").center().y);
    // The sidebar is as tall as the window: the bar is beside it.
    drop(test);
    let mut test = tree(&folder, &[("a.md", "a")], cx);
    test.open("libro/a.md");
    let (bar, sidebar) = (at(&mut test, "status-start"), at(&mut test, "side"));
    assert_eq!(bar.left() - sidebar.right(), inset);
}

#[gpui::test]
fn the_bar_changes_the_goal_the_text_and_the_way_of_writing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    // The goal, that one can leave as it is.
    test.click("set-goal").write("300").keys("escape").write("a ").wait(1.);
    assert_eq!(test.settings_now().daily_word_goal, 0.);
    test.click("set-goal").write("1.200").keys("enter").write("b ").wait(1.);
    assert_eq!(test.settings_now().daily_word_goal, 1200.);
    test.click("set-goal").write("zero").click("goal-set");
    assert_eq!(test.settings_now().daily_word_goal, 1200.);
    test.click("set-goal").write("90").click("goal-set");
    assert_eq!(test.settings_now().daily_word_goal, 90.);
    // What was written is counted, and saved.
    assert!(test.names("Label").contains(&"Parole scritte in questa sessione: +2".to_owned()), "{:?}", test.names("Label"));
    let said = |test: &mut Test| test.names("Status").into_iter().find(|text| text.contains("alvat"));
    assert_eq!(said(&mut test).as_deref(), Some("Non salvato"));
    test.wait(2.1);
    assert_eq!(said(&mut test).as_deref(), Some("Salvato"));
    test.wait(2.1);
    assert_eq!(said(&mut test), None);
    // The size of the text.
    test.click("zoom-in").click("zoom-in").click("zoom-out");
    assert_eq!(test.settings_now().editor_zoom, 1.1);
    test.click("zoom");
    assert_eq!(test.settings_now().editor_zoom, 1.);
    // A menu is above its button, and ends where it does.
    test.click("mode");
    let bounds = |test: &mut Test, name: &'static str| test.cx.debug_bounds(name).unwrap();
    let (button, last) = (bounds(&mut test, "mode"), bounds(&mut test, "menu-4"));
    assert!(last.bottom() < button.top() && (last.right() - button.right()).abs() <= gpui::px(1.), "{last:?} {button:?}");
    test.keys("escape");
    // The cards, and then the button is not there.
    test.click("cards");
    assert!(test.window.read_with(test.cx, |this, _| this.panes.active().unwrap().kind == lettera_workspace::panes::Kind::Cards));
    assert!(test.cx.debug_bounds("cards").is_none());
}

#[gpui::test]
fn the_first_keys_are_in_the_new_sheet(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let config = folder.path().join("config");
    cx.update(|cx| prepare(Environment::new(config, settings()), cx));
    let (window, cx) = cx.add_window_view(|window, cx| {
        let mut this = LetteraWindow::new(window, cx);
        this.start(Start::New, window, cx);
        this
    });
    // At once: nothing waits for a page that has to load.
    cx.simulate_input("subito");
    let mut test = whole(window, cx, &folder);
    assert_eq!((test.shown(0), test.tabs(0).len()), ("subito".into(), 1));
}

/// Today's app lost the last ones: the web view made its pages before it knew the printer.
#[cfg(target_os = "macos")]
#[gpui::test]
fn every_page_goes_to_the_printer(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let paragraph = "Una riga di testo che si ripete per riempire le pagine. ".repeat(12);
    test.put("lungo.md", &format!("{}\n\nULTIMA", vec![paragraph.as_str(); 60].join("\n\n")));
    test.open("lungo.md").keys("mod-p");
    test.cx.run_until_parked();
    let printed = test.cx.update(|_, cx| std::mem::take(&mut cx.default_global::<crate::print::Printed>().0));
    let (count, last) = crate::print::read(&printed[0].1).unwrap();
    assert!(count > 5, "{count}");
    assert!(last.contains("ULTIMA"), "{last}");
}

/// Without `%F` a file manager could not give the file that was clicked, and with another class the window would not
/// have its icon.
#[test]
fn the_entry_of_linux_opens_the_same_files_as_today() {
    let entry = include_str!("../linux/lettera.desktop");
    let line = |entry: &'static str, key: &str| entry.lines().find_map(|line| line.strip_prefix(key)).unwrap();
    assert_eq!(line(entry, "Exec="), format!("{} %F", crate::PROGRAM));
    assert_eq!((line(entry, "StartupWMClass="), line(entry, "Icon=")), (crate::PROGRAM, crate::PROGRAM));
    let types: Vec<_> = line(entry, "MimeType=").split(';').collect();
    for wanted in ["text/markdown", "text/plain", "text/x-python", "text/rust", "application/json"] {
        assert!(types.contains(&wanted), "{wanted}");
    }
    for unwanted in ["text/html", "image/svg+xml", "text/csv", "application/rtf"] {
        assert!(!types.contains(&unwanted), "{unwanted}");
    }
    let today = include_str!("../../../src-tauri/linux/lettera.desktop");
    assert_eq!(line(entry, "MimeType="), line(today, "MimeType="));
}

/// As at the first connection: each device has its own file with that name.
#[gpui::test]
fn a_file_that_both_devices_had_is_kept_with_another_name(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("vault")).unwrap();
    std::fs::write(folder.path().join("vault/uno.md"), "di qua").unwrap();
    std::fs::write(folder.path().join("vault/due.md"), "uguale").unwrap();
    let swarm = Swarm::new(&folder);
    let sent: Vec<_> = [("uno.md", "di là"), ("due.md", "uguale")].map(|(key, text)| swarm.there.upsert_by_path(key, text).unwrap().unwrap().1).into();
    std::thread::sleep(std::time::Duration::from_millis(2));
    let vault = folder.path().join("vault").to_string_lossy().into_owned();
    let mut test = start(&folder, Settings { vault_folder: vault, ..settings() }, cx);
    let backend = Arc::new(swarm.clone());
    test.cx.update(|_, cx| {
        crate::sync::follow(backend, cx);
        crate::sync::go(crate::sync::Go::Join("spazio".into()), cx);
    });
    test.cx.run_until_parked();
    test.open("vault/uno.md");
    sent.iter().for_each(|bytes| swarm.arrives(bytes));
    test.cx.run_until_parked();
    assert_eq!((test.on_disk("vault/uno.md"), test.shown(0)), ("di là".into(), "di là".into()));
    assert_eq!(test.on_disk("vault/uno (copia).md"), "di qua");
    assert!(!folder.path().join("vault/due (copia).md").exists(), "they are the same");
    assert_eq!(swarm.has(), files(&[("due.md", "uguale"), ("uno (copia).md", "di qua"), ("uno.md", "di là")]));
    assert!(test.notices().contains(&"Copia tenuta da parte".to_owned()));
}

#[gpui::test]
fn a_save_and_a_change_that_comes_are_both_kept(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    test.open("vault/uno.md");
    // It is in the document, and the app is not told yet, when the user saves.
    let bytes = swarm.there.upsert_by_path("uno.md", "uno, di là").unwrap().unwrap().1;
    let merged = swarm.here.merge_remote(&bytes).unwrap();
    test.write("Mio ").wait(3.);
    assert_eq!(swarm.has()[1].1, "Mio uno, di là", "what was written there is not deleted");
    swarm.says(merged);
    test.cx.run_until_parked();
    assert_eq!((test.on_disk("vault/uno.md"), test.shown(0)), ("Mio uno, di là".into(), "Mio uno, di là".into()));

    // The same with a file that has another place there.
    let bytes = swarm.there.rename_path("uno.md", "tre.md").unwrap().remove(0).1;
    let merged = swarm.here.merge_remote(&bytes).unwrap();
    test.write("E poi ").wait(3.);
    swarm.says(merged);
    test.cx.run_until_parked();
    assert!(test.on_disk("vault/tre.md").contains("E poi "));
    assert!(!folder.path().join("vault/uno.md").exists());
    assert_eq!(swarm.has().iter().map(|(key, _)| key.as_str()).collect::<Vec<_>>(), ["a/due.md", "tre.md"]);
}

#[gpui::test]
fn the_files_of_another_vault_are_not_written_over(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    std::fs::create_dir_all(folder.path().join("altro")).unwrap();
    std::fs::write(folder.path().join("altro/uno.md"), "tutt'altro").unwrap();
    let other = test.path("altro");
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.vault_folder = other));
    // Before the app has looked at the new one.
    test.open("altro/uno.md").write("Oggi ").wait(1.);
    assert_eq!(swarm.has()[1].1, "uno", "what is saved here is not a change to the other");
    // It was for the first one.
    swarm.deletes("a/due.md");
    test.wait(6.);
    assert_eq!((test.on_disk("altro/uno.md"), test.on_disk("altro/uno (copia).md")), ("uno".into(), "Oggi tutt'altro".into()));
    assert_eq!(swarm.has(), files(&[("uno (copia).md", "Oggi tutt'altro"), ("uno.md", "uno")]));
}

#[cfg(unix)]
#[gpui::test]
fn another_device_does_not_write_out_of_the_vault(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (test, swarm) = synced(&folder, cx);
    std::fs::create_dir_all(folder.path().join("fuori")).unwrap();
    std::os::unix::fs::symlink(folder.path().join("fuori"), folder.path().join("vault/link")).unwrap();
    swarm.writes("link/x.md", "no");
    swarm.writes(".Lettera/history/x.md", "no");
    test.cx.run_until_parked();
    assert!(!folder.path().join("fuori/x.md").exists());
    assert!(!folder.path().join("vault/.Lettera/history/x.md").exists());
}

#[gpui::test]
fn the_grip_of_a_block_opens_what_it_can_become(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno\n\ndue");
    test.open("uno.md");
    let grip = |test: &mut Test| {
        let view = test.window.update_in(test.cx, |this, window, cx| this.active_view(window, cx)).unwrap();
        let second = view.update_in(test.cx, |view, window, _| view.atom_bounds(6, window)).unwrap().center();
        test.cx.simulate_mouse_move(second, None, gpui::Modifiers::default());
        test.cx.run_until_parked();
        view.read_with(test.cx, |view, _| view.sign_center())
    };
    let at = grip(&mut test).unwrap();
    test.cx.simulate_click(at, gpui::Modifiers::default());
    test.cx.run_until_parked();
    assert!(test.spoken().contains("Trasforma in"), "{}", test.spoken());
    test.keys("down down enter").wait(3.);
    assert_eq!(test.on_disk("uno.md").trim(), "uno\n\n## due");
    // On the page alone there is only the text.
    test.window.update_in(test.cx, |this, window, cx| this.set_mode(crate::modes::Mode::Page, window, cx));
    test.cx.run_until_parked();
    assert_eq!(grip(&mut test), None);
}

/// On a disk that makes no difference between capitals, two files of the others are one here.
#[cfg(target_os = "macos")]
#[gpui::test]
fn a_name_that_is_almost_the_same_is_of_another_file(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (test, swarm) = synced(&folder, cx);
    for text in ["un altro", "un altro ancora"] {
        swarm.writes("Uno.md", text);
        test.cx.run_until_parked();
    }
    assert_eq!(test.on_disk("vault/uno.md"), "uno");
    assert_eq!(test.on_disk("vault/.lettera/pending/Uno.md"), "un altro ancora");
    assert!(!folder.path().join("vault/Uno (copia).md").exists());
    let all = [("Uno.md", "un altro ancora"), ("a/due.md", "due"), ("uno.md", "uno")];
    assert_eq!(swarm.has(), files(&all));
}

#[cfg(unix)]
#[gpui::test]
fn a_file_that_cannot_be_written_does_not_make_copies(cx: &mut TestAppContext) {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(folder.path().join("vault")).unwrap();
    let file = folder.path().join("vault/uno.md");
    std::fs::write(&file, "di qua").unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).unwrap();
    let swarm = Swarm::new(&folder);
    let sent = swarm.there.upsert_by_path("uno.md", "di là").unwrap().unwrap().1;
    let vault = folder.path().join("vault").to_string_lossy().into_owned();
    let test = start(&folder, Settings { vault_folder: vault, ..settings() }, cx);
    swarm.here.merge_remote(&sent).unwrap();
    let backend = Arc::new(swarm.clone());
    test.cx.update(|_, cx| {
        crate::sync::follow(backend, cx);
        crate::sync::go(crate::sync::Go::Join("spazio".into()), cx);
    });
    test.cx.run_until_parked();
    swarm.writes("uno.md", "di là, ancora");
    test.cx.run_until_parked();
    assert_eq!(test.on_disk("vault/uno.md"), "di qua");
    assert!(!folder.path().join("vault/uno (copia).md").exists());
    assert_eq!(swarm.has(), files(&[("uno.md", "di là, ancora")]));
}

/// The disk of the vault was away, or the app was closed, when a file was moved there.
#[gpui::test]
fn a_file_that_was_moved_while_nobody_looked_goes_there(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    let change = |cx: &mut gpui::VisualTestContext, what| cx.update(|_, cx| crate::sync::go(what, cx));
    change(test.cx, crate::sync::Go::Stop);
    test.cx.run_until_parked();
    for (_, bytes) in swarm.there.rename_path("uno.md", "tre.md").unwrap() {
        swarm.here.merge_remote(&bytes).unwrap();
    }
    change(test.cx, crate::sync::Go::Join("spazio".into()));
    test.wait(6.);
    assert_eq!(test.on_disk("vault/tre.md"), "uno");
    assert!(!folder.path().join("vault/uno.md").exists());
    assert_eq!(swarm.has(), files(&[("a/due.md", "due"), ("tre.md", "uno")]));
}

/// The change and the deletion were waiting together.
#[gpui::test]
fn a_file_that_was_changed_and_then_deleted_stays_deleted(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (test, swarm) = synced(&folder, cx);
    let bytes = swarm.there.upsert_by_path("uno.md", "uno, di là").unwrap().unwrap().1;
    let merged = swarm.here.merge_remote(&bytes).unwrap();
    let meta = swarm.there.delete_by_path("uno.md").unwrap().remove(0);
    swarm.here.delete_document(&meta.id).unwrap();
    swarm.says(merged);
    swarm.tell(sync_core::SyncEvent::DocumentDeleted(meta));
    test.cx.run_until_parked();
    assert!(!folder.path().join("vault/uno.md").exists());
    assert_eq!(swarm.has(), files(&[("a/due.md", "due")]));
}

/// Two people write in the same file, and one goes over the other: nothing is gone for good.
#[gpui::test]
fn what_is_overwritten_can_be_had_back(cx: &mut TestAppContext) {
    for answer in ["Sovrascrivi", "Annulla"] {
        let folder = tempfile::tempdir().unwrap();
        let (mut test, swarm) = synced(&folder, cx);
        test.open("vault/uno.md").write("Mio ");
        swarm.writes("uno.md", "uno, di là");
        test.wait(2.1);
        test.answer(answer);
        // After "Annulla" the next save goes over it without asking again.
        test.write("e ").wait(2.1);
        assert_eq!(test.on_disk("vault/uno.md"), "Mio e uno");
        let kept = std::fs::read_dir(folder.path().join("vault/.lettera/history/uno.md")).unwrap();
        let kept: Vec<_> = kept.map(|entry| std::fs::read_to_string(entry.unwrap().path()).unwrap()).collect();
        assert!(kept.contains(&"uno, di là".to_owned()), "{answer}: {kept:?}");
    }
}

/// The disk of a Mac makes no difference between `Capitoli` and `capitoli`, but the keys do.
#[cfg(target_os = "macos")]
#[gpui::test]
fn a_folder_that_changes_its_capitals_elsewhere_changes_them_here(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    swarm.writes("Capitoli/uno.md", "uno");
    swarm.writes("Capitoli/due.md", "due");
    test.wait(0.1);
    swarm.renames("Capitoli/uno.md", "capitoli/uno.md");
    swarm.renames("Capitoli/due.md", "capitoli/due.md");
    test.wait(0.1);
    let names = std::fs::read_dir(folder.path().join("vault")).unwrap().map(|entry| entry.unwrap().file_name());
    let names: Vec<_> = names.filter_map(|name| name.into_string().ok()).collect();
    assert!(names.contains(&"capitoli".to_owned()) && !names.contains(&"Capitoli".to_owned()), "{names:?}");
    swarm.writes("capitoli/uno.md", "uno, di là");
    test.wait(0.1);
    assert_eq!(test.on_disk("vault/capitoli/uno.md"), "uno, di là");
    assert_eq!(test.on_disk("vault/capitoli/due.md"), "due");
}

#[gpui::test]
fn what_todays_app_had_without_a_file_is_opened(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let config = folder.path().join("config");
    std::fs::create_dir_all(&config).unwrap();
    let drafts = serde_json::json!({ "version": 1, "documents": [
        { "title": "Lettera", "content": "<p>Caro <strong>Ugo</strong>, è tardi</p>", "frontmatter": "---\nautore: io\n---" },
        { "title": "Sorgente", "content": "# Uno\n\ndue", "kind": "code", "codeLanguage": "markdown" },
        { "title": "prova", "content": "a <b>\n  c", "kind": "code", "codeLanguage": "python" },
        { "title": "senza testo" },
    ]});
    std::fs::write(config.join("drafts.json"), drafts.to_string()).unwrap();
    let copies = || {
        let files = std::fs::read_dir(config.join("recovery")).unwrap().map(|file| file.unwrap().path());
        let mut texts: Vec<_> = files.map(|file| std::fs::read_to_string(file).unwrap()).collect();
        texts.sort();
        texts
    };
    let mut test = start(&folder, settings(), cx);
    assert_eq!(test.tabs(0), ["Lettera*", "Sorgente*", "prova*"]);
    assert_eq!(copies(), ["# Uno\n\ndue", "---\nautore: io\n---\n\nCaro **Ugo**, è tardi", "a <b>\n  c"]);
    assert!(!config.join("drafts.json").exists() && config.join("drafts.json.old").exists());
    // They come back once.
    test.window.update(test.cx, |this, cx| this.rescue(cx));
    let mut test = start(&folder, settings(), cx);
    assert_eq!(test.tabs(0).len(), 3);
}

#[gpui::test]
fn a_file_of_todays_app_that_cannot_be_read_stays(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("config/drafts.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "{\"documents\": [{\"title\": \"uno\"").unwrap();
    let mut test = start(&folder, settings(), cx);
    assert!(test.tabs(0).is_empty() && file.exists());
}

#[test]
fn the_settings_of_todays_app_are_taken_once() {
    let folder = tempfile::tempdir().unwrap();
    let (today, new) = (folder.path().join("oggi"), folder.path().join("nuova"));
    let take = || crate::environment::take_over(&today, &new).unwrap();
    take();
    assert!(!new.exists(), "there is nothing to take");
    std::fs::create_dir_all(today.join("locales")).unwrap();
    let files = [
        ("lettera-settings.json", r#"{"vaultFolder": "/vault", "dailyWordGoal": 700}"#),
        ("snippets.json", r#"[{"id": "1", "trigger": ";c", "content": "ciao"}]"#),
        ("locales/sc.json", "{}"),
        ("session.json", "{}"),
    ];
    for (name, text) in files {
        std::fs::write(today.join(name), text).unwrap();
    }
    take();
    for (name, text) in &files[..3] {
        assert_eq!(std::fs::read_to_string(new.join(name)).unwrap(), *text);
        assert!(today.join(name).exists());
    }
    assert!(!new.join("session.json").exists());
    let environment = crate::Environment::load(new.clone());
    assert_eq!((environment.settings.daily_word_goal, environment.snippets.len()), (700., 1));
    // From here on each has its own.
    std::fs::write(today.join("snippets.json"), "[]").unwrap();
    std::fs::remove_file(new.join("snippets.json")).unwrap();
    take();
    assert!(!new.join("snippets.json").exists());
}

#[test]
fn the_settings_that_todays_app_keeps_in_a_vault_become_of_the_new_one() {
    let folder = tempfile::tempdir().unwrap();
    let (today, new, vault) = (folder.path().join("oggi"), folder.path().join("nuova"), folder.path().join("vault"));
    std::fs::create_dir_all(vault.join(".lettera")).unwrap();
    std::fs::create_dir_all(&today).unwrap();
    let machine = serde_json::json!({ "vaultFolder": vault, "configLocation": "vault", "dailyWordGoal": 1 });
    std::fs::write(today.join("lettera-settings.json"), machine.to_string()).unwrap();
    std::fs::write(today.join("settings.json"), r#"{"dailyWordGoal": 2}"#).unwrap();
    std::fs::write(vault.join(".lettera/settings.json"), r#"{"dailyWordGoal": 3}"#).unwrap();
    crate::environment::take_over(&today, &new).unwrap();
    let mut environment = Environment::load(new.clone());
    assert_eq!(environment.settings.daily_word_goal, 3.);
    assert_eq!(environment.settings.vault_folder, vault.to_string_lossy());
    environment.change(|settings| settings.daily_word_goal = 4.);
    assert!(environment.save());
    assert_eq!(std::fs::read_to_string(vault.join(".lettera/settings.json")).unwrap(), r#"{"dailyWordGoal": 3}"#);
}

#[gpui::test]
fn the_settings_can_live_in_the_vault(cx: &mut TestAppContext) {
    use lettera_config::location::ConfigLocation::{App, Vault};
    let folder = tempfile::tempdir().unwrap();
    let vault = |name: &str| folder.path().join(name).to_string_lossy().into_owned();
    for name in ["uno", "due/.lettera", "tre"] {
        std::fs::create_dir_all(folder.path().join(name)).unwrap();
    }
    let two = r#"{"dailyWordGoal": 222, "language": "it"}"#;
    std::fs::write(folder.path().join("due/.lettera/settings.json"), two).unwrap();
    std::fs::write(folder.path().join("due/.lettera/snippets.json"), r#"[{"id": "a", "trigger": ";due", "content": "Due"}]"#).unwrap();
    let mut test = start(&folder, Settings { vault_folder: vault("uno"), ..settings() }, cx);
    let change = |test: &mut Test, change: fn(&mut Settings)| {
        test.cx.update(|_, cx| crate::settings_panel::change(cx, change));
        test.cx.run_until_parked();
    };
    let goal = |test: &Test, file: &str| {
        let file: serde_json::Value = serde_json::from_str(&test.on_disk(file)).unwrap();
        assert!(file.get("vaultFolder").is_none() && file.get("configLocation").is_none());
        file["dailyWordGoal"].as_f64().unwrap()
    };
    change(&mut test, |settings| settings.daily_word_goal = 111.);
    test.cx.update(|_, cx| crate::settings_panel::open(Some(crate::settings_panel::Section::Data), cx));
    test.follow();

    // Who asks for it brings the settings there, and the old ones stay.
    change(&mut test, |settings| settings.config_location = Vault);
    assert!(test.spoken().contains("Impostazioni spostate nella nuova sede"));
    change(&mut test, |settings| settings.daily_word_goal = 112.);
    assert_eq!((goal(&test, "uno/.lettera/settings.json"), goal(&test, "config/settings.json")), (112., 111.));
    assert!(test.on_disk("uno/.lettera/snippets.json").starts_with('['));

    // Another vault has its own.
    let to = vault("due");
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.vault_folder = to));
    let trigger = |test: &mut Test| test.cx.update(|_, cx| cx.global::<Environment>().snippets.first().map(|snippet| snippet.trigger.clone()));
    assert_eq!((test.settings_now().daily_word_goal, trigger(&mut test).as_deref()), (222., Some(";due")));
    assert_eq!(goal(&test, "uno/.lettera/settings.json"), 112.);
    // One that has none begins with those of now.
    let to = vault("tre");
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.vault_folder = to));
    assert_eq!((goal(&test, "tre/.lettera/settings.json"), test.on_disk("tre/.lettera/snippets.json").contains(";due")), (222., true));
    change(&mut test, |settings| settings.daily_word_goal = 333.);

    // They are found again, also if the disk was away: what is done without it does not go over them.
    let config = folder.path().join("config");
    assert_eq!(Environment::load(config.clone()).settings.daily_word_goal, 333.);
    std::fs::rename(vault("tre"), vault("via")).unwrap();
    let mut alone = Environment::load(config.clone());
    assert_eq!((alone.settings.daily_word_goal, alone.settings.config_location), (333., Vault));
    alone.change(|settings| settings.daily_word_goal = 1.);
    assert!(alone.save() && !folder.path().join("tre").exists());
    std::fs::rename(vault("via"), vault("tre")).unwrap();
    alone.change(|settings| settings.daily_word_goal = 2.);
    assert!(alone.save() && alone.save_snippets());
    assert_eq!(goal(&test, "tre/.lettera/settings.json"), 333.);
    assert_eq!(Environment::load(config).settings.daily_word_goal, 333.);

    change(&mut test, |settings| settings.config_location = App);
    assert_eq!(goal(&test, "config/settings.json"), 333.);
}

#[gpui::test]
fn the_words_of_a_day_follow_the_settings_and_are_not_lost(cx: &mut TestAppContext) {
    use lettera_config::location::ConfigLocation::Vault;
    let folder = tempfile::tempdir().unwrap();
    let vault = folder.path().join("vault");
    std::fs::create_dir_all(vault.join(".lettera")).unwrap();
    let mut test = start(&folder, Settings { vault_folder: vault.to_string_lossy().into_owned(), ..settings() }, cx);
    test.put("uno.md", "");
    test.open("uno.md").write("tre parole nuove ").wait(3.);
    test.cx.update(|_, cx| crate::writing::keep(None, cx));
    let words = |test: &mut Test| test.cx.update(|_, cx| cx.global::<crate::writing::Writing>().words_today());
    let mine = words(&mut test);
    assert!(mine > 0);
    // The vault has the count of another device.
    let mut there: serde_json::Value = serde_json::from_str(&test.on_disk("config/writing-stats.json")).unwrap();
    let day = &mut there["daily"][0];
    day["byDevice"] = serde_json::json!({ "altro": day["byDevice"][test.on_disk("config/device-id")] });
    std::fs::write(vault.join(".lettera/writing-stats.json"), there.to_string()).unwrap();
    test.cx.update(|_, cx| crate::settings_panel::change(cx, |settings| settings.config_location = Vault));
    assert_eq!(words(&mut test), 2 * mine);
    assert!(test.on_disk("vault/.lettera/writing-stats.json").contains("altro"));
    assert!(!test.on_disk("config/writing-stats.json").contains("altro"));
}

#[gpui::test]
fn the_settings_of_a_vault_travel_with_it(cx: &mut TestAppContext) {
    use lettera_config::location::{ConfigFile, ConfigLocation, sync_key};
    let folder = tempfile::tempdir().unwrap();
    let (mut test, swarm) = synced(&folder, cx);
    test.cx.update(|_, cx| {
        crate::settings_panel::change(cx, |settings| (settings.config_location, settings.daily_word_goal) = (ConfigLocation::Vault, 700.));
    });
    test.cx.run_until_parked();
    let key = sync_key(ConfigLocation::Vault, ConfigFile::Settings);
    let sent = swarm.file_of_the_app(&key);
    assert!(sent.contains("\"dailyWordGoal\": 700"));
    swarm.writes(&key, &sent.replace("700", "900"));
    swarm.writes(&sync_key(ConfigLocation::App, ConfigFile::Settings), &sent.replace("700", "100"));
    test.cx.run_until_parked();
    assert_eq!(test.settings_now().daily_word_goal, 900.);
    assert!(test.on_disk("vault/.lettera/settings.json").contains("900"));
}

#[gpui::test]
fn the_abbreviations_of_the_system_are_expanded(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "");
    test.open("uno.md").write("Cmq vado, firma ");
    assert_eq!(test.shown(0), "Comunque vado, firma ");
}

#[gpui::test]
fn a_word_that_the_system_was_taught_is_right_here_too(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let settings = Settings { spellcheck: true, spellcheck_language: lettera_config::settings::SpellcheckLanguage::It, ..settings() };
    let mut test = start(&folder, settings, cx);
    test.put("uno.md", "Vattelapesca Zorblax");
    test.open("uno.md");
    let wrong = |test: &mut Test, at: usize| {
        test.window.update_in(test.cx, |this, window, cx| {
            let view = this.active_view(window, cx).unwrap();
            view.update(cx, |view, cx| {
                view.select(lettera_doc::Selection::cursor(at), window, cx);
                view.wrong_word(window).map(|(_, _, word)| word)
            })
        })
    };
    // The dictionary comes a moment later.
    for _ in 0..100 {
        test.cx.run_until_parked();
        if wrong(&mut test, 16).is_some() {
            break;
        }
    }
    assert_eq!((wrong(&mut test, 3), wrong(&mut test, 16)), (None, Some("Zorblax".to_owned())));
}

/// A double click in the Finder, while the app is open and when it starts it.
#[gpui::test]
fn a_file_of_the_finder_opens_beside_what_was_there(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    let uno = test.put("uno.md", "uno");
    let due = test.put("due è.md", "due");
    test.open("uno.md");
    let url = format!("file://{}", due.replace('è', "%C3%A8").replace(' ', "%20"));
    let files = crate::files_of(&[url, "https://a.it/b.md".into()]);
    assert_eq!(files, std::slice::from_ref(&due));
    // From outside of the window, as the system does.
    TestAppContext::update(test.cx, |cx| crate::open_files(files, cx));
    test.cx.run_until_parked();
    assert_eq!(test.tabs(0), ["uno", "due è"]);
    assert_eq!(test.shown(0), "due");
    test.wait(2.);
    assert!(test.on_disk("config/session.json").contains("uno.md"), "{uno}");

    // The files come while the session is still being read.
    let tre = test.put("tre.md", "tre");
    let again = TestAppContext::update(test.cx, |cx| {
        crate::open_window(Start::Session, cx);
        let again = cx.windows().iter().filter_map(|window| window.downcast::<LetteraWindow>()).next_back().unwrap();
        again.update(cx, |this, window, cx| this.start(Start::Files(vec![tre]), window, cx)).unwrap();
        again
    });
    test.cx.run_until_parked();
    let titles = TestAppContext::update(test.cx, |cx| {
        again.update(cx, |this, _, _| this.panes.panes()[0].tabs().iter().map(|tab| tab.title.clone()).collect::<Vec<_>>()).unwrap()
    });
    assert_eq!(titles, ["uno", "due è", "tre"]);
}

/// On Windows and Linux the files come with the command that starts the app: only one window opens.
#[gpui::test]
fn the_files_of_the_command_open_in_the_first_window(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    let due = test.put("due.md", "due");
    test.open("uno.md");
    test.wait(2.);
    let before = TestAppContext::update(test.cx, |cx| cx.windows().len());
    TestAppContext::update(test.cx, |cx| crate::open_window_with(Start::Session, vec![due], cx));
    test.cx.run_until_parked();
    let (count, titles) = TestAppContext::update(test.cx, |cx| {
        let last = cx.windows().iter().filter_map(|window| window.downcast::<LetteraWindow>()).next_back().unwrap();
        let titles = last.update(cx, |this, _, _| this.panes.panes()[0].tabs().iter().map(|tab| tab.title.clone()).collect::<Vec<_>>());
        (cx.windows().len(), titles.unwrap())
    });
    assert_eq!(count, before + 1);
    assert_eq!(titles, ["uno", "due"]);
}

/// The three buttons are of the app on Windows, and where the desktop does not draw the frame.
#[gpui::test]
fn the_window_has_its_buttons_where_the_system_does_not_draw_them(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md");
    assert_eq!(test.cx.debug_bounds("button Chiudi").is_some(), cfg!(target_os = "windows"));
    let handle = test.cx.update(|window, _| window.window_handle());
    test.cx.simulate_window_decorations_change(handle, gpui::Decorations::Client { tiling: Default::default() });
    test.cx.update(|window, _| window.refresh());
    test.cx.run_until_parked();
    let width = test.cx.update(|window, _| window.viewport_size().width);
    let close = test.cx.debug_bounds("button Chiudi").unwrap();
    assert_eq!(close.right(), width);
    assert!(test.cx.debug_bounds("button Riduci a icona").unwrap().right() < close.left());
    // The tabs do not go under them.
    assert!(test.cx.debug_bounds("tab-0-0").unwrap().right() < close.left());
    // On Windows the system closes the window, from the area.
    if !cfg!(target_os = "windows") {
        let windows = TestAppContext::update(test.cx, |cx| cx.windows().len());
        test.click("button Chiudi");
        assert_eq!(TestAppContext::update(test.cx, |cx| cx.windows().len()), windows - 1);
    }
}

/// The last notice is in front and the others are behind it, until the mouse is there: then none goes away.
#[gpui::test]
fn the_notices_are_a_pile_that_the_mouse_opens(cx: &mut TestAppContext) {
    use crate::notices::Mood;
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.window.update_in(test.cx, |this, _, cx| {
        for (mood, key) in [(Mood::Bad, "one"), (Mood::Good, "two"), (Mood::Brief, "three")] {
            this.notify(mood, key, key.into(), None, None, cx);
        }
    });
    test.cx.run_until_parked();
    assert!(test.cx.debug_bounds("button Chiudi").is_some());
    let whole = |test: &mut Test| test.cx.debug_bounds("notices").map(|bounds| bounds.size.height);
    let closed = whole(&mut test).unwrap();
    let place = test.cx.debug_bounds("notices").unwrap().center();
    test.cx.simulate_mouse_move(place, None, gpui::Modifiers::default());
    test.cx.run_until_parked();
    assert!(whole(&mut test).unwrap() > closed * 3., "they are one over the other");
    test.cx.executor().advance_clock(Duration::from_secs(30));
    test.cx.run_until_parked();
    assert_eq!(test.notices(), ["one", "two", "three"]);
    // The number goes away before the others.
    test.cx.simulate_mouse_move(gpui::point(gpui::px(2.), gpui::px(2.)), None, gpui::Modifiers::default());
    test.cx.executor().advance_clock(Duration::from_secs(2));
    test.cx.run_until_parked();
    assert_eq!(test.notices(), ["one", "two"]);
    test.cx.executor().advance_clock(Duration::from_secs(5));
    test.cx.run_until_parked();
    assert_eq!(test.notices(), [""; 0]);
}

#[gpui::test]
fn a_variable_shows_its_value_and_a_double_click_changes_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    std::fs::create_dir(folder.path().join("libro")).unwrap();
    test.put("libro/lettera.json", r#"{"binderVersion": "1", "title": "Il lago", "tree": [], "compileConfig": {"fontFamily": "Inter", "variables": {"nome": "Ada", "anno": 2026}}}"#);
    test.put("libro/uno.md", "{{nome}} e {{luogo}}");
    test.open("libro/uno.md");
    let shown = |test: &mut Test| {
        let view = test.window.update_in(test.cx, |this, window, cx| this.active_view(window, cx)).unwrap();
        view.read_with(test.cx, |view, _| view.shown_text())
    };
    assert_eq!(shown(&mut test), "Ada e {luogo}");
    let double = |test: &mut Test, pos: usize| {
        let view = test.window.update_in(test.cx, |this, window, cx| this.active_view(window, cx)).unwrap();
        let at = view.update_in(test.cx, |view, window, _| view.atom_bounds(pos, window)).unwrap().center();
        test.cx.simulate_event(gpui::MouseDownEvent { position: at, modifiers: gpui::Modifiers::default(), button: gpui::MouseButton::Left, click_count: 2, first_mouse: false });
        test.cx.simulate_event(gpui::MouseUpEvent { position: at, modifiers: gpui::Modifiers::default(), button: gpui::MouseButton::Left, click_count: 2 });
        test.cx.run_until_parked();
    };
    double(&mut test, 1);
    test.write("Bianca").keys("enter");
    assert_eq!(shown(&mut test), "Bianca e {luogo}");
    let project = test.on_disk("libro/lettera.json");
    assert!(project.contains(r#""nome": "Bianca""#) && project.contains("2026") && project.contains("Inter"), "{project}");
    // Escape gives up.
    double(&mut test, 1);
    test.write("Carla").keys("escape");
    assert_eq!(shown(&mut test), "Bianca e {luogo}");
    assert_eq!(test.on_disk("libro/lettera.json"), project);
    // One without a value takes one. The text itself does not change.
    double(&mut test, 5);
    test.write("Como").keys("enter").wait(2.1);
    assert_eq!(shown(&mut test), "Bianca e Como");
    assert_eq!(test.on_disk("libro/uno.md"), "{{nome}} e {{luogo}}");
}

#[gpui::test]
fn what_opens_and_closes_is_seen_to_move(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("uno.md", "uno");
    test.open("uno.md").wait(1.);
    test.cx.update(|_, cx| cx.set_reduce_motion(false));
    let pass = |test: &mut Test, time: u64| {
        test.cx.executor().advance_clock(Duration::from_millis(time));
        test.cx.update(|window, _| window.refresh());
        test.cx.run_until_parked();
    };
    let width = |test: &mut Test| test.window.update_in(test.cx, |this, window, cx| gpui::px(this.sidebar_width(window, cx)));
    // Where the documents begin says how much of the sidebar there is.
    let toggle = |test: &mut Test| test.window.update_in(test.cx, |this, _, cx| this.toggle_sidebar(cx));
    let is_open = |test: &mut Test| test.window.read_with(test.cx, |this, _| this.sidebar_open);
    let full = width(&mut test);
    if is_open(&mut test) {
        toggle(&mut test);
        pass(&mut test, 1000);
        pass(&mut test, 1000);
    }
    assert!(test.cx.debug_bounds("side").is_none());
    let left = |test: &mut Test| test.cx.debug_bounds("documents").unwrap().left();
    let still = left(&mut test);
    toggle(&mut test);
    pass(&mut test, 0);
    pass(&mut test, 80);
    let going = left(&mut test) - still;
    assert!(going > gpui::px(1.) && going < full, "{going:?}");
    pass(&mut test, 1000);
    pass(&mut test, 1000);
    assert_eq!(left(&mut test) - still, full);
    toggle(&mut test);
    pass(&mut test, 0);
    pass(&mut test, 80);
    assert!(test.cx.debug_bounds("side").is_some(), "it is still seen while it closes");
    pass(&mut test, 1000);
    pass(&mut test, 1000);
    assert!(test.cx.debug_bounds("side").is_none());
    assert_eq!(left(&mut test), still);

    // The palette comes from above, and fades when it is closed.
    test.window.update_in(test.cx, |this, window, cx| this.toggle_palette("", window, cx));
    pass(&mut test, 0);
    let first = test.cx.debug_bounds("palette").unwrap().top();
    pass(&mut test, 1000);
    pass(&mut test, 1000);
    assert!(test.cx.debug_bounds("palette").unwrap().top() > first);
    test.window.update_in(test.cx, |this, window, cx| this.toggle_palette("", window, cx));
    pass(&mut test, 0);
    assert!(test.window.read_with(test.cx, |this, _| this.palette.is_none()));
    pass(&mut test, 50);
    assert!(test.cx.debug_bounds("palette").is_some());
    pass(&mut test, 100);
    assert!(test.cx.debug_bounds("palette").is_none());
}

#[gpui::test]
fn the_bar_of_a_document_follows_it_and_is_dragged(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut test = start(&folder, settings(), cx);
    test.put("lungo.md", &"Una riga di testo.\n\n".repeat(400));
    test.open("lungo.md").wait(1.);
    let view = test.window.update_in(test.cx, |this, window, cx| this.active_view(window, cx)).unwrap();
    let first = |test: &mut Test| view.read_with(test.cx, |view, _| view.first_shown());
    let shown = view.read_with(test.cx, |view, _| view.viewport());
    assert_eq!(first(&mut test), 0.);
    let at = |y: gpui::Pixels| gpui::point(shown.right() - gpui::px(3.), y);
    // From the top to the half of the bar.
    let from = at(shown.top() + gpui::px(5.));
    test.cx.simulate_mouse_down(from, gpui::MouseButton::Left, gpui::Modifiers::default());
    test.cx.simulate_mouse_move(at(shown.center().y), gpui::MouseButton::Left, gpui::Modifiers::default());
    test.cx.simulate_mouse_up(at(shown.center().y), gpui::MouseButton::Left, gpui::Modifiers::default());
    let half = first(&mut test);
    assert!((150. ..260.).contains(&half), "{half}");
    // Out of what moves, a page.
    test.cx.simulate_click(at(shown.bottom() - gpui::px(3.)), gpui::Modifiers::default());
    let next = first(&mut test);
    assert!(next > half && next < half + 60., "{half} {next}");
    // It does not move the pointer in the text, and the text is not selected.
    view.read_with(test.cx, |view, _| assert!(view.editor().state().selection().is_empty(view.editor().state().doc())));
}

#[gpui::test]
fn of_a_long_list_only_what_is_on_the_screen_is_drawn(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let long: String = (0..400).map(|ix| format!("# Parte {ix}\n\nTesto.\n\n")).collect();
    let names: Vec<_> = (0..200).map(|ix| format!("f{ix:03}.md")).collect();
    let mut files: Vec<_> = names.iter().map(|name| (name.as_str(), "Prima riga.\n")).collect();
    files.push(("a.md", &long));
    let mut test = tree(&folder, &files, cx);
    let has = |test: &mut Test, name: String| test.cx.debug_bounds(Box::leak(name.into_boxed_str())).is_some();
    let count = |test: &mut Test, name: &str, most: usize| (0..most).filter(|ix| has(test, name.replace('#', &format!("{ix:03}")).replace('@', &ix.to_string()))).count();
    test.click("file-a.md").wait(1.).click("sidebar.outline").wait(0.5);
    let drawn = count(&mut test, "heading-@", 400);
    assert!((10..100).contains(&drawn), "{drawn}");
    test.turn_the_wheel("heading-3", -100_000.).wait(0.1);
    assert!(has(&mut test, "heading-399".into()) && !has(&mut test, "heading-0".into()));
    // One that was far away is there, and it is the one that is clicked.
    test.click("heading-399").write("Il ");
    assert!(test.shown(0).contains("Il Parte 399"));
    // A click beside a heading leaves the keys to the text.
    let row = test.cx.debug_bounds("heading-399").unwrap();
    test.cx.simulate_click(gpui::point(row.left() - gpui::px(14.), row.center().y), Default::default());
    test.write("bel ");
    assert!(test.shown(0).contains("Il bel Parte 399"));
    // With the keys in the list all of it is there, and it does not draw forever.
    let seen = test.window.read_with(test.cx, |this, _| this.outline_seen.clone());
    test.cx.update(|window, cx| window.focus(seen.focus(), cx));
    test.wait(0.1);
    assert!(has(&mut test, "heading-0".into()));
    test.turn_the_wheel("heading-399", 3000.).wait(0.1);
    assert!(seen.is_settled());
    // The previews of the files too.
    test.click("sidebar.files").wait(0.5).click("files-view").wait(1.);
    let drawn = count(&mut test, "file-f#.md", 200);
    assert!((3..60).contains(&drawn), "{drawn}");
    test.turn_the_wheel("file-f001.md", -100_000.).wait(0.1);
    // The heights that were not known are known now.
    test.turn_the_wheel("file-f199.md", -100_000.).wait(0.1);
    assert!(has(&mut test, "file-f199.md".into()) && !has(&mut test, "file-f000.md".into()));
}
