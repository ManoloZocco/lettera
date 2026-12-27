//! The panel that finds a text in the document in front, and puts another one in its place.

use gpui::{
    App, Context, Entity, EventEmitter, FocusHandle, Focusable, Role, SharedString, Stateful, Subscription, Task, Window, div,
    prelude::*, px,
};
use lettera_doc::Selection;
use lettera_doc::find::{Query, replace};
use lettera_editor::{EditorEvent, EditorView, actions as editor};
use lettera_theme::Palette as Colors;

use crate::motion::{Enters as _, Pace};
use crate::shade::{Shade, Shaded as _};
use crate::ui::{Spoken as _, bare, hint, ring, small_icon_button, toggled};
use crate::Environment;
use crate::look::{self, color};
use crate::palette::{Dismiss, field_style};

/// The user closed the panel.
pub struct Closed;

pub struct FindPanel {
    wanted: Entity<EditorView>,
    with: Entity<EditorView>,
    query: Query,
    replacing: bool,
    /// The editor of the document, and what it says.
    target: Option<(Entity<EditorView>, Subscription)>,
    pub(crate) found: Vec<(usize, usize)>,
    pub(crate) current: usize,
    /// The panel is changing the document: the news of it are its own.
    writing: bool,
    /// Letters are coming: what was found is told when they stop.
    typing: Option<Task<()>>,
    _fields: Subscription,
}

impl EventEmitter<Closed> for FindPanel {}

impl Focusable for FindPanel {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.wanted.focus_handle(cx)
    }
}

/// The names of the two fields, and what they say while they are empty.
const WANTED: [&str; 2] = ["findReplace.searchInput", "find.placeholder"];
const WITH: [&str; 2] = ["findReplace.replaceInput", "find.replacePlaceholder"];

impl FindPanel {
    pub fn new(replacing: bool, window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let style = field_style(&look::palette(window, cx), px(14.), cx);
        let doc = lettera_doc::plain::document("").ok()?;
        let mut field = |[label, placeholder]: [&str; 2]| {
            let texts = &cx.global::<Environment>().texts;
            let (label, placeholder) = (texts.get(label), texts.get(placeholder));
            let (doc, style) = (doc.clone(), style.clone());
            cx.new(|cx| EditorView::field(doc, label, placeholder, style, window, cx))
        };
        let wanted = field(WANTED);
        let with = field(WITH);
        Some(cx.new(|cx| {
            let events = cx.subscribe_in(&wanted, window, |this: &mut Self, field, event, window, cx| match event {
                EditorEvent::Changed => {
                    this.query.text = field.read(cx).text();
                    this.search(window, cx);
                }
                EditorEvent::Submitted => this.step(true, window, cx),
                _ => {}
            });
            cx.subscribe_in(&with, window, |this: &mut Self, _, event, window, cx| {
                if matches!(event, EditorEvent::Submitted) {
                    this.replace_one(window, cx);
                }
            })
            .detach();
            Self {
                wanted,
                with,
                query: Query::default(),
                replacing,
                target: None,
                found: Vec::new(),
                current: 0,
                writing: false,
                typing: None,
                _fields: events,
            }
        }))
    }

    /// After a change of the theme.
    pub fn restyle(&mut self, window: &Window, cx: &mut Context<Self>) {
        let style = field_style(&look::palette(window, cx), px(13.), cx);
        look::renew(&self.wanted, style.clone(), WANTED, cx);
        look::renew(&self.with, style, WITH, cx);
        cx.notify();
    }

    fn set_replacing(&mut self, replacing: bool, cx: &mut Context<Self>) {
        self.replacing = replacing;
        cx.notify();
    }

    /// Goes back to the panel, ready for another text.
    pub fn open(&mut self, replacing: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.set_replacing(replacing, cx);
        self.wanted.update(cx, |field, cx| field.select_text(window, cx));
        window.focus(&self.wanted.focus_handle(cx), cx);
    }

    /// Looks in a document, or in none. If it is the same, its text may have changed.
    pub fn look_in(&mut self, view: Option<Entity<EditorView>>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((target, _)) = self.target.as_ref().filter(|(target, _)| Some(target) == view.as_ref()) {
            let from = cursor(target, cx);
            return self.find(from, cx);
        }
        if let Some((old, _)) = self.target.take() {
            old.update(cx, |view, cx| view.set_found(Vec::new(), 0, cx));
        }
        self.target = view.map(|view| {
            let events = cx.subscribe_in(&view, window, |this, view, event, _, cx| {
                // The text changed: the old places are of other words.
                if matches!(event, EditorEvent::Changed) && !this.writing {
                    let from = cursor(view, cx);
                    this.find(from, cx);
                }
            });
            (view, events)
        });
        self.find(0, cx);
    }

    pub fn looks_in(&self, view: &Entity<EditorView>) -> bool {
        self.target.as_ref().is_some_and(|(target, _)| target == view)
    }

    /// Finds everything again. The current one is the first from a position on.
    fn find(&mut self, from: usize, cx: &mut Context<Self>) {
        let Some((view, _)) = &self.target else {
            self.found.clear();
            return cx.notify();
        };
        self.found = self.query.find(view.read(cx).editor().state().doc());
        self.current = self.found.iter().position(|(start, _)| *start >= from).unwrap_or(0);
        self.show(cx);
    }

    fn show(&self, cx: &mut Context<Self>) {
        if let Some((view, _)) = &self.target {
            view.update(cx, |view, cx| view.set_found(self.found.clone(), self.current, cx));
        }
        cx.notify();
    }

    /// Selects the current one, that scrolls into sight.
    fn reveal(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let (Some((view, _)), Some((anchor, head))) = (&self.target, self.found.get(self.current).copied()) {
            view.update(cx, |view, cx| view.select(Selection::Text { anchor, head }, window, cx));
        }
    }

    fn search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::ui::AFTER_THE_LETTER).await;
            this.update(cx, |this, cx| {
                this.typing = None;
                cx.notify();
            })
            .ok();
        }));
        self.find(0, cx);
        self.reveal(window, cx);
    }

    fn step(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.found.len();
        if count > 0 {
            self.typing = None;
            self.current = (self.current + if forward { 1 } else { count - 1 }) % count;
            self.show(cx);
            self.reveal(window, cx);
        }
    }

    fn put(&mut self, places: Vec<(usize, usize)>, window: &mut Window, cx: &mut Context<Self>) -> usize {
        let text = self.with.read(cx).text();
        if let Some(view) = self.target.as_ref().map(|(view, _)| view.clone()) {
            self.writing = true;
            view.update(cx, |view, cx| view.run(window, cx, |tr| replace(tr, &places, &text)));
            // The editor tells what happened when this is over.
            let this = cx.weak_entity();
            cx.defer(move |cx| {
                this.update(cx, |this, _| this.writing = false).ok();
            });
        }
        text.encode_utf16().count()
    }

    fn replace_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(place) = self.found.get(self.current).copied() {
            let length = self.put(vec![place], window, cx);
            self.find(place.0 + length, cx);
            self.reveal(window, cx);
        }
    }

    pub(crate) fn replace_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.found.is_empty() {
            self.put(self.found.clone(), window, cx);
            self.search(window, cx);
        }
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.look_in(None, window, cx);
        cx.emit(Closed);
    }

    fn other_field(&self, window: &mut Window, cx: &mut Context<Self>) {
        let (wanted, with) = (self.wanted.focus_handle(cx), self.with.focus_handle(cx));
        let next = if self.replacing && wanted.is_focused(window) { with } else { wanted };
        window.focus(&next, cx);
    }
}

/// Where the selection of an editor starts.
fn cursor(view: &Entity<EditorView>, cx: &App) -> usize {
    let state = view.read(cx).editor().state();
    state.selection().range(state.doc()).0
}

type Do = fn(&mut FindPanel, &mut Window, &mut Context<FindPanel>);

/// A button with an icon, that does something to the panel.
fn button(id: &'static str, picture: &'static str, label: SharedString, colors: &Colors, run: Do, cx: &Context<FindPanel>) -> Stateful<gpui::Div> {
    small_icon_button(id, (picture, 14.), label, colors).on_click(cx.listener(move |this, _, window, cx| run(this, window, cx)))
}

impl Render for FindPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let texts = &cx.global::<Environment>().texts;
        let t = |key: &str| texts.get(key);
        let count = self.found.len();
        let place = if count > 0 { format!("{}/{count}", self.current + 1) } else { "0/0".into() };
        let spoken = match (count, self.query.text.trim().is_empty()) {
            _ if self.typing.is_some() => SharedString::default(),
            (0, true) => SharedString::default(),
            (0, false) => t("find.noMatches"),
            _ => {
                let text = texts.with("find.resultOf", "current", &(self.current + 1).to_string());
                text.replace("{{total}}", &count.to_string()).into()
            }
        };
        let field = |view: &Entity<EditorView>, window: &Window| {
            let lit = view.focus_handle(cx).is_focused(window);
            div()
                .relative()
                .flex_1()
                .min_w_0()
                .h(px(28.))
                .px_2()
                .flex()
                .items_center()
                .rounded_sm()
                .border_1()
                .border_color(color(if lit { colors.primary } else { colors.control_border }))
                .bg(color(colors.secondary))
                .child(div().h(px(21.)).w_full().child(view.clone()))
                .when(lit, |field| field.child(div().absolute().inset(px(-3.)).rounded(px(6.)).shadow(ring(&colors))))
        };
        let option = |id, sign: &'static str, label: &str, on: bool, run: Do| {
            let hover = color(colors.foreground).opacity(0.1);
            let (back, ink) = if on { (color(colors.primary).opacity(0.15), colors.primary) } else { (gpui::transparent_black(), colors.muted_foreground) };
            bare(id, t(label), &colors)
                .tab_index(0)
                .aria_toggled(toggled(on))
                .px_1p5()
                .py(px(2.))
                .rounded_sm()
                .font_family("JetBrains Mono")
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(color(ink))
                .bg(back)
                .when(!on, |button| button.hover(move |s| s.bg(hover)))
                .tooltip(hint(t(label)))
                .child(sign)
                .on_click(cx.listener(move |this, _, window, cx| run(this, window, cx)))
        };
        let row = || div().flex().items_center().gap_1p5();
        div()
            .id("find")
            .role(Role::Search)
            .aria_label(t("find.label"))
            .key_context("Overlay")
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.close(window, cx)))
            .on_action(cx.listener(|this, _: &editor::Down, window, cx| this.step(true, window, cx)))
            .on_action(cx.listener(|this, _: &editor::Up, window, cx| this.step(false, window, cx)))
            .on_action(cx.listener(|this, _: &editor::LineBreak, window, cx| this.step(false, window, cx)))
            .on_action(cx.listener(|this, _: &editor::Tab, window, cx| this.other_field(window, cx)))
            .on_action(cx.listener(|this, _: &editor::BackTab, window, cx| this.other_field(window, cx)))
            .absolute()
            .top(px(8.))
            .right(px(16.))
            .w(px(356.))
            .p_3()
            .flex()
            .flex_col()
            .occlude()
            .rounded_xl()
            .shade(Shade::Large)
            .bg(color(colors.background))
            .border_1()
            .border_color(color(colors.border))
            .child(
                row()
                    .mb_1p5()
                    .child(field(&self.wanted, window))
                    .child(
                        div()
                            .id("place")
                            .role(Role::Status).spoken()
                            .aria_label(spoken)
                            .min_w(px(50.))
                            .flex()
                            .justify_center()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(color(colors.muted_foreground))
                            .child(place),
                    )
                    .child(button("previous", "chevron-up", t("findReplace.previousMatch"), &colors, |p, w, cx| p.step(false, w, cx), cx))
                    .child(button("next", "chevron-down", t("findReplace.nextMatch"), &colors, |p, w, cx| p.step(true, w, cx), cx))
                    .child(button("close", "x", t("findReplace.close"), &colors, Self::close, cx)),
            )
            .child(
                row()
                    .gap_2()
                    .mb_1p5()
                    .child(option("case", "Aa", "findReplace.matchCase", self.query.case_sensitive, |p, w, cx| {
                        p.query.case_sensitive ^= true;
                        p.search(w, cx);
                    }))
                    .child(option("word", "W", "findReplace.matchWholeWord", self.query.whole_word, |p, w, cx| {
                        p.query.whole_word ^= true;
                        p.search(w, cx);
                    }))
                    .child(option("regex", ".*", "findReplace.useRegex", self.query.regex, |p, w, cx| {
                        p.query.regex ^= true;
                        p.search(w, cx);
                    }))
                    .child(div().flex_1())
                    .child({
                        let (label, ink) = (t(if self.replacing { "find.hideReplace" } else { "find.replace" }), color(colors.foreground));
                        bare("more", label.clone(), &colors)
                            .tab_index(0)
                            .aria_expanded(self.replacing)
                            .py_1()
                            .text_size(px(12.))
                            .line_height(px(16.))
                            .text_color(color(colors.muted_foreground))
                            .hover(move |s| s.text_color(ink))
                            .child(label)
                            .on_click(cx.listener(|this, _, _, cx| this.set_replacing(!this.replacing, cx)))
                    }),
            )
            .when(self.replacing, |panel| {
                panel.child(div().h_1()).child(
                    row()
                        .child(field(&self.with, window))
                        .child(button("one", "replace", t("findReplace.replaceOne"), &colors, Self::replace_one, cx))
                        .child(button("all", "replace-all", t("findReplace.replaceAll"), &colors, Self::replace_all, cx))
                        .enters("with", -4., Pace::Time(150)),
                )
            })
            .enters("leaf", -10., Pace::Spring(400., 30.))
    }
}
