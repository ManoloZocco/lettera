//! The bar at the bottom: what the document is made of, and how the user writes it.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyElement, App, Bounds, Context, Div, Entity, FontWeight, Hsla, MouseDownEvent, Pixels, Role, SharedString, Stateful, Subscription, Svg, Task,
    Window, canvas, div, prelude::*, px,
};
use lettera_config::settings::SpellcheckLanguage;
use lettera_editor::{EditorEvent, EditorView};
use lettera_theme::Palette;
use lettera_workspace::files::Language;
use lettera_workspace::panes::Kind;

use crate::files::reveal_name;
use crate::icons::sized;
use crate::look::{color, palette};
use crate::modes::{Mode, STATUS_HEIGHT};
use crate::palette::{Dismiss, field_style};
use crate::ui::{INSET, Reads, Spoken, bare, hint, plain};
use crate::window::LetteraWindow;
use crate::writing::Writing;
use crate::{Environment, settings_panel};

/// How far a button of the bar goes around its text: the text is where one that is not a button would be.
const AROUND: f32 = 6.;
const GAP: f32 = 12.;
/// How far a panel is from its button, and from the edges of the window.
const APART: f32 = 8.;
/// How long the bar says that a document was saved.
const SAID_FOR: Duration = Duration::from_secs(2);
/// The name of a button whose icon takes the color of its text.
const ITEM: &str = "status-item";

/// Where a button is, for what opens above it.
#[derive(Clone, Default)]
pub(crate) struct Spot(Rc<Cell<Option<Bounds<Pixels>>>>);

impl Spot {
    pub fn get(&self) -> Bounds<Pixels> {
        self.0.get().unwrap_or_default()
    }

    /// If a click is on the button: that closes the panel by itself.
    pub fn has(&self, event: &MouseDownEvent) -> bool {
        self.get().contains(&event.position)
    }

    /// Puts above the button a panel that begins, or ends, where it does.
    pub fn place(&self, panel: Stateful<Div>, width: Pixels, from_the_end: bool, window: &Window) -> Stateful<Div> {
        let (size, apart) = (window.viewport_size(), px(APART));
        // Without the bar, in the corner.
        let (left, bottom) = match self.0.get() {
            Some(at) => (if from_the_end { at.right() - width } else { at.left() }, size.height - at.top() + apart),
            None => (size.width, STATUS_HEIGHT + apart),
        };
        panel.left(left.min(size.width - width - apart).max(apart)).bottom(bottom).w(width).max_h((size.height - px(96.)).min(px(576.)))
    }

    pub fn mark(&self) -> impl IntoElement {
        let spot = self.0.clone();
        let mark = move |bounds, window: &mut Window, cx: &mut App| {
            // The panel above it was drawn before: it follows at once, and does not move under a click.
            if spot.replace(Some(bounds)) != Some(bounds) {
                window.defer(cx, |window, _| window.refresh());
            }
        };
        canvas(mark, |_, (), _, _| {}).absolute().top_0().left_0().size_full()
    }
}

/// What the bar keeps for itself.
#[derive(Default)]
pub(crate) struct Bar {
    pub sounds: Spot,
    pub pomodoro: Spot,
    pub mode: Spot,
    pub language: Spot,
    /// The new goal, while the user writes it.
    goal: Option<(Entity<EditorView>, Subscription)>,
    /// While it says that a document was saved.
    saved: Option<Task<()>>,
}

/// Which color a button of the bar has.
pub(crate) enum Ink {
    /// Quiet, and stronger under the pointer.
    Quiet,
    /// The same, with a background too.
    Lit,
    /// What it is for is on.
    On(Hsla),
}

/// A button of the bar.
pub(crate) fn item(id: &'static str, label: SharedString, ink: &Ink, colors: &Palette) -> Stateful<Div> {
    let (strong, back) = (color(colors.foreground), color(colors.foreground).opacity(0.05));
    let item = bare(id, label, colors)
        .debug_selector(|| id.to_owned())
        .group(ITEM)
        .tab_index(0)
        .relative()
        .flex_none()
        .min_h(px(20.))
        .mx(px(-AROUND))
        .px(px(AROUND))
        .rounded_sm();
    match ink {
        Ink::Quiet => item.text_color(color(colors.muted_foreground)).hover(move |s| s.text_color(strong)),
        Ink::Lit => item.text_color(color(colors.muted_foreground)).hover(move |s| s.text_color(strong).bg(back)),
        Ink::On(ink) => {
            let ink = *ink;
            item.text_color(ink).bg(ink.opacity(0.05)).hover(move |s| s.bg(ink.opacity(0.1)))
        }
    }
}

/// The icon of one of them.
pub(crate) fn picture(name: &'static str, size: f32, ink: &Ink, colors: &Palette) -> Svg {
    match ink {
        Ink::On(ink) => sized(name, size, *ink),
        _ => {
            let strong = color(colors.foreground);
            sized(name, size, color(colors.muted_foreground)).group_hover(ITEM, move |s| s.text_color(strong))
        }
    }
}

/// A number after a line, in the color of its button.
pub(crate) fn after_a_line(text: String, ink: &Ink, colors: &Palette) -> Div {
    let line = if let Ink::On(ink) = ink { *ink } else { color(colors.muted_foreground) };
    div().border_l_1().border_color(line).pl(px(AROUND)).child(text)
}

fn line(colors: &Palette) -> AnyElement {
    div().flex_none().w(px(1.)).h(px(14.)).bg(color(colors.border)).into_any_element()
}

fn side(name: &'static str) -> Div {
    div().debug_selector(|| name.to_owned()).flex().flex_none().items_center().gap(px(GAP))
}

/// Parts of the bar, with a line between each and the next.
fn divided(parts: Vec<AnyElement>, colors: &Palette) -> Vec<AnyElement> {
    let mut all = Vec::with_capacity(parts.len() * 2);
    for part in parts {
        if !all.is_empty() {
            all.push(line(colors));
        }
        all.push(part);
    }
    all
}

impl LetteraWindow {
    /// A picture has nothing to count.
    pub(crate) fn has_status_bar(&self) -> bool {
        self.panes.active().is_some_and(|tab| tab.kind != Kind::Image)
    }

    pub(crate) fn status_bar(&self, colors: &Palette, window: &Window, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let tab = self.panes.active().filter(|_| self.has_status_bar())?;
        let texts = self.texts(cx);
        let (start, end) = if tab.content.is_plain() {
            let language = tab.path.as_deref().and_then(Language::of).map(Language::label);
            let language = language.map_or_else(|| texts.get("code.language.plain"), SharedString::from);
            let end = side("status-end").children(tab.content.old_encoding().map(plain)).child(self.place_button(colors, cx));
            // What goes on is shown here too.
            let is_playing = cx.global::<Environment>().settings.ambient_playing;
            let sounds = is_playing.then(|| self.sounds_button(colors, cx).into_any_element());
            let pomodoro = crate::pomodoro::is_going(cx).then(|| self.pomodoro_button(colors, cx).into_any_element());
            let start = [plain(language).into_any_element()].into_iter().chain(sounds).chain(pomodoro).collect();
            (side("status-start").children(divided(start, colors)), end)
        } else {
            let mut start = vec![side("counts").children(self.counts(colors, cx)).into_any_element(), self.place_button(colors, cx).into_any_element()];
            start.extend(Self::written(colors, cx));
            start.push(self.sounds_button(colors, cx).into_any_element());
            start.push(self.pomodoro_button(colors, cx).into_any_element());
            start.extend(self.goal(colors, cx));
            let mut end = vec![self.mode_button(colors, cx).into_any_element(), Self::zoom(colors, cx).into_any_element(), self.language_button(colors, cx).into_any_element()];
            if tab.kind == Kind::Rich {
                let cards = item("cards", texts.get("cardMode.enter"), &Ink::Quiet, colors)
                    .gap_1()
                    .tooltip(hint(texts.get("cardMode.enter")))
                    .child(picture("layout-template", 11., &Ink::Quiet, colors))
                    .child(texts.get("cardMode.cardMode"))
                    .on_click(cx.listener(|this, _, window, cx| this.toggle_cards(window, cx)));
                end.push(cards.into_any_element());
            }
            if let Some(path) = tab.path.clone() {
                let name = texts.get(reveal_name());
                let reveal = item("reveal", name.clone(), &Ink::Quiet, colors)
                    .tooltip(hint(name))
                    .child(picture("folder-open", 11., &Ink::Quiet, colors))
                    .on_click(move |_, _, cx| cx.reveal_path(std::path::Path::new(&path)));
                end.push(reveal.into_any_element());
            }
            end.push(self.goal_setter(colors, window, cx));
            (side("status-start").children(divided(start, colors)), side("status-end").children(divided(end, colors)))
        };
        let end = end.children(self.save_state(tab.unsaved, colors, cx));
        Some(
            div()
                .id("status")
                .role(Role::Group)
                .aria_label(texts.get("statusBar.label"))
                .flex()
                .flex_none()
                .items_center()
                .justify_between()
                .gap_6()
                .h(if tab.content.is_plain() { px(28.5) } else { STATUS_HEIGHT })
                .px(px(INSET))
                .overflow_x_scroll()
                .text_size(px(11.))
                .line_height(px(16.5))
                .bg(color(colors.background))
                .text_color(color(colors.muted_foreground))
                .child(start)
                .child(end),
        )
    }

    /// The words, the characters and the time to read them.
    fn counts(&self, colors: &Palette, cx: &Context<Self>) -> Vec<AnyElement> {
        let (texts, Some(counts)) = (self.texts(cx), self.status.counts) else { return Vec::new() };
        let (words, characters) = self.status.selected;
        let one = |id: &'static str, all: usize, unit: &str, selected: usize, said: &str| {
            let count = format!("{} {}", texts.number(all), texts.get(unit));
            let said = texts.with(said, "count", &selected.to_string());
            let label = if selected > 0 { format!("{count}, {said}") } else { count.clone() };
            let selected = (selected > 0).then(|| {
                div().text_color(color(colors.primary)).font_weight(FontWeight::MEDIUM).child(format!("({})", texts.number(selected)))
            });
            div().id(id).reads(label).flex().gap_1().child(count).children(selected).into_any_element()
        };
        let minutes = lettera_lang::count::reading_minutes(counts.words);
        vec![
            one("words", counts.words, "common.words", words, "statusBar.selectedWords"),
            one("characters", counts.characters, "common.chars", characters, "statusBar.selectedChars"),
            plain(format!("{minutes} {}", texts.get("status.minRead"))).into_any_element(),
        ]
    }

    /// Where the cursor is: it opens the way to another line.
    fn place_button(&self, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let texts = self.texts(cx);
        let (line, column) = (self.status.line.to_string(), self.status.column.to_string());
        let place = if self.panes.active().is_some_and(|tab| tab.content.is_plain()) {
            texts.with("code.status.position", "line", &line).replace("{{col}}", &column)
        } else {
            format!("{} {line} · {} {column}", texts.get("statusBar.ln"), texts.get("statusBar.col"))
        };
        let name = texts.get("statusBar.cursorPosition");
        item("place", format!("{name}: {place}").into(), &Ink::Quiet, colors)
            .tooltip(hint(name))
            .child(place)
            .on_click(cx.listener(|this, _, window, cx| this.toggle_palette(":", window, cx)))
    }

    /// What was written since the app opened.
    fn written(colors: &Palette, cx: &App) -> Option<AnyElement> {
        let texts = &cx.global::<Environment>().texts;
        let session = cx.global::<Writing>().session();
        let words = usize::try_from(session.words_written).ok().filter(|words| *words > 0)?;
        let words = format!("+{}", texts.number(words));
        let name = texts.get("status.sessionWords");
        let written = div()
            .id("session")
            .reads(format!("{name}: {words}"))
            .tooltip(hint(name))
            .flex()
            .items_center()
            .gap_1()
            .child(sized("pen", 9., color(colors.muted_foreground)))
            .child(words);
        let minutes = (session.active_minutes > 0).then(|| plain(format!("{}{}", session.active_minutes, texts.get("status.mActive"))));
        Some(side("session").child(written).children(minutes).into_any_element())
    }

    /// The way of writing of now: it opens the menu of the others.
    fn mode_button(&self, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let texts = self.texts(cx);
        let short = texts.get(self.modes.mode.short_name());
        let typewriter = self.modes.typewriter.then(|| texts.get("settings.tabs.typewriter"));
        let name = texts.get("status.writingMode");
        let label = typewriter.iter().fold(format!("{name}: {short}"), |label, typewriter| format!("{label} · {typewriter}"));
        let ink = if self.modes.typewriter || self.modes.mode != Mode::Normal { Ink::On(color(colors.primary)) } else { Ink::Lit };
        item("mode", label.into(), &ink, colors)
            .gap_1()
            .tooltip(hint(name))
            .child(self.bar.mode.mark())
            .child(picture(self.modes.mode.icon(), 11., &ink, colors))
            .child(short)
            .children(typewriter.map(|_| picture("align-center", 9., &ink, colors)))
            .on_click(cx.listener(|this, _, window, cx| this.open_modes(window, cx)))
    }

    fn zoom(colors: &Palette, cx: &App) -> Div {
        let environment = cx.global::<Environment>();
        let button = |id: &'static str, name: &str, by: Option<f64>| {
            let name = environment.texts.get(name);
            item(id, name.clone(), &Ink::Quiet, colors).mx_0().min_h(px(24.)).tooltip(hint(name)).on_click(move |_, _, cx| {
                settings_panel::change(cx, |settings| settings.set_editor_zoom(by.map_or(1., |by| settings.editor_zoom + by)));
            })
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_0p5()
            .mx(px(-AROUND))
            .child(button("zoom-out", "statusBar.zoomOut", Some(-0.1)).child(picture("minus", 12., &Ink::Quiet, colors)))
            .child(button("zoom", "statusBar.zoomReset", None).child(format!("{}%", (environment.settings.editor_zoom * 100.).round())))
            .child(button("zoom-in", "statusBar.zoomIn", Some(0.1)).child(picture("plus", 12., &Ink::Quiet, colors)))
    }

    /// The language of the text: it opens the menu of the others.
    fn language_button(&self, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let (texts, now) = (self.texts(cx), cx.global::<Environment>().settings.spellcheck_language);
        let name = texts.get("statusBar.spellcheck");
        let short = match now {
            SpellcheckLanguage::Disabled => texts.get("statusBar.spellcheck.short.off"),
            language => language.as_str().into(),
        };
        item("language", format!("{name}: {}", texts.get(&format!("statusBar.spellcheck.{}", now.as_str()))).into(), &Ink::Quiet, colors)
            .gap_1()
            .tooltip(hint(name))
            .child(self.bar.language.mark())
            .child(picture("spell-check", 12., &Ink::Quiet, colors))
            .child(short.to_uppercase())
            .on_click(cx.listener(|this, _, window, cx| this.open_languages(window, cx)))
    }

    /// How far the user is from the goal of the day.
    fn goal(&self, colors: &Palette, cx: &Context<Self>) -> Option<AnyElement> {
        let environment = cx.global::<Environment>();
        let goal = environment.settings.daily_word_goal;
        if goal <= 0. {
            return None;
        }
        let texts = &environment.texts;
        let words = cx.global::<Writing>().words_today();
        let percent = (words as f64 / goal * 100.).round().min(100.);
        let clear = texts.get("status.clearGoal");
        let shown = div().child(format!("{percent}%")).when(words as f64 >= goal, |text| text.text_color(color(colors.success)));
        let goal_shown = format!("({}/{})", texts.number(words), texts.number(goal as usize));
        let clear = crate::ui::small_icon_button("clear-goal", ("x", 12.), clear, colors)
            .debug_selector(|| "clear-goal".into())
            .on_click(|_, _, cx| settings_panel::change(cx, |settings| settings.daily_word_goal = 0.));
        let progress = self.progress(words, goal, colors, cx).w(px(64.));
        Some(div().flex().flex_none().items_center().gap_1p5().child(progress).child(shown).child(goal_shown).child(clear).into_any_element())
    }

    /// The button to choose the goal of the day, or the field where one writes it.
    fn goal_setter(&self, colors: &Palette, window: &Window, cx: &Context<Self>) -> AnyElement {
        let texts = self.texts(cx);
        let Some((field, _)) = &self.bar.goal else {
            return item("set-goal", texts.get("status.setGoal"), &Ink::Quiet, colors)
                .gap_1()
                .tooltip(hint(texts.get("status.setGoal")))
                .child(picture("target", 10., &Ink::Quiet, colors))
                .child(texts.get("status.goal"))
                .on_click(cx.listener(|this, _, window, cx| this.write_goal(window, cx)))
                .into_any_element();
        };
        let edge = if gpui::Focusable::focus_handle(field, cx).is_focused(window) { colors.primary } else { colors.control_border };
        let input = div()
            .key_context("Overlay")
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.end_goal(false, window, cx)))
            .w(px(64.))
            .h(px(24.))
            .px_1()
            .py(px(3.))
            .rounded_sm()
            .border_1()
            .border_color(color(edge))
            .bg(color(colors.secondary))
            .child(field.clone());
        let set = item("goal-set", texts.get("common.set"), &Ink::Quiet, colors)
            .mx_0()
            .px_0()
            .text_color(color(colors.primary))
            .child(texts.get("common.set"))
            .on_click(cx.listener(|this, _, window, cx| this.end_goal(true, window, cx)));
        div().flex().flex_none().items_center().gap_1().child(input).child(set).into_any_element()
    }

    fn write_goal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(doc) = lettera_doc::plain::document("") else { return };
        let [label, placeholder] = ["status.setGoal", "status.goalPlaceholder"].map(|key| self.texts(cx).get(key));
        let style = field_style(&palette(window, cx), px(11.), cx);
        let field = cx.new(|cx| EditorView::field(doc, label, placeholder, style, window, cx));
        let events = cx.subscribe_in(&field, window, |this, _, event, window, cx| {
            if matches!(event, EditorEvent::Submitted) {
                this.end_goal(true, window, cx);
            }
        });
        window.focus(&gpui::Focusable::focus_handle(&field, cx), cx);
        self.bar.goal = Some((field, events));
        cx.notify();
    }

    /// The user wrote the goal, or gave up.
    fn end_goal(&mut self, wanted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((field, _)) = self.bar.goal.take() else { return };
        // «1.000» is a thousand.
        let digits: String = field.read(cx).text().chars().filter(|c| !c.is_whitespace() && !matches!(c, '.' | ',')).collect();
        if let Some(goal) = digits.parse::<u32>().ok().filter(|goal| wanted && *goal > 0) {
            settings_panel::change(cx, |settings| settings.daily_word_goal = goal.into());
        }
        self.give_keys(window, cx);
        cx.notify();
    }

    /// If the document is being saved, was just saved, or is to be.
    fn save_state(&self, is_unsaved: bool, colors: &Palette, cx: &Context<Self>) -> Option<impl IntoElement + use<>> {
        let (key, picture, ink) = if self.saving > 0 {
            ("editor.saving", Some("loader-circle"), colors.muted_foreground)
        } else if self.bar.saved.is_some() {
            ("editor.saved", Some("check"), colors.success)
        } else if is_unsaved {
            ("editor.unsaved", None, colors.muted_foreground)
        } else {
            return None;
        };
        let (text, ink) = (self.texts(cx).get(key), color(ink));
        Some(
            div()
                .id("save-state")
                .role(Role::Status)
                .spoken()
                .aria_label(text.clone())
                .flex()
                .flex_none()
                .items_center()
                .gap_1()
                .text_color(ink)
                .children(picture.map(|name| sized(name, 10., ink)))
                .child(text),
        )
    }

    /// Says that a document was saved, for a while.
    pub(crate) fn say_saved(&mut self, cx: &mut Context<Self>) {
        self.bar.saved = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAID_FOR).await;
            this.update(cx, |this, cx| {
                this.bar.saved = None;
                cx.notify();
            })
            .ok();
        }));
    }
}
