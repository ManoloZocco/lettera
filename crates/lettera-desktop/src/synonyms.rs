//! The synonyms of the word at the cursor, by meaning, in a small panel beside it.

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Bounds, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, Pixels, Role,
    ScrollHandle, SharedString, Subscription, Task, Window, div, prelude::*, px,
};
use lettera_lang::language::Language;
use lettera_lang::synonym::{self, Target};
use lettera_theme::Palette;
use lettera_thesaurus::{Form, Item, Lookup, lookup_in};

use crate::scrollbar::Scrolls as _;
use crate::motion::{Enters as _, Pace};
use crate::notices::Mood;
use crate::shade::{Shade, Shaded as _};
use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::menus::{FocusNext, FocusPrevious};
use crate::palette::Dismiss;
use crate::controls::{segment, segments};
use crate::ui::{plain, step_inside};
use crate::{Environment, LetteraWindow, Texts, resources};

const WIDTH: Pixels = px(340.);
const MARGIN: Pixels = px(16.);
const TALLEST: Pixels = px(400.);
/// Below the word, unless there is less room than this and more above.
const ROOM_BELOW: Pixels = px(280.);
/// Those that have a thesaurus.
const LANGUAGES: [Language; 2] = [Language::Italian, Language::English];

/// What the user did.
pub enum Outcome {
    /// A synonym as it goes in the text, and if it has to be put by hand in the form of the word.
    Chosen { text: String, is_base: bool },
    Closed,
}

enum Found {
    /// There is no thesaurus in the language of the document.
    Unsupported,
    Looking,
    Ready(Lookup),
    Failed,
}

/// A synonym of the list, and where it is in [`Lookup`].
struct Row {
    /// With the capitals of the word.
    text: SharedString,
    entry: usize,
    group: usize,
    item: usize,
    /// Which of the things in the list it is, with the meanings among them.
    at: usize,
}

pub struct SynonymsPanel {
    target: Target,
    language: Option<Language>,
    found: Found,
    rows: Vec<Row>,
    selected: usize,
    /// Where the word is in the window.
    word: Bounds<Pixels>,
    focus: FocusHandle,
    list: FocusHandle,
    scroll: ScrollHandle,
    looking: Option<Task<()>>,
    _watching: [Subscription; 2],
}

impl EventEmitter<Outcome> for SynonymsPanel {}

impl Focusable for SynonymsPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        if self.rows.is_empty() { self.focus.clone() } else { self.list.clone() }
    }
}

/// Where the data of the thesaurus are.
fn data() -> PathBuf {
    resources("thesaurus", "src-tauri/resources/thesaurus")
}

impl SynonymsPanel {
    fn new(target: Target, language: Option<Language>, word: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let watching = [
            cx.on_focus_out(&focus, window, |_, _, window, cx| {
                // Another app in front is not another place in this one.
                if window.is_window_active() {
                    cx.emit(Outcome::Closed);
                }
            }),
            // The word is not there any more.
            cx.observe_window_bounds(window, |_, _, cx| cx.emit(Outcome::Closed)),
        ];
        let mut this = Self {
            target,
            language,
            found: Found::Unsupported,
            rows: Vec::new(),
            selected: 0,
            word,
            focus,
            list: cx.focus_handle().tab_stop(true),
            scroll: ScrollHandle::new(),
            looking: None,
            _watching: watching,
        };
        this.look(window, cx);
        this
    }

    #[cfg(test)]
    pub fn words(&self) -> Vec<String> {
        self.rows.iter().map(|row| row.text.to_string()).collect()
    }

    #[cfg(test)]
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Looks the word up in the language of now.
    fn look(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        (self.rows, self.selected) = (Vec::new(), 0);
        let Some(language) = self.language else { return };
        self.found = Found::Looking;
        let adapt = cx.global::<Environment>().settings.thesaurus_adapt_form;
        let (word, before) = (self.target.text.clone(), self.target.before.clone());
        // The first time it reads some megabytes.
        let found = cx.background_spawn(async move { lookup_in(&data(), &word, language.code(), before.as_deref(), adapt) });
        self.looking = Some(cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            this.update_in(cx, |this, window, cx| this.show(found, window, cx)).ok();
        }));
        cx.notify();
    }

    fn show(&mut self, found: Result<Lookup, String>, window: &mut Window, cx: &mut Context<Self>) {
        self.found = match found {
            Ok(found) => {
                let mut at = 0;
                for (entry, words) in found.entries.iter().enumerate() {
                    for (group, meaning) in words.groups.iter().enumerate() {
                        at += 1;
                        for (item, synonym) in meaning.items.iter().enumerate() {
                            let text = synonym::match_case(&self.target.text, &synonym.insert).into();
                            self.rows.push(Row { text, entry, group, item, at });
                            at += 1;
                        }
                    }
                }
                Found::Ready(found)
            }
            Err(error) => {
                crate::report::complain!("the thesaurus did not answer: {error}");
                Found::Failed
            }
        };
        self.scroll.scroll_to_item(0);
        // Who is on the languages goes on from there.
        if self.focus.is_focused(window) {
            window.focus(&self.focus_handle(cx), cx);
        }
        cx.notify();
    }

    fn select(&mut self, row: usize, cx: &mut Context<Self>) {
        self.selected = row.min(self.rows.len().saturating_sub(1));
        if let Some(row) = self.rows.get(self.selected) {
            // With the name of the meaning, when it is the first of its own.
            self.scroll.scroll_to_item(if row.item == 0 { row.at - 1 } else { row.at });
        }
        cx.notify();
    }

    /// The first synonym of the meaning after this one, or before.
    fn next_meaning(&self, down: bool) -> usize {
        let meaning = |row: &Row| (row.entry, row.group);
        let Some(now) = self.rows.get(self.selected).map(meaning) else { return 0 };
        if down {
            return self.rows.iter().position(|row| meaning(row) > now).unwrap_or(self.rows.len());
        }
        let before = self.rows.iter().rev().map(meaning).find(|other| *other < now);
        self.rows.iter().position(|row| Some(meaning(row)) == before).unwrap_or(0)
    }

    fn choose(&self, row: usize, cx: &mut Context<Self>) {
        if let Some(row) = self.rows.get(row) {
            let is_base = self.item(row).is_some_and(|item| item.form == Form::Base);
            cx.emit(Outcome::Chosen { text: row.text.to_string(), is_base });
        }
    }

    fn item(&self, row: &Row) -> Option<&Item> {
        let Found::Ready(found) = &self.found else { return None };
        found.entries.get(row.entry)?.groups.get(row.group)?.items.get(row.item)
    }

    fn key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "down" => self.select(self.selected + 1, cx),
            "up" => self.select(self.selected.saturating_sub(1), cx),
            "home" => self.select(0, cx),
            "end" => self.select(usize::MAX, cx),
            "pagedown" => self.select(self.next_meaning(true), cx),
            "pageup" => self.select(self.next_meaning(false), cx),
            "enter" => self.choose(self.selected, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// What there is to say in place of the list, or beside it for a screen reader.
    fn state(&self, texts: &Texts, cx: &App) -> SharedString {
        match &self.found {
            Found::Looking => texts.get("thesaurus.loading"),
            Found::Failed => texts.get("thesaurus.error"),
            Found::Unsupported => {
                let language = cx.global::<Environment>().settings.spellcheck_language;
                let name = texts.get(&format!("statusBar.spellcheck.{}", language.as_str()));
                let name = if texts.is_italian() { name.to_lowercase() } else { name.to_string() };
                texts.with("thesaurus.unsupported", "language", &name)
            }
            Found::Ready(_) if self.rows.is_empty() => texts.with("thesaurus.empty", "word", &self.target.text),
            Found::Ready(_) => texts.with("thesaurus.results", "count", &self.rows.len().to_string()),
        }
    }

    /// The name of a meaning: what kind of word it is, and the notes of the dictionary. The word it comes from too, if there are more.
    fn meaning(&self, row: &Row, texts: &Texts) -> Option<(Option<SharedString>, SharedString)> {
        let Found::Ready(found) = &self.found else { return None };
        let entry = found.entries.get(row.entry)?;
        let group = entry.groups.get(row.group)?;
        let kind = ["n", "v", "a", "r"].contains(&group.pos.as_str()).then(|| texts.get(&format!("thesaurus.pos.{}", group.pos)).to_string());
        let notes = (!group.labels.is_empty()).then(|| group.labels.join(", "));
        let about: Vec<String> = kind.into_iter().chain(notes).collect();
        let lemma = (found.entries.len() > 1 && row.group == 0).then(|| entry.lemma.clone().into());
        Some((lemma, about.join(" · ").into()))
    }

    fn list(&self, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let quiet = color(colors.muted_foreground);
        let mut children: Vec<AnyElement> = Vec::new();
        for (ix, row) in self.rows.iter().enumerate() {
            let Some(item) = self.item(row) else { continue };
            let badges = [
                (item.broader, "thesaurus.badge.broader"),
                (item.form == Form::Base, "thesaurus.badge.base"),
                (item.gender_differs, "thesaurus.badge.gender"),
            ];
            let badges: Vec<SharedString> = badges.into_iter().filter(|(on, _)| *on).map(|(_, key)| texts.get(key)).collect();
            let mut said = row.text.to_string();
            if item.insert != item.word {
                said = format!("{said}, {}", item.word);
            }
            for badge in &badges {
                said = format!("{said}, {badge}");
            }
            if row.item == 0
                && let Some((lemma, about)) = self.meaning(row, texts)
            {
                // Who does not see the names of the meanings hears them with the first synonym.
                let name: Vec<&str> = lemma.iter().chain([&about]).map(|part| part.as_ref()).filter(|part| !part.is_empty()).collect();
                if !name.is_empty() {
                    said = format!("{}: {said}", name.join(" "));
                }
                // The kind of word, and then where it is used.
                let (kind, labels) = about.split_once(" · ").map_or((about.as_ref(), None), |(kind, labels)| (kind, Some(labels)));
                let kind = div().font_weight(FontWeight::MEDIUM).child(SharedString::from(kind.to_owned()));
                let labels = labels.map(|labels| div().italic().child(format!("· {labels}")));
                let about = [Some(kind), labels].into_iter().flatten().collect::<Vec<_>>();
                let lemma = lemma.map(|lemma| div().font_weight(FontWeight::SEMIBOLD).text_color(color(colors.foreground)).child(lemma));
                children.push(div().flex().gap_1p5().px_3().pt(px(if ix == 0 { 8. } else { 12. })).pb_0p5().text_size(px(11.)).line_height(px(16.5)).text_color(quiet).children(lemma).children(about).into_any_element());
            }
            let selected = ix == self.selected;
            let badge = |text: SharedString| div().px_1().rounded_sm().border_1().line_height(px(13.75)).border_color(color(colors.border)).child(text);
            children.push(
                div()
                    .id(ix)
                    .debug_selector(|| format!("synonym-{ix}"))
                    .role(Role::ListBoxOption)
                    .aria_label(said)
                    .aria_selected(selected)
                    .aria_position_in_set(ix + 1)
                    .aria_size_of_set(self.rows.len())
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_2()
                    .mx_1()
                    .px(px(7.))
                    .py(px(3.))
                    .rounded_lg()
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .border_1()
                    .border_color(gpui::transparent_black())
                    .cursor_pointer()
                    .when(selected, |row| row.aria_active_descendant().bg(color(colors.primary.with_alpha(0.1))).border_color(color(colors.primary)))
                    .child(div().min_w_0().truncate().child(row.text.clone()))
                    .when(item.insert != item.word, |row| {
                        row.child(div().min_w_0().truncate().text_size(px(11.)).text_color(quiet).child(item.word.clone()))
                    })
                    .child(div().flex_1())
                    .child(div().flex().flex_none().gap_1().text_size(px(11.)).text_color(quiet).children(badges.into_iter().map(badge)))
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if this.selected != ix {
                            this.selected = ix;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.choose(ix, cx)))
                    .into_any_element(),
            );
        }
        div()
            .id("synonyms-list")
            .role(Role::ListBox)
            .aria_label(texts.with("thesaurus.title", "word", &self.target.text))
            .track_focus(&self.list)
            .on_key_down(cx.listener(|this, event, _, cx| this.key(event, cx)))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .py_1()
            .overflow_y_scroll()
            .children(children)
            .scrolled_by("bar", &self.scroll)
            .into_any_element()
    }
}

impl Render for SynonymsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let (border, quiet) = (color(colors.border), color(colors.muted_foreground));
        let texts = &cx.global::<Environment>().texts;
        let title = texts.with("thesaurus.title", "word", &self.target.text);
        let state = self.state(texts, cx);
        let lemma = match &self.found {
            Found::Ready(Lookup { entries, .. }) if entries.len() == 1 && entries[0].lemma != self.target.text.to_lowercase() => {
                Some(texts.with("thesaurus.lemma", "lemma", &entries[0].lemma))
            }
            _ => None,
        };
        let empty = matches!(self.found, Found::Ready(_)).then(|| texts.get("thesaurus.emptyHint"));
        let has = |form| self.rows.iter().filter_map(|row| self.item(row)).any(|item| item.form == form);
        let notes = [
            has(Form::Adapted).then(|| texts.with("thesaurus.adaptedNote", "word", &self.target.text)),
            has(Form::Base).then(|| texts.get("thesaurus.baseNote")),
            Some(texts.get("thesaurus.hint")),
        ];
        let language = texts.get("thesaurus.language");
        let names = LANGUAGES.map(|language| texts.get(&format!("statusBar.spellcheck.{}", language.code())));
        let languages: Vec<_> = LANGUAGES.into_iter().zip(names).enumerate().map(|(ix, (language, name))| {
            segment(("synonyms-language", ix), name, self.language == Some(language), false, &colors)
                .on_click(cx.listener(move |this, _, window, cx| {
                    if this.language != Some(language) {
                        this.language = Some(language);
                        this.look(window, cx);
                    }
                }))
        }).collect();
        let body = if self.rows.is_empty() {
            let hint = empty.map(|hint| plain(hint).mt_1());
            div().px_4().py_6().text_size(px(12.)).text_color(quiet).child(state.clone()).children(hint).into_any_element()
        } else {
            self.list(&colors, cx)
        };

        let page = window.viewport_size();
        let (above, below) = (self.word.top(), page.height - self.word.bottom());
        let goes_above = below < ROOM_BELOW && above > below;
        let left = (self.word.left() - px(12.)).min(page.width - WIDTH - MARGIN).max(MARGIN);
        let room = if goes_above { above } else { below } - px(6.) - MARGIN;
        let panel = div()
            .id("synonyms")
            .key_context("Overlay")
            .role(Role::Dialog)
            .aria_label(title.clone())
            .track_focus(&self.focus)
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Outcome::Closed)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| { step_inside(&this.focus, true, window, cx); }))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| { step_inside(&this.focus, false, window, cx); }))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(Outcome::Closed)))
            .occlude()
            .absolute()
            .left(left)
            .map(|panel| if goes_above { panel.bottom(page.height - above + px(6.)) } else { panel.top(self.word.bottom() + px(6.)) })
            .w(WIDTH)
            .max_h(room.min(TALLEST).max(px(120.)))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_2xl()
            .shade(Shade::Larger)
            .border_1()
            .border_color(border)
            .bg(color(colors.popover))
            .text_color(color(colors.popover_foreground))
            .text_size(px(13.))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap_3()
                    .px_3()
                    .pt_3()
                    .pb_2()
                    .border_b_1()
                    .border_color(border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(title))
                            .children(lemma.map(|lemma| div().text_size(px(11.)).line_height(px(16.5)).text_color(quiet).child(lemma))),
                    )
                    .child(segments("synonyms-languages", language, &colors).flex_none().children(languages)),
            )
            .child(div().id("synonyms-state").role(Role::Status).spoken().aria_label(state).absolute().size_0())
            .child(body)
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(border)
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .text_color(quiet)
                    .children(notes.into_iter().flatten().map(plain)),
            )
            .enters("leaf", if goes_above { 4. } else { -4. }, Pace::Time(120));
        // A page that scrolls leaves the word behind.
        div().id("synonyms-page").absolute().inset_0().on_scroll(cx.listener(|_, _, _, cx| cx.emit(Outcome::Closed))).child(panel)
    }
}

impl LetteraWindow {
    /// Shows the synonyms of the word at the cursor, or of what is selected.
    pub fn open_synonyms(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.panes.active().map(|tab| tab.id()).and_then(|id| self.view(id, window, cx)) else { return };
        if self.is_covered() || !view.read(cx).can_write() || view.read(cx).editor().is_plain() {
            return;
        }
        let settings = &cx.global::<Environment>().settings;
        let document = Language::from_code(settings.spellcheck_language.as_str());
        let language = match document {
            None => synonym::language_for(None, &settings.language),
            // One without a thesaurus is said, and the user chooses.
            document => synonym::language_for(document, ""),
        };
        let Some(target) = synonym::target(view.read(cx).editor().state(), language) else {
            let text = self.texts(cx).get("thesaurus.noWord");
            return self.notify(Mood::Bad, "thesaurus", text, None, None, cx);
        };
        self.dismiss("thesaurus", cx);
        self.said = SharedString::default();
        let word = view.update(cx, |view, cx| view.bounds_for_range(target.from..target.to, Bounds::default(), window, cx));
        // One that is not on the screen has the panel at the top.
        let word = word.filter(|word| Bounds::new(Default::default(), window.viewport_size()).contains(&word.origin));
        let word = word.unwrap_or_else(|| Bounds::new(gpui::point(window.viewport_size().width / 3., px(80.)), Default::default()));
        let panel = cx.new(|cx| SynonymsPanel::new(target.clone(), language, word, window, cx));
        let events = cx.subscribe_in(&panel, window, move |this, panel, outcome, window, cx| {
            // A panel that closes loses the keys, and says it again.
            if this.synonyms.as_ref().is_none_or(|(now, _)| now != panel) {
                return;
            }
            this.synonyms = None;
            let had_keys = panel.read(cx).focus.contains_focused(window, cx);
            if let Outcome::Chosen { text, is_base } = outcome {
                let done = view.update(cx, |view, cx| view.change(window, cx, |editor, now| synonym::replace(editor, &target, text, now)));
                let texts = this.texts(cx);
                if done {
                    let key = if *is_base { "thesaurus.replacedBase" } else { "thesaurus.replaced" };
                    this.said = texts.with(key, "from", &target.text).replace("{{to}}", text).into();
                } else {
                    let changed = texts.get("thesaurus.changed");
                    this.notify(Mood::Bad, "thesaurus", changed, None, None, cx);
                }
            }
            // A click elsewhere has already put them there.
            if had_keys {
                this.give_keys(window, cx);
            }
            cx.notify();
        });
        window.focus(&panel.focus_handle(cx), cx);
        self.synonyms = Some((panel, events));
        cx.notify();
    }
}
