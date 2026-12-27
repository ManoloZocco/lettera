//! The first window: a few settings, and beside them a sheet that has them at once. The sheet is an editor as the others.
//! It looks as the one of the app of today (`src/components/welcome`).

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, Pixels, Role, ScrollHandle, SharedString,
    Stateful, Subscription, Window, black, div, linear_color_stop, linear_gradient, prelude::*, px, relative,
};
use lettera_config::settings::{AccentColor, EditorWidth, Settings, Spacing, ThemeMode};
use lettera_doc::{Node, Selection, Slice};
use lettera_editor::{Colors, EditorEvent, EditorView, Style};
use lettera_formats::html;
use lettera_lang::count;
use lettera_theme::{Palette, Theme};

use crate::scrollbar::Scrolls as _;
use crate::motion::{Enters as _, Pace};
use crate::ui::Disabled as _;
use crate::controls::{ACTION, Scale, Tone, Track, scale_slider};
use crate::icons::sized;
use crate::look::{self, color};
use crate::menus::{FocusNext, FocusPrevious};
use crate::modes::{Mode, Modes};
use crate::palette::Dismiss;
use crate::prose::prose;
use crate::settings_panel::{self, change, choose_folder};
use crate::settings_rows::{languages, own_fonts};
use crate::ui::{Reads as _, Spoken as _, bare, hint, step_inside, toggled};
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

/// The ways of writing, the last part of the keys of their texts, and their icons.
const MODES: [(Mode, &str, &str); 4] =
    [(Mode::Normal, "normal", "pen"), (Mode::Focus, "focus", "eye"), (Mode::Dialogue, "dialogue", "message-square-quote"), (Mode::Page, "distraction", "maximize")];

/// How round the window is, inside its edge. What has a color is as round, or its corners would come out.
const ROUND: Pixels = px(17.);

/// The corners of the paper are round, and those of what is on it are not: it starts after them.
const CORNER: Pixels = px(3.);

/// The words of a day to choose from.
const GOALS: [f64; 4] = [0., 300., 500., 1000.];

/// How large the text can be here. The settings go further.
const SIZES: (f64, f64) = (14., 24.);

pub struct Welcome {
    step: Step,
    sheet: Entity<EditorView>,
    modes: Modes,
    is_card: bool,
    focus: FocusHandle,
    next: FocusHandle,
    scroll: ScrollHandle,
    /// If the sheet is under the rest, with less around its text.
    is_narrow: bool,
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
                is_narrow: is_narrow(window),
                _events: events,
            }
        }))
    }

    fn sheet(doc: Node, window: &mut Window, cx: &mut Context<Self>) -> (Entity<EditorView>, Subscription) {
        let (at, style) = (lit(&doc), Self::style(false, window, cx));
        let sheet = cx.new(|cx| {
            let mut view = EditorView::new(doc, style, window, cx);
            view.select(Selection::cursor(at), window, cx);
            // It is seen from its start.
            view.scroll_to_block(0, px(0.), window, cx);
            view
        });
        let events = cx.subscribe(&sheet, |_, _, event, cx| match event {
            EditorEvent::Changed => cx.notify(),
            EditorEvent::OpenLink(link) => cx.open_url(link),
            _ => {}
        });
        (sheet, events)
    }

    /// The sheet has an edge of its own: what is around the text is less than in a window.
    fn style(is_card: bool, window: &Window, cx: &App) -> Style {
        let style = look::style(false, &look::palette(window, cx), cx);
        // The line of a quotation shows the color of the app.
        let colors = Colors { border: style.colors.accent, ..style.colors };
        let style = Style { airy: false, side_share: 1., measure: Pixels::MAX, colors, ..style };
        if is_card {
            Style { size: style.size * 0.66, side: px(24.), top: px(0.), bottom: px(0.), ..style }
        } else {
            let (side, top, bottom) = if is_narrow(window) { (22., 20., 22.) } else { (32., 30., 34.) };
            Style { side: px(side) - CORNER, top: px(top) - CORNER, bottom: px(bottom) - CORNER, ..style }
        }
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
            } else if on {
                view.scroll_to_block(0, px(0.), window, cx);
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
        self.sheet.update(cx, |view, cx| view.scroll_to_block(0, px(0.), window, cx));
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

    fn content(&self, look: &Looks, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let environment = cx.global::<Environment>();
        let (texts, settings, colors) = (&environment.texts, &environment.settings, &look.colors);
        let text = |key: &str| texts.get(&format!("welcome.{key}"));
        match self.step {
            Step::Hello => {
                let (own, others) = languages(environment);
                let all: Vec<_> = own.into_iter().chain(others).collect();
                let now = all.iter().position(|(code, _)| *code == settings.language);
                let names = all.iter().map(|(_, name)| (name.clone(), None)).collect();
                let set = move |ix: usize, _: &mut Window, cx: &mut App| change(cx, |settings| settings.language = all[ix].0.clone());
                let pills = pills("welcome.hello.language", text("hello.language"), names, now, false, Rc::new(set), colors);
                let points = [("point1", "pen-line"), ("point2", "wand-sparkles")].map(|(point, icon)| feature("hello", (point, icon), None, look, texts));
                vec![
                    field(text("hello.language"), None, pills, Some(text("hello.languageHint")), colors).into_any_element(),
                    div().flex().flex_col().gap(px(2.)).children(points).into_any_element(),
                ]
            }
            Step::Look => {
                let themes = ThemeMode::ALL.iter().enumerate().map(|(ix, mode)| {
                    let label = texts.get(&format!("themes.{}", mode.as_str()));
                    theme_tile(ix, *mode, label, *mode == settings.theme_mode, look)
                });
                let themes = group("welcome.look.theme", text("look.theme")).grid().grid_cols(5).gap(px(7.)).children(themes);
                let accents = AccentColor::ALL.iter().enumerate().map(|(ix, accent)| {
                    let label = texts.get(&format!("themes.accent.{}", accent.as_str()));
                    accent_dot(ix, *accent, label, *accent == settings.accent_color, look)
                });
                // The ring around the first one is out of it.
                let accents = group("welcome.look.accent", text("look.accent")).flex().flex_wrap().gap(px(9.)).px(px(6.)).children(accents);
                vec![
                    field(text("look.theme"), None, themes, None, colors).into_any_element(),
                    field(text("look.accent"), None, accents, Some(text("look.hint")), colors).into_any_element(),
                ]
            }
            Step::Type => {
                let fonts = own_fonts(texts).into_iter().enumerate().map(|(ix, (font, label))| {
                    let selected = font == settings.font_family;
                    let name = div().font_family(look::family(&font, cx)).child(label.clone());
                    press(("welcome.type.font", ix), label, if selected { Tone::Primary } else { Tone::Outline }, look)
                        .debug_selector(|| format!("welcome.type.font-{ix}"))
                        .justify_start()
                        .aria_toggled(toggled(selected))
                        .when(selected, |button| button.child(sized("check", 12., color(colors.primary_foreground))))
                        .child(name)
                        .on_click(move |_, _, cx| change(cx, |settings| settings.font_family = font.clone()))
                });
                let fonts = group("welcome.type.font", text("type.font")).grid().grid_cols(2).gap(px(6.)).children(fonts);
                let size = settings.font_size;
                let scale = Scale { value: size, range: SIZES, step: 1., arrow: 1., text: format!("{size} px").into() };
                let set = Rc::new(|to: f64, _: &mut Window, cx: &mut App| change(cx, |settings| settings.set_font_size(to)));
                let line = scale_slider("welcome.type.size", text("type.size"), scale, Track::Filled, false, set, colors);
                let named = |key: &str| (texts.get(&format!("settings.editor.{key}")), None);
                let spaced = |id: &'static str, now: Spacing, set: fn(&mut Settings, Spacing)| {
                    const ALL: [(Spacing, &str); 3] = [(Spacing::Compact, "compact"), (Spacing::Normal, "normal"), (Spacing::Airy, "airy")];
                    let (names, now) = (ALL.map(|(_, key)| named(key)).into(), ALL.iter().position(|(spacing, _)| *spacing == now));
                    let label = texts.get(id);
                    let set = Rc::new(move |ix: usize, _: &mut Window, cx: &mut App| change(cx, |settings| set(settings, ALL[ix].0)));
                    field(label.clone(), None, pills(id, label, names, now, false, set, colors), None, colors).into_any_element()
                };
                let widths = EditorWidth::ALL.iter().map(|width| named(width.as_str())).collect();
                let now = EditorWidth::ALL.iter().position(|width| *width == settings.editor_width);
                let set = Rc::new(|ix: usize, _: &mut Window, cx: &mut App| change(cx, |settings| settings.editor_width = EditorWidth::ALL[ix]));
                let widths = pills("welcome.type.width", text("type.width"), widths, now, false, set, colors);
                vec![
                    field(text("type.font"), None, fonts, None, colors).into_any_element(),
                    field(text("type.size"), Some(format!("{size}px").into()), line, None, colors).into_any_element(),
                    spaced("welcome.type.lineHeight", settings.line_height, |settings, to| settings.line_height = to),
                    spaced("welcome.type.paragraphSpacing", settings.paragraph_spacing, |settings, to| settings.paragraph_spacing = to),
                    field(text("type.width"), None, widths, Some(text("type.hint")), colors).into_any_element(),
                ]
            }
            Step::Study => {
                let goals = GOALS.map(|goal| {
                    let name = if goal == 0. { text("study.goalNone") } else { texts.with("welcome.study.goalWords", "count", &goal.to_string()) };
                    (name, None)
                });
                let now = GOALS.iter().position(|goal| *goal == settings.daily_word_goal);
                let set = Rc::new(|ix: usize, _: &mut Window, cx: &mut App| change(cx, |settings| settings.daily_word_goal = GOALS[ix]));
                let goals = pills("welcome.study.goal", text("study.goal"), goals.into(), now, false, set, colors);
                vec![
                    field(text("study.vault"), None, vault(&settings.vault_folder, texts, look), Some(text("study.vaultHint")), colors).into_any_element(),
                    field(text("study.goal"), None, goals, Some(text("study.goalHint")), colors).into_any_element(),
                ]
            }
            Step::Modes => self.ways(look, cx),
            Step::Ready => {
                let points = [
                    ("palette", "command", Some("view.commandPalette")),
                    ("split", "columns2", Some("view.splitToggle")),
                    ("pomodoro", "timer", None),
                    ("search", "search", None),
                    ("export", "file-down", None),
                    ("shortcuts", "keyboard", Some("view.shortcuts")),
                ];
                let points = points.map(|(point, icon, command)| {
                    let keys = command.and_then(|command| keys::of(command, &environment.shortcuts));
                    feature("ready", (point, icon), keys, look, texts)
                });
                vec![div().flex().flex_col().gap(px(2.)).children(points).into_any_element()]
            }
        }
    }

    /// The ways of writing, to try on the sheet.
    fn ways(&self, look: &Looks, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let environment = cx.global::<Environment>();
        let (texts, colors) = (&environment.texts, &look.colors);
        let keys = |command| keys::of(command, &environment.shortcuts);
        let at = MODES.iter().position(|(mode, ..)| *mode == self.modes.mode);
        let about = match at {
            Some(ix) if !self.is_card => texts.get(&format!("welcome.modes.explain.{}", MODES[ix].1)),
            _ => texts.get("welcome.modes.suspended"),
        };
        let title = texts.get("welcome.modes.writingMode");
        let names = MODES.map(|(_, name, icon)| (texts.get(&format!("welcome.modes.{name}Short")), Some(icon)));
        let caps = ["mode.focus", "mode.dialogueFocus", "mode.distractionFree"].into_iter().filter_map(keys);
        let caps = div().flex().gap(px(5.)).mt_2().children(caps.map(|keys| key_cap(keys, colors)));
        let how = texts.with("welcome.modes.howTo", "shortcut", &keys("view.commandPalette").unwrap_or_default());
        let part = |name: &str, part: &str| texts.get(&format!("welcome.modes.{name}.{part}"));
        let switches = [("typewriter", "align-center", keys("mode.typewriter"), self.modes.typewriter), ("cards", "layout-template", None, self.is_card)]
            .map(|(name, icon, keys, on)| (name, icon, part(name, "title"), part(name, "body"), keys, on));

        let this = cx.weak_entity();
        let set = move |ix: usize, window: &mut Window, cx: &mut App| {
            // The view goes only with the window.
            let _ = this.update(cx, |this, cx| {
                this.modes.mode = MODES[ix].0;
                this.show_modes(window, cx);
            });
        };
        let pills = pills("welcome-mode", title.clone(), names.into(), at, self.is_card, Rc::new(set), colors);
        let modes = field(title, None, div().child(pills).child(caps), Some(about), colors);
        let switches = switches.map(|(name, icon, title, body, keys, on)| {
            let is_typewriter = name == "typewriter";
            let row = mode_switch(if is_typewriter { "welcome-typewriter" } else { "welcome-cards" }, icon, (title, body), keys, on, look);
            if is_typewriter && self.is_card {
                return row.opacity(0.45).cursor_default().disabled();
            }
            row.tab_index(0).on_click(cx.listener(move |this, _, window, cx| {
                let on = if is_typewriter { &mut this.modes.typewriter } else { &mut this.is_card };
                *on = !*on;
                this.show_modes(window, cx);
            }))
        });
        let how = div().mt(px(-6.)).child(quiet("welcome-how", how, colors));
        vec![modes.into_any_element(), div().flex().flex_col().gap_1().children(switches).into_any_element(), how.into_any_element()]
    }

    /// The sheet, with a window around it.
    fn stage(&self, look: &Looks, window: &Window, cx: &App) -> AnyElement {
        let (environment, colors) = (cx.global::<Environment>(), &look.colors);
        let texts = &environment.texts;
        let (strong, border, primary, back) = (color(colors.foreground), color(colors.border), color(colors.primary), color(colors.background));
        let gray = color(colors.muted_foreground);
        let trying = self.step == Step::Modes;
        let (is_card, is_page) = (trying && self.is_card, trying && !self.is_card && self.modes.mode == Mode::Page);
        let text = |key: &str| texts.get(&format!("welcome.preview.{key}"));
        let bar = || div().flex_none().flex().items_center().h(px(34.)).text_size(px(10.5)).text_color(gray).border_color(border.opacity(0.45));
        let dots = div().flex().gap(px(5.)).children([(); 3].map(|()| div().size_2().rounded_full().bg(strong.opacity(0.14))));
        let name = div().flex_1().flex().items_center().justify_center().gap(px(5.)).child(sized("file-text", 11., gray)).child(text("filename"));
        let name = bar().gap_2().px_3().border_b_1().child(dots).child(name);

        let counts = count::document(&self.sheet.read(cx).editor().state().doc().to_model());
        let minutes = if counts.words == 0 { 0 } else { count::reading_minutes(counts.words) };
        let counts = [("words", counts.words), ("characters", counts.characters), ("minutes", minutes)].map(|(key, value)| {
            let number = div().font_weight(FontWeight::SEMIBOLD).text_color(strong.opacity(0.85)).child(texts.number(value));
            div().debug_selector(|| format!("welcome-{key}-{value}")).flex().gap(px(3.)).child(number).child(text(key))
        });
        let try_it = div().flex_1().flex().justify_end().items_center().gap(px(5.)).child(sized("pen-line", 11., gray)).child(text("hint"));
        let foot = bar().gap(px(14.)).px(px(14.)).border_t_1().children(counts).child(try_it);

        let is_writing = self.sheet.focus_handle(cx).contains_focused(window, cx);
        let paper = div().relative().bg(back).border_1().border_color(if is_writing { primary.opacity(0.45) } else { border.opacity(0.55) });
        let halo = is_writing.then(|| {
            let out = px(-4.);
            div().absolute().top(out).bottom(out).left(out).right(out).rounded(px(13.)).border(px(3.)).border_color(primary.opacity(0.12))
        });
        let paper = if is_card {
            // A card has only what is in it: what comes after is of the next one.
            let number = div().absolute().bottom(px(12.)).left_0().right_0().text_center().text_size(px(9.)).text_color(gray.opacity(0.55)).child("1 / 4");
            let shown = div().w_full().h(self.card_height(window, cx)).flex_none().overflow_hidden().child(self.sheet.clone());
            paper.w(px(300.)).h(px(375.)).max_w_full().max_h_full().rounded(px(14.)).flex().flex_col().justify_center().pt(px(26.)).pb_8().child(shown).child(number)
        } else {
            let widest = look::style(false, colors, cx).measure;
            paper
                .size_full()
                .max_w(widest)
                .rounded(px(10.))
                .children(halo)
                .when(is_page, |paper| paper.bg(gpui::transparent_black()).border_color(gpui::transparent_black()))
                .child(div().size_full().p(CORNER).child(self.sheet.clone()))
        };
        let paper = if is_page { paper } else { paper.shadow(soft()) };
        let guide = (trying && !is_card && self.modes.typewriter).then(|| {
            let sign = div()
                .absolute()
                .right(px(10.))
                .top(px(-8.))
                .px(px(5.))
                .py(px(3.))
                .rounded(px(5.))
                .border_1()
                .border_color(primary.opacity(0.25))
                .bg(back)
                .text_size(px(9.))
                .line_height(px(9.))
                .text_color(primary)
                .child(texts.get("welcome.modes.typewriter.line").to_uppercase());
            let at = relative(environment.settings.typewriter_position as f32);
            div().absolute().left(-look.around).right(-look.around).top(at).h(px(1.)).border_t_1().border_dashed().border_color(primary.opacity(0.6)).child(sign)
        });
        let hint = is_page.then(|| {
            let hidden = back.opacity(0.);
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom_0()
                .rounded_br(ROUND)
                .when(look.is_narrow, |hint| hint.rounded_bl(ROUND))
                .pt(px(26.))
                .pb(px(10.))
                .px_3()
                .text_center()
                .text_size(px(10.))
                .text_color(gray)
                .bg(linear_gradient(180., linear_color_stop(hidden, 0.), linear_color_stop(back, 0.7)))
                .child(texts.get("welcome.modes.distraction.hint"))
        });
        let (top, bottom) = if look.is_narrow { (16., 0.) } else { (26., 30.) };
        let room = div().size_full().relative().flex().justify_center().items_center().child(paper).children(guide);
        div()
            .id("welcome-stage")
            .role(Role::Group)
            .aria_label(text("aria"))
            .relative()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .border_color(border.opacity(0.7))
            .rounded_br(ROUND)
            .map(|stage| if look.is_narrow { stage.w_full().h(relative(look.sheet_share)).rounded_bl(ROUND).border_t_1() } else { stage.h_full().w(relative(0.54)).rounded_tr(ROUND).border_l_1() })
            .when(!is_page, |stage| {
                let light = linear_gradient(180., linear_color_stop(primary.opacity(0.06), 0.), linear_color_stop(primary.opacity(0.), 1.));
                stage.bg(strong.opacity(0.03)).child(div().absolute().top_0().left_0().right_0().h(relative(0.4)).when(!look.is_narrow, |top| top.rounded_tr(ROUND)).bg(light)).child(name)
            })
            .child(div().flex_1().min_h_0().px(look.around).pt(px(top)).pb(px(bottom)).child(room))
            .when(!is_page, |stage| stage.child(foot))
            .children(hint)
            .into_any_element()
    }

    /// How tall the first three blocks are in a card.
    fn card_height(&self, window: &Window, cx: &App) -> Pixels {
        let doc = self.sheet.read(cx).editor().state().doc();
        let from = doc.content().iter().take(3).map(Node::size).sum();
        let first = doc.replace(from, doc.content().size(), &Slice::empty());
        let style = Self::style(true, window, cx);
        first.map_or(px(300.), |first| EditorView::height(&first, &style, px(298.) - style.side * 2., window)).min(px(315.))
    }

    /// A line for each step and where to go.
    fn foot(&self, look: &Looks, cx: &mut Context<Self>) -> AnyElement {
        let (texts, colors) = (&cx.global::<Environment>().texts, &look.colors);
        let (strong, primary) = (color(colors.foreground), color(colors.primary));
        let count = Step::ALL.len().to_string();
        let names = Step::ALL.map(|step| {
            let name = texts.with("welcome.stepAria", "current", &(step as usize + 1).to_string());
            SharedString::from(name.replace("{{total}}", &count).replace("{{title}}", &step.text("eyebrow", texts)))
        });
        let (label, back) = (texts.get("welcome.stepsLabel"), texts.get("welcome.back"));
        let is_last = self.beside(true).is_none();
        let next = texts.get(if is_last { "welcome.start" } else { "welcome.next" });
        let dots = Step::ALL.into_iter().zip(names).map(|(step, name)| {
            const DOT: &str = "welcome-dot";
            let ix = step as usize;
            let (is_now, is_done) = (step == self.step, ix < self.step as usize);
            let ink = if is_now { primary } else if is_done { primary.opacity(0.65) } else { strong.opacity(0.5) };
            let dot = div().h(px(5.)).w(px(if is_now { 20. } else { 6. })).rounded_full().bg(ink);
            bare(("welcome-step", ix), name, colors)
                .debug_selector(|| format!("welcome-step-{ix}"))
                .group(DOT)
                .tab_index(0)
                .size_6()
                .aria_selected(is_now)
                .child(dot.when(!is_now && !is_done, |dot| dot.group_hover(DOT, move |s| s.bg(strong))))
                .on_click(cx.listener(move |this, _, window, cx| this.go_to(step, window, cx)))
        });
        let dots = group("welcome-steps", label).flex().items_center().children(dots);
        let back = self.beside(false).map(|step| {
            press("welcome-back", back.clone(), Tone::Ghost, look)
                .debug_selector(|| "welcome-back".into())
                .child(sized("arrow-left", 13., color(colors.muted_foreground)).group_hover(ACTION, move |s| s.text_color(strong)))
                .child(back)
                .on_click(cx.listener(move |this, _, window, cx| this.go_to(step, window, cx)))
        });
        let next = press("welcome-next", next.clone(), Tone::Primary, look)
            .debug_selector(|| "welcome-next".into())
            .track_focus(&self.next)
            .child(next)
            .when(!is_last, |button| button.child(sized("arrow-right", 13., color(colors.primary_foreground))))
            .on_click(cx.listener(|this, _, window, cx| this.advance(window, cx)));
        let (above, inside) = if look.is_narrow { (10., 12.) } else { (14., 16.) };
        div()
            .flex_none()
            .mt(px(above))
            .pt(px(inside))
            .border_t_1()
            .border_color(color(colors.border).opacity(0.6))
            .flex()
            .items_center()
            .justify_between()
            .child(dots)
            .child(div().flex().gap(px(7.)).children(back).child(next))
            .into_any_element()
    }
}

/// If there is no room for the sheet beside the rest.
fn is_narrow(window: &Window) -> bool {
    let view = window.viewport_size();
    view.width < px(940.) || view.height < px(620.)
}

/// How the window looks now.
struct Looks {
    colors: Palette,
    is_dark: bool,
    /// The sheet is below, and not beside.
    is_narrow: bool,
    /// How much of the window the sheet takes, if it is below.
    sheet_share: f32,
    /// What is at the sides of the sheet.
    around: Pixels,
}

/// The shadow of the sheet, `--shadow-soft`.
fn soft() -> Vec<gpui::BoxShadow> {
    vec![gpui::BoxShadow::new(px(0.), px(4.), black().opacity(0.06)).blur_radius(px(9.))]
}

fn group(id: &'static str, label: SharedString) -> Stateful<Div> {
    div().id((id, 1000_usize)).role(Role::Group).aria_label(label)
}

fn quiet(id: impl Into<gpui::ElementId>, text: SharedString, colors: &Palette) -> Stateful<Div> {
    div().id(id).reads(text.clone()).text_size(px(11.)).line_height(px(17.)).text_color(color(colors.muted_foreground)).child(prose(text))
}

/// A setting: its name, its value where that is not in what changes it, and something about it.
fn field(name: SharedString, value: Option<SharedString>, control: impl IntoElement, about: Option<SharedString>, colors: &Palette) -> Div {
    let value = value.map(|value| div().font_weight(FontWeight::MEDIUM).text_color(color(colors.muted_foreground)).child(value));
    let label = div().mb_2().flex().justify_between().text_size(px(11.)).line_height(px(16.5)).font_weight(FontWeight(550.)).child(name.clone()).children(value);
    let about = about.map(|about| div().mt(px(7.)).child(quiet(SharedString::from(format!("{name}…")), about, colors)));
    div().child(label).child(control).children(about)
}

/// What a click on one of some things does.
type Pick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Some things to choose one from, in one piece.
fn pills(
    id: &'static str,
    label: SharedString,
    options: Vec<(SharedString, Option<&'static str>)>,
    now: Option<usize>,
    is_off: bool,
    pick: Pick,
    colors: &Palette,
) -> Stateful<Div> {
    const PILL: &str = "pill";
    let (strong, gray, border) = (color(colors.foreground), color(colors.muted_foreground), color(colors.border));
    let options = options.into_iter().enumerate().map(|(ix, (name, icon))| {
        let (is_now, pick) = (now == Some(ix), pick.clone());
        let icon = icon.map(|icon| sized(icon, 11., if is_now { strong } else { gray }).when(!is_now && !is_off, |icon| icon.group_hover(PILL, move |s| s.text_color(strong))));
        let pill = bare((id, ix), name.clone(), colors)
            .debug_selector(|| format!("{id}-{ix}"))
            .group(PILL)
            .aria_toggled(toggled(is_now))
            .flex_1()
            .min_w_0()
            .px_2()
            .py(px(6.))
            .gap_1()
            .rounded(px(7.))
            .text_size(px(11.5))
            .line_height(px(17.25))
            .font_weight(if is_now { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
            .text_color(if is_now { strong } else { gray })
            .when(is_now, |pill| {
                let edge = gpui::BoxShadow::new(px(0.), px(0.), border.opacity(0.7)).spread_radius(px(1.));
                let below = gpui::BoxShadow::new(px(0.), px(1.), black().opacity(0.08)).blur_radius(px(1.));
                pill.bg(color(colors.background)).shadow(vec![below, edge])
            })
            .children(icon)
            .child(div().truncate().child(name));
        if is_off {
            return pill.cursor_default().disabled();
        }
        pill.tab_index(0).when(!is_now, |pill| pill.hover(move |s| s.text_color(strong))).on_click(move |_, window, cx| pick(ix, window, cx))
    });
    let all = group(id, label).flex().gap(px(2.)).p(px(2.)).rounded(px(9.)).border_1().border_color(border.opacity(0.6)).bg(strong.opacity(0.05));
    all.when(is_off, |all| all.opacity(0.45)).children(options)
}

/// A button of this window, without its text.
fn press(id: impl Into<gpui::ElementId>, label: SharedString, tone: Tone, look: &Looks) -> Stateful<Div> {
    let colors = &look.colors;
    let (strong, primary) = (color(colors.foreground), color(colors.primary));
    let button = bare(id, label, colors).group(ACTION).tab_index(0).h_8().px(px(14.)).gap(px(6.)).rounded(px(9.)).border_1().text_size(px(12.)).line_height(px(18.));
    if tone == Tone::Primary {
        let below = gpui::BoxShadow::new(px(0.), px(1.), primary.opacity(0.35)).blur_radius(px(1.));
        let button = button.bg(primary).border_color(primary).text_color(color(colors.primary_foreground)).font_weight(FontWeight::SEMIBOLD);
        return button.shadow(vec![below]).hover(|s| s.opacity(0.9));
    }
    button
        .border_color(if tone == Tone::Outline { color(colors.border) } else { gpui::transparent_black() })
        .text_color(color(colors.muted_foreground))
        .font_weight(FontWeight::MEDIUM)
        .hover(move |s| s.bg(strong.opacity(0.06)).text_color(strong))
}

/// A small page with the colors of a theme.
fn theme_tile(ix: usize, mode: ThemeMode, label: SharedString, is_now: bool, look: &Looks) -> Stateful<Div> {
    let colors = &look.colors;
    let (strong, primary) = (color(colors.foreground), color(colors.primary));
    let page = div().w_full().aspect_ratio(4. / 3.).rounded(px(6.)).border_1().overflow_hidden().flex();
    let page = if mode == ThemeMode::Auto {
        let half = |colors: &Palette| div().flex_1().h_full().flex().items_center().justify_center().bg(color(colors.background));
        let (light, dark) = (Theme::resolve(mode, false).base_palette(), Theme::resolve(mode, true).base_palette());
        page.border_color(color(colors.border).opacity(0.7)).child(half(&light)).child(half(&dark).child(sized("monitor", 11., color(dark.foreground))))
    } else {
        let own = Theme::resolve(mode, look.is_dark).base_palette();
        let line = |share: f32, ink: gpui::Hsla| div().h(px(2.)).w(relative(share)).rounded_full().bg(ink);
        let ink = color(own.foreground);
        let lines = [line(1., ink.opacity(0.55)), line(0.7, ink.opacity(0.3)), line(0.45, color(own.primary).opacity(0.85))];
        let page = page.border_color(color(own.border).opacity(0.7)).bg(color(own.background));
        page.flex_col().justify_center().gap(px(3.)).px(px(6.)).children(lines)
    };
    let name = div().w_full().text_center().text_size(px(11.)).line_height(px(12.65)).child(label.clone());
    let name = if is_now { name.text_color(strong).font_weight(FontWeight(550.)) } else { name.text_color(color(colors.muted_foreground)) };
    bare(("welcome.look.theme", ix), label, colors)
        .debug_selector(|| format!("welcome.look.theme-{ix}"))
        .tab_index(0)
        .aria_toggled(toggled(is_now))
        .flex_col()
        .justify_start()
        .min_w_0()
        .gap(px(5.))
        .pt(px(5.))
        .px(px(3.))
        .pb(px(6.))
        .rounded(px(10.))
        .border_1()
        .border_color(if is_now { primary.opacity(0.55) } else { gpui::transparent_black() })
        .map(|tile| if is_now { tile.bg(primary.opacity(0.09)) } else { tile.hover(move |s| s.bg(strong.opacity(0.05))) })
        .child(page)
        .child(name)
        .on_click(move |_, _, cx| change(cx, |settings| settings.theme_mode = mode))
}

/// A color of the app.
fn accent_dot(ix: usize, accent: AccentColor, label: SharedString, is_now: bool, look: &Looks) -> Stateful<Div> {
    let hue = color(lettera_theme::accent_colors(accent, false).0);
    let below = gpui::BoxShadow::new(px(0.), px(1.), black().opacity(0.18)).blur_radius(px(1.5));
    let ring = is_now.then(|| div().absolute().top(px(-4.)).left(px(-4.)).size(px(36.)).rounded_full().border(px(1.5)).border_color(hue.opacity(0.9)));
    bare(("welcome.look.accent", ix), label.clone(), &look.colors)
        .debug_selector(|| format!("welcome.look.accent-{ix}"))
        .tab_index(0)
        .aria_toggled(toggled(is_now))
        .relative()
        .flex_none()
        .size(px(28.))
        .rounded_full()
        .bg(hue)
        .shadow(vec![below])
        .tooltip(hint(label))
        .children(ring)
        .when(is_now, |dot| dot.child(sized("check", 13., gpui::white())))
        .on_click(move |_, _, cx| change(cx, |settings| settings.accent_color = accent))
}

/// The folder of the texts. If there is no room, it is its end that is seen.
fn vault(path: &str, texts: &Texts, look: &Looks) -> Div {
    let colors = &look.colors;
    let is_none = path.is_empty();
    let shown = if is_none { texts.get("welcome.study.noFolder") } else { path.to_owned().into() };
    let label = texts.get(if is_none { "welcome.study.choose" } else { "welcome.study.change" });
    let strong = color(colors.foreground);
    let name = div().w_full().overflow_hidden().whitespace_nowrap().text_ellipsis_start().child(shown.clone());
    let place = div()
        .id("welcome-vault-path")
        .reads(shown)
        .flex_1()
        .min_w_0()
        .h_8()
        .flex()
        .items_center()
        .px(px(10.))
        .rounded_lg()
        .border_1()
        .border_color(color(colors.border))
        .bg(strong.opacity(0.03))
        .text_size(px(11.5))
        .text_color(if is_none { color(colors.muted_foreground) } else { strong })
        .child(name);
    let button = press("welcome.study.vault", label.clone(), Tone::Outline, look)
        .debug_selector(|| "welcome.study.vault".into())
        .flex_none()
        .child(sized("folder-open", 13., color(colors.muted_foreground)).group_hover(ACTION, move |s| s.text_color(strong)))
        .child(label)
        .on_click(|_, _, cx| choose_folder(|settings, folder| settings.vault_folder = folder, cx));
    div().flex().items_center().gap_2().child(place).child(button)
}

fn key_cap(keys: SharedString, colors: &Palette) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .py(px(3.))
        .rounded(px(5.))
        .border_1()
        .border_color(color(colors.border))
        .bg(color(colors.foreground).opacity(0.04))
        .font_family("JetBrains Mono")
        .text_size(px(11.))
        .line_height(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(color(colors.muted_foreground))
        .child(keys)
}

/// An icon with some color behind it.
fn picture(icon: &'static str, colors: &Palette) -> Div {
    let primary = color(colors.primary);
    div().flex_none().size(px(28.)).rounded_lg().flex().items_center().justify_center().bg(primary.opacity(0.12)).child(sized(icon, 14., primary))
}

/// A title with its keys, and below it what it is about.
fn words(title: SharedString, body: SharedString, keys: Option<SharedString>, colors: &Palette) -> Div {
    let title = div().text_size(px(12.5)).line_height(px(18.75)).font_weight(FontWeight(550.)).child(title);
    let title = div().mt(px(1.)).mb(px(2.)).flex().items_center().gap(px(7.)).child(title).children(keys.map(|keys| key_cap(keys, colors)));
    let body = div().text_size(px(11.5)).line_height(px(17.25)).text_color(color(colors.muted_foreground)).child(prose(body));
    div().flex_1().min_w_0().child(title).child(body)
}

/// Something that the app does, and its keys.
fn feature(step: &str, (point, icon): (&'static str, &'static str), keys: Option<SharedString>, look: &Looks, texts: &Texts) -> AnyElement {
    let colors = &look.colors;
    let text = |part| texts.get(&format!("welcome.{step}.{point}.{part}"));
    // The one that is in a text is of the settings.
    let (title, body) = (text("title"), SharedString::from(text("body").replace("{{shortcut}}", &keys::shown("Mod+,"))));
    let said = [Some(&title), keys.as_ref(), Some(&body)].into_iter().flatten().map(AsRef::<str>::as_ref).collect::<Vec<_>>().join(". ");
    let (lit, edge) = (color(colors.foreground).opacity(0.04), color(colors.border).opacity(0.6));
    div()
        .id(point)
        .reads(said)
        .flex()
        .items_start()
        .gap(px(11.))
        .px(px(10.))
        .py(px(9.))
        .rounded(px(10.))
        .border_1()
        .border_color(gpui::transparent_black())
        .hover(move |s| s.bg(lit).border_color(edge))
        .child(picture(icon, colors))
        .child(words(title, body, keys, colors))
        .into_any_element()
}

/// A way of writing that is on or off, with what it does.
fn mode_switch(id: &'static str, icon: &'static str, (title, body): (SharedString, SharedString), keys: Option<SharedString>, on: bool, look: &Looks) -> Stateful<Div> {
    let colors = &look.colors;
    let (strong, primary) = (color(colors.foreground), color(colors.primary));
    let knob = div().size_3().rounded_full().bg(color(colors.background)).shadow(vec![gpui::BoxShadow::new(px(0.), px(1.), black().opacity(0.25)).blur_radius(px(1.))]).slides(on, 12.);
    let track = div().flex_none().mt(px(3.)).w(px(28.)).h_4().p(px(2.)).rounded_full().flex();
    let track = track.bg(if on { primary } else { strong.opacity(0.14) }).child(knob);
    bare(id, format!("{title}. {body}").into(), colors)
        .debug_selector(|| id.to_owned())
        .role(Role::Switch)
        .aria_toggled(toggled(on))
        .w_full()
        .items_start()
        .justify_start()
        .gap(px(11.))
        .px(px(11.))
        .py(px(9.))
        .rounded(px(11.))
        .border_1()
        .border_color(if on { primary.opacity(0.45) } else { color(colors.border).opacity(0.6) })
        .when(on, |row| row.bg(primary.opacity(0.07)))
        .child(picture(icon, colors))
        .child(words(title, body, keys, colors))
        .child(track)
}

/// How long the words of a step take to come.
const STEP: Pace = Pace::Time(240);

impl Render for Welcome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = window.viewport_size();
        // One above the other, if there is no room for two columns.
        let is_narrow = is_narrow(window);
        if std::mem::replace(&mut self.is_narrow, is_narrow) != is_narrow {
            self.show_modes(window, cx);
        }
        let is_short = view.height < px(520.);
        let sheet_share = if is_short { 0.9 / 2.9 } else { 0.35 };
        let look = Looks { colors: look::palette(window, cx), is_dark: look::is_dark(window, cx), is_narrow, sheet_share, around: px(if is_narrow { 14. } else { 22. }) };
        let colors = &look.colors;
        let texts = &cx.global::<Environment>().texts;
        let (title, eyebrow, about) = (self.step.text("title", texts), self.step.text("eyebrow", texts), self.step.text("subtitle", texts));
        let (skip, region) = (texts.get("welcome.skip"), texts.get("welcome.stepContent"));
        let said = texts.with("welcome.stepAnnouncement", "current", &(self.step as usize + 1).to_string());
        let said = said.replace("{{total}}", &Step::ALL.len().to_string()).replace("{{title}}", &title);
        let (strong, gray, primary) = (color(colors.foreground), color(colors.muted_foreground), color(colors.primary));
        let eyebrow = div()
            .mb_2()
            .flex()
            .gap(px(7.))
            .text_size(px(11.))
            .line_height(px(16.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(primary)
            .child(format!("{:02}", self.step as usize + 1))
            .child(eyebrow.to_uppercase());
        let (size, below) = if is_narrow { (21., 14.) } else { (25., 18.) };
        let heading = div()
            .id("welcome-title")
            .role(Role::Heading)
            .aria_level(1)
            .aria_label(title.clone())
            .mb(px(7.))
            .font_family("Literata")
            .text_size(px(size))
            .line_height(px(size * 1.2))
            .font_weight(FontWeight::SEMIBOLD)
            .child(prose(title.clone()));
        let about = div().id("welcome-about").reads(about.clone()).max_w(px(363.)).text_size(px(12.5)).line_height(px(20.)).text_color(gray).child(prose(about));
        let head = div().child(eyebrow).child(heading).when(!is_short, |head| head.child(about)).enters(("welcome-head", self.step as usize), 8., STEP);
        let head = div().flex_none().mb(px(below)).child(head);
        let skip = bare("welcome-skip", skip.clone(), colors)
            .debug_selector(|| "welcome-skip".into())
            .tab_index(0)
            .px(px(6.))
            .rounded(px(6.))
            .text_size(px(11.))
            .text_color(gray)
            .hover(move |s| s.bg(strong.opacity(0.06)))
            .child(skip)
            .on_click(cx.listener(|_, _, _, cx| Self::finish(cx)));
        let mark = div().flex().items_end().gap(px(3.)).font_family("Literata").text_size(px(17.)).line_height(px(25.5)).font_weight(FontWeight::SEMIBOLD).child("Lettera");
        let mark = mark.child(div().size(px(5.)).mb(px(6.5)).rounded_full().bg(primary));
        let brand = div().flex_none().mb(px(22.)).flex().items_center().justify_between().child(mark).child(skip);
        let content = div().flex().flex_col().gap(px(18.)).pb_1().children(self.content(&look, cx)).enters(("welcome-step", self.step as usize), 8., STEP);
        let scrolled = |body: Div| {
            let body = body.id("welcome-body").role(Role::Group).aria_label(region.clone());
            body.flex_1().min_h_0().overflow_y_scroll()
        };
        let foot = self.foot(&look, cx);
        let light = linear_gradient(180., linear_color_stop(primary.opacity(0.04), 0.), linear_color_stop(primary.opacity(0.), 1.));
        let side = div()
            .relative()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .map(|side| {
                if is_narrow { side.w_full().h(relative(1. - look.sheet_share)).px(px(18.)).pt(px(18.)).pb(px(14.)) } else { side.h_full().w(relative(0.46)).px(px(26.)).pt(px(26.)).pb_5() }
            })
            .child(div().absolute().top_0().left_0().right_0().h(px(220.)).rounded_tl(ROUND).when(look.is_narrow, |top| top.rounded_tr(ROUND)).bg(light))
            .child(brand)
            .map(|side| if is_narrow { side.child(scrolled(div().child(head).child(content)).scrolled_by("bar", &self.scroll)) } else { side.child(head).child(scrolled(div().child(content)).scrolled_by("bar", &self.scroll)) })
            .child(foot);
        let stage = self.stage(&look, window, cx);
        let (width, height) = if is_narrow { ((view.width * 0.94).min(px(560.)), (view.height * 0.92).min(px(660.))) } else { ((view.width * 0.94).min(px(1060.)), (view.height * 0.88).min(px(720.))) };
        let deep = |down: f32, blur: f32, ink: f32| gpui::BoxShadow::new(px(0.), px(down), black().opacity(ink)).blur_radius(px(blur / 2.));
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
            .bg(black().opacity(0.5))
            .flex()
            .items_center()
            .justify_center()
            .text_color(strong)
            .child(div().absolute().top_0().left_0().right_0().h(relative(0.55)).bg(linear_gradient(180., linear_color_stop(primary.opacity(0.14), 0.), linear_color_stop(primary.opacity(0.), 1.))))
            .child(
                div()
                    .id("welcome")
                    .role(Role::Dialog)
                    .aria_label(title)
                    .track_focus(&self.focus)
                    .relative()
                    .w(width)
                    .h(height)
                    .flex()
                    .when(is_narrow, |panel| panel.flex_col())
                    .overflow_hidden()
                    .rounded(px(18.))
                    .shadow(vec![deep(1., 2., 0.05), deep(12., 28., 0.16), deep(40., 80., 0.22)])
                    .border_1()
                    .border_color(color(colors.border).opacity(0.85))
                    .bg(color(colors.background))
                    .child(side)
                    .child(stage)
                    .child(div().id("welcome-said").role(Role::Status).spoken().aria_label(said).absolute().size_0())
                    .enters("leaf", 14., Pace::Spring(300., 30.)),
            )
            .enters("veil", 0., Pace::Time(220))
    }
}
