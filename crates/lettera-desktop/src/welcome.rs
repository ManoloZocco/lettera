//! The first window: a few settings, and beside them a sheet that has them at once. The sheet is an editor as the others.

use gpui::{
    AnyElement, App, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, Role, ScrollHandle, SharedString,
    Subscription, Window, div, prelude::*, px, relative, rgba,
};
use lettera_config::settings::{EditorWidth, Settings};
use lettera_doc::{Node, Selection};
use lettera_editor::{EditorEvent, EditorView, Style};
use lettera_formats::html;
use lettera_lang::count;
use lettera_theme::Palette;

use crate::shade::{Shade, Shaded as _};
use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::menus::{FocusNext, FocusPrevious};
use crate::modes::{Mode, Modes};
use crate::palette::Dismiss;
use crate::settings_controls::control;
use crate::settings_panel;
use crate::settings_rows::{Rows, languages, own_fonts};
use crate::ui::{button, option, outlined, plain, step_inside, switch};
use crate::{Environment, Texts, keys};

/// The user is done.
pub struct Done;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Hello,
    Look,
    Type,
    Study,
    Modes,
    Ready,
}

impl Step {
    const ALL: [Self; 6] = [Self::Hello, Self::Look, Self::Type, Self::Study, Self::Modes, Self::Ready];

    fn text(self, part: &str, texts: &Texts) -> SharedString {
        let name = ["hello", "look", "type", "study", "modes", "ready"][self as usize];
        texts.get(&format!("welcome.{name}.{part}"))
    }
}

/// The ways of writing, and the last part of the keys of their texts.
const MODES: [(Mode, &str); 4] = [(Mode::Normal, "normal"), (Mode::Focus, "focus"), (Mode::Dialogue, "dialogue"), (Mode::Page, "distraction")];

pub struct Welcome {
    step: Step,
    sheet: Entity<EditorView>,
    modes: Modes,
    is_card: bool,
    focus: FocusHandle,
    next: FocusHandle,
    scroll: ScrollHandle,
    _events: Subscription,
}

impl EventEmitter<Done> for Welcome {}

impl Focusable for Welcome {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.next.clone()
    }
}

/// What is written in the sheet. The texts can be of the community: they are not HTML.
fn page(texts: &Texts) -> Option<Node> {
    let text = |key: &str| {
        let text = texts.get(&format!("welcome.preview.{key}"));
        text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
    };
    let source = format!(
        "<h1>{}</h1><p>{} <strong>{}</strong></p><p>{}</p><p>{} {}</p><blockquote><p>{}</p><p><em>{}</em></p></blockquote><p>{}</p>\
         <ul><li><p>{}</p></li><li><p>{}</p></li><li><p>{}</p></li></ul><p><em>{}</em></p>",
        text("title"),
        text("lead"),
        text("leadEmphasis"),
        text("body"),
        text("dialogueQuote"),
        text("dialogueTail"),
        text("quote"),
        text("quoteAuthor"),
        text("listIntro"),
        text("item1"),
        text("item2"),
        text("item3"),
        text("closing"),
    );
    Node::from_model(&html::to_document(&source).ok()?).ok()
}

/// Where the text about the settings starts: what the ways of writing light.
fn lit(doc: &Node) -> usize {
    doc.content().iter().take(2).map(Node::size).sum::<usize>() + 1
}

impl Welcome {
    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let doc = page(&cx.global::<Environment>().texts)?;
        Some(cx.new(|cx| {
            let (sheet, events) = Self::sheet(doc, window, cx);
            Self {
                step: Step::Hello,
                sheet,
                modes: Modes::default(),
                is_card: false,
                focus: cx.focus_handle(),
                next: cx.focus_handle().tab_index(0).tab_stop(true),
                scroll: ScrollHandle::new(),
                _events: events,
            }
        }))
    }

    fn sheet(doc: Node, window: &mut Window, cx: &mut Context<Self>) -> (Entity<EditorView>, Subscription) {
        let (at, style) = (lit(&doc), Self::style(false, window, cx));
        let sheet = cx.new(|cx| {
            let mut view = EditorView::new(doc, style, window, cx);
            view.select(Selection::cursor(at), window, cx);
            view
        });
        let events = cx.subscribe(&sheet, |_, _, event, cx| match event {
            EditorEvent::Changed => cx.notify(),
            EditorEvent::OpenLink(link) => cx.open_url(link),
            _ => {}
        });
        (sheet, events)
    }

    fn style(is_card: bool, window: &Window, cx: &App) -> Style {
        let style = look::style(false, &look::palette(window, cx), cx);
        if is_card { Style { size: style.size * 0.66, side: px(24.), top: px(26.), ..style } } else { style }
    }

    #[cfg(test)]
    pub fn sheet_view(&self) -> &Entity<EditorView> {
        &self.sheet
    }

    /// The settings are others: the sheet has them. What the user wrote in it stays, but in another language it starts again.
    pub fn settings_changed(&mut self, new_language: bool, window: &mut Window, cx: &mut Context<Self>) {
        if new_language && let Some(doc) = page(&cx.global::<Environment>().texts) {
            (self.sheet, self._events) = Self::sheet(doc, window, cx);
        }
        self.show_modes(window, cx);
    }

    fn show_modes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = self.step == Step::Modes;
        let is_card = on && self.is_card;
        let style = Self::style(is_card, window, cx);
        let normal = Modes::default();
        let modes = if on && !is_card { &self.modes } else { &normal };
        self.sheet.update(cx, |view, cx| {
            view.set_style(style, cx);
            modes.give(view, false, cx);
            if modes.typewriter {
                // The line comes where the others will be.
                view.select(view.editor().state().selection(), window, cx);
            }
        });
        cx.notify();
    }

    fn go_to(&mut self, step: Step, window: &mut Window, cx: &mut Context<Self>) {
        self.step = step;
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        // The button that was pressed can be not there any more.
        window.focus(&self.next, cx);
        self.show_modes(window, cx);
    }

    /// The step after this one, or before.
    fn beside(&self, forward: bool) -> Option<Step> {
        let at = self.step as usize;
        Step::ALL.get(if forward { at + 1 } else { at.checked_sub(1)? }).copied()
    }

    fn advance(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.beside(true) {
            Some(step) => self.go_to(step, window, cx),
            None => Self::finish(cx),
        }
    }

    fn finish(cx: &mut Context<Self>) {
        if !cx.global::<Environment>().settings.welcome_seen {
            settings_panel::change(cx, |settings| settings.welcome_seen = true);
        }
        cx.emit(Done);
    }

    /// The arrows change the step, but where they are for something else.
    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let forward = match event.keystroke.key.as_str() {
            "right" => true,
            "left" => false,
            _ => return,
        };
        if !event.keystroke.modifiers.modified()
            && (self.next.is_focused(window) || self.focus.is_focused(window))
            && let Some(step) = self.beside(forward)
        {
            self.go_to(step, window, cx);
        }
    }

    /// Some settings, one below the other.
    fn settings(&self, rows: Rows, colors: &Palette, cx: &App) -> Vec<AnyElement> {
        let rows = rows.rows.iter().map(|row| {
            let about = row.about.clone().map(|about| quiet(about, colors).id((row.id, 100usize)));
            named(row.label.clone()).child(div().flex().child(control(row, colors, cx))).children(about).into_any_element()
        });
        rows.collect()
    }

    fn content(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let mut rows = Rows::new(environment);
        match self.step {
            Step::Hello => {
                let (own, others) = languages(environment);
                rows.choices("welcome.hello.language", Some("welcome.hello.languageHint"), |s| &mut s.language, own.into_iter().chain(others));
                let mut parts = self.settings(rows, colors, cx);
                parts.extend(["point1", "point2"].map(|point| feature("hello", point, None, colors, texts)));
                parts
            }
            Step::Look => {
                rows.colors("welcome.look.theme", "welcome.look.accent");
                self.settings(rows, colors, cx)
            }
            Step::Type => {
                rows.choices("welcome.type.font", None, |s| &mut s.font_family, own_fonts(texts));
                let size = rows.now.font_size;
                rows.steps("welcome.type.size", None, (size, 1.), (12., 28.), format!("{size} px"), Settings::set_font_size);
                rows.spacing("welcome.type.lineHeight", |s| &mut s.line_height);
                rows.spacing("welcome.type.paragraphSpacing", |s| &mut s.paragraph_spacing);
                let widths = EditorWidth::ALL.iter().map(|width| (*width, texts.get(&format!("settings.editor.{}", width.as_str()))));
                rows.choices("welcome.type.width", Some("welcome.type.hint"), |s| &mut s.editor_width, widths);
                self.settings(rows, colors, cx)
            }
            Step::Study => {
                let vault = rows.now.vault_folder.clone();
                let without = ("welcome.study.noFolder", "settings.saving.removeVault");
                rows.folder("welcome.study.vault", "welcome.study.vaultHint", without, vault, |s, folder| s.vault_folder = folder);
                let goals = [0., 300., 500., 1000.].map(|goal| {
                    let name = if goal == 0. { texts.get("welcome.study.goalNone") } else { texts.with("welcome.study.goalWords", "count", &goal.to_string()) };
                    (goal, name)
                });
                rows.choices("welcome.study.goal", Some("welcome.study.goalHint"), |s| &mut s.daily_word_goal, goals);
                self.settings(rows, colors, cx)
            }
            Step::Modes => self.ways(colors, cx),
            Step::Ready => {
                let keys = [
                    ("palette", Some("view.commandPalette")),
                    ("split", Some("view.splitToggle")),
                    ("pomodoro", None),
                    ("search", None),
                    ("export", None),
                    ("shortcuts", Some("app.settings")),
                ];
                let keys = keys.map(|(point, command)| (point, command.and_then(|command| if command == "app.settings" { Some(keys::shown("Mod+,")) } else { keys::of(command, &environment.shortcuts) })));
                keys.map(|(point, keys)| feature("ready", point, keys, colors, texts)).into()
            }
        }
    }

    /// The ways of writing, to try on the sheet.
    fn ways(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let keys = |command| keys::of(command, &environment.shortcuts);
        let now = MODES.iter().find(|(mode, _)| *mode == self.modes.mode).map_or("normal", |(_, name)| *name);
        let about = if self.is_card { texts.get("welcome.modes.suspended") } else { texts.get(&format!("welcome.modes.explain.{now}")) };
        let title = texts.get("welcome.modes.writingMode");
        let names = MODES.map(|(mode, name)| (mode, texts.get(&format!("welcome.modes.{name}Short"))));
        let ways = ["mode.focus", "mode.dialogueFocus", "mode.distractionFree"].into_iter().filter_map(keys);
        let ways = div().flex().gap_1().children(ways.map(|keys| key_cap(keys, colors)));
        let how = texts.with("welcome.modes.howTo", "shortcut", &keys("view.commandPalette").unwrap_or_default());
        let switches = [("typewriter", keys("mode.typewriter"), self.modes.typewriter), ("cards", None, self.is_card)].map(|(name, keys, on)| {
            let part = |part| texts.get(&format!("welcome.modes.{name}.{part}"));
            (name, part("title"), part("body"), keys, on)
        });

        let suspended = self.is_card;
        let modes = names.into_iter().enumerate().map(|(ix, (mode, name))| {
            option(("welcome-mode", ix), name.clone(), mode == self.modes.mode, colors).child(name).when(suspended, |button| button.opacity(0.5)).when(
                !suspended,
                |button| {
                    button.on_click(cx.listener(move |this, _, window, cx| {
                        this.modes.mode = mode;
                        this.show_modes(window, cx);
                    }))
                },
            )
        });
        let modes = div().id("welcome-modes").role(Role::Group).aria_label(title.clone()).flex().flex_wrap().gap_1().children(modes);
        let mut parts = vec![named(title).child(modes).child(ways).child(quiet(about, colors)).into_any_element()];
        for (name, title, body, keys, on) in switches {
            let is_typewriter = name == "typewriter";
            let id = if is_typewriter { "welcome-typewriter" } else { "welcome-cards" };
            let is_off = is_typewriter && suspended;
            let change = cx.listener(move |this, _: &ClickEvent, window, cx| {
                if is_typewriter {
                    this.modes.typewriter = !this.modes.typewriter;
                } else {
                    this.is_card = !this.is_card;
                }
                this.show_modes(window, cx);
            });
            let switch = switch(id, title.clone(), on, colors);
            let words = div().flex_1().min_w_0().child(heading(div().child(title), keys, colors)).child(quiet(body, colors));
            let row = div().flex().items_start().gap_3().child(words).child(if is_off { switch.opacity(0.5) } else { switch.on_click(change) });
            parts.push(row.into_any_element());
        }
        parts.push(quiet(how, colors).into_any_element());
        parts
    }

    /// The sheet, with a window around it.
    fn stage(&self, colors: &Palette, cx: &App) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let border = color(colors.border);
        let trying = self.step == Step::Modes;
        let (is_card, is_page) = (trying && self.is_card, trying && !self.is_card && self.modes.mode == Mode::Page);
        let text = |key: &str| texts.get(&format!("welcome.preview.{key}"));
        let bar = || div().flex_none().flex().items_center().gap_4().h(px(34.)).px_4().text_size(px(11.)).text_color(color(colors.muted_foreground));
        let name = bar().border_b_1().border_color(border).child(text("filename"));
        let counts = count::document(&self.sheet.read(cx).editor().state().doc().to_model());
        let minutes = if counts.words == 0 { 0 } else { count::reading_minutes(counts.words) };
        let counts = [("words", counts.words), ("characters", counts.characters), ("minutes", minutes)];
        let counts = counts.map(|(key, value)| div().debug_selector(|| format!("welcome-{key}-{value}")).child(format!("{} {}", texts.number(value), text(key))));
        let foot = bar().border_t_1().border_color(border).children(counts).child(div().flex_1()).child(text("hint"));
        let sheet = if is_card {
            let card = div().w(px(300.)).h(px(375.)).max_h_full().overflow_hidden().rounded_2xl().shade(Shade::Large).border_1().border_color(border);
            let card = card.bg(color(colors.background)).relative().child(self.sheet.clone());
            let number = div().absolute().bottom(px(10.)).w_full().text_center().text_size(px(10.)).text_color(color(colors.muted_foreground));
            div().size_full().flex().items_center().justify_center().bg(color(colors.muted)).child(card.child(number.child("1 / 4")))
        } else {
            div().size_full().child(self.sheet.clone())
        };
        let hint = div().flex_none().p_2().text_center().text_size(px(11.)).text_color(color(colors.muted_foreground));
        let hint = hint.child(texts.get("welcome.modes.distraction.hint"));
        div()
            .id("welcome-stage")
            .role(Role::Group)
            .aria_label(text("aria"))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .border_color(border)
            .when(!is_page, |stage| stage.child(name))
            .child(div().flex_1().min_h_0().child(sheet))
            .when(!is_page, |stage| stage.child(foot))
            .when(is_page, |stage| stage.child(hint))
            .into_any_element()
    }

    /// The name of the step, a dot for each one and where to go.
    fn foot(&self, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let count = Step::ALL.len().to_string();
        let names = Step::ALL.map(|step| {
            let name = texts.with("welcome.stepAria", "current", &(step as usize + 1).to_string());
            SharedString::from(name.replace("{{total}}", &count).replace("{{title}}", &step.text("eyebrow", texts)))
        });
        let (label, back) = (texts.get("welcome.stepsLabel"), texts.get("welcome.back"));
        let next = texts.get(if self.beside(true).is_some() { "welcome.next" } else { "welcome.start" });
        let dots = Step::ALL.into_iter().zip(names).map(|(step, name)| {
            let (is_now, is_done) = (step == self.step, (step as usize) < self.step as usize);
            let dot = div().h(px(6.)).w(px(if is_now { 18. } else { 6. })).rounded_full();
            let dot = dot.bg(color(if is_now || is_done { colors.primary } else { colors.border }));
            button(("welcome-step", step as usize), name, colors)
                .debug_selector(|| format!("welcome-step-{}", step as usize))
                .aria_selected(is_now)
                .child(dot)
                .on_click(cx.listener(move |this, _, window, cx| this.go_to(step, window, cx)))
        });
        let dots = div().id("welcome-steps").role(Role::Group).aria_label(label).flex().items_center().children(dots);
        let back = self.beside(false).map(|step| {
            outlined("welcome-back", back, colors)
                .debug_selector(|| "welcome-back".into())
                .on_click(cx.listener(move |this, _, window, cx| this.go_to(step, window, cx)))
        });
        let next = button("welcome-next", next.clone(), colors)
            .debug_selector(|| "welcome-next".into())
            .track_focus(&self.next)
            .p_0()
            .child(div().px_3().py_1().rounded_lg().bg(color(colors.primary)).text_color(color(colors.primary_foreground)).child(next))
            .on_click(cx.listener(|this, _, window, cx| this.advance(window, cx)));
        div().flex_none().pt_3().flex().items_center().justify_between().child(dots).child(div().flex().gap_2().children(back).child(next)).into_any_element()
    }
}

fn quiet(text: SharedString, colors: &Palette) -> gpui::Stateful<gpui::Div> {
    plain(text).text_size(px(12.)).text_color(color(colors.muted_foreground))
}

fn named(name: SharedString) -> gpui::Div {
    div().flex().flex_col().gap_1p5().child(div().font_weight(FontWeight::MEDIUM).child(name))
}

fn key_cap(keys: SharedString, colors: &Palette) -> gpui::Div {
    div().px_1p5().rounded_lg().border_1().border_color(color(colors.border)).text_size(px(11.)).text_color(color(colors.muted_foreground)).child(keys)
}

fn heading(title: impl Styled + IntoElement, keys: Option<SharedString>, colors: &Palette) -> gpui::Div {
    div().flex().items_center().gap_2().child(title.font_weight(FontWeight::MEDIUM)).children(keys.map(|keys| key_cap(keys, colors)))
}

/// Something that the app does, and its keys.
fn feature(step: &str, point: &str, keys: Option<SharedString>, colors: &Palette, texts: &Texts) -> AnyElement {
    let text = |part| texts.get(&format!("welcome.{step}.{point}.{part}"));
    let body = text("body").replace("{{shortcut}}", keys.as_deref().unwrap_or_default());
    div().child(heading(plain(text("title")), keys, colors)).child(quiet(body.into(), colors)).into_any_element()
}

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let view = window.viewport_size();
        // One above the other, if there is no room for two columns.
        let is_narrow = view.width < px(940.) || view.height < px(620.);
        let texts = &cx.global::<Environment>().texts;
        let (title, eyebrow, about) = (self.step.text("title", texts), self.step.text("eyebrow", texts), self.step.text("subtitle", texts));
        let (skip, region) = (texts.get("welcome.skip"), texts.get("welcome.stepContent"));
        let said = texts.with("welcome.stepAnnouncement", "current", &(self.step as usize + 1).to_string());
        let said = said.replace("{{total}}", &Step::ALL.len().to_string()).replace("{{title}}", &title);
        let primary = color(colors.primary);
        let head = div()
            .flex()
            .flex_col()
            .gap_1()
            .child(div().text_size(px(12.)).text_color(primary).child(format!("{:02}  {eyebrow}", self.step as usize + 1)))
            .child(plain(title.clone()).role(Role::Heading).aria_level(1).text_size(px(24.)).font_weight(FontWeight::SEMIBOLD))
            .child(plain(about).text_color(color(colors.muted_foreground)));
        let skip = button("welcome-skip", skip.clone(), &colors)
            .debug_selector(|| "welcome-skip".into())
            .child(skip)
            .on_click(cx.listener(|_, _, _, cx| Self::finish(cx)));
        let brand = div().flex_none().flex().items_center().justify_between().child(div().font_weight(FontWeight::SEMIBOLD).child("Lettera")).child(skip);
        let content = self.content(&colors, cx);
        let body = div()
            .id("welcome-body")
            .role(Role::Group)
            .aria_label(region)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .flex()
            .flex_col()
            .gap_5()
            .child(head)
            .children(content);
        let side = div()
            .p_5()
            .flex()
            .flex_col()
            .gap_4()
            .min_h_0()
            .when_else(is_narrow, |side| side.h(relative(0.65)).w_full(), |side| side.w(px(420.)).h_full().flex_none())
            .child(brand)
            .child(body)
            .child(self.foot(&colors, cx));
        let stage = self.stage(&colors, cx);
        div()
            .key_context("Overlay")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| Self::finish(cx)))
            .on_action(cx.listener(|this, _: &FocusNext, window, cx| {
                step_inside(&this.focus, true, window, cx);
            }))
            .on_action(cx.listener(|this, _: &FocusPrevious, window, cx| {
                step_inside(&this.focus, false, window, cx);
            }))
            .on_key_down(cx.listener(|this, event, window, cx| this.key(event, window, cx)))
            // A click out of it does nothing: it is not to be lost by mistake.
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000055))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(13.))
            .text_color(color(colors.foreground))
            .child(
                div()
                    .id("welcome")
                    .role(Role::Dialog)
                    .aria_label(title)
                    .track_focus(&self.focus)
                    .w((view.width * 0.94).min(px(if is_narrow { 560. } else { 1040. })))
                    .h((view.height * 0.92).min(px(680.)))
                    .flex()
                    .when(is_narrow, |panel| panel.flex_col())
                    .overflow_hidden()
                    .rounded_2xl()
                    .shade(Shade::Larger)
                    .border_1()
                    .border_color(color(colors.border))
                    .bg(color(colors.background))
                    .child(side)
                    .child(div().flex_none().bg(color(colors.border)).when_else(is_narrow, |line| line.h(px(1.)).w_full(), |line| line.w(px(1.)).h_full()))
                    .child(stage)
                    .child(div().id("welcome-said").role(Role::Status).spoken().aria_label(said).absolute().size_0()),
            )
    }
}
