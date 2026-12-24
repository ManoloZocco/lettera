//! The snippets in the settings: an abbreviation, and the text that Tab or the space put in its place.

use gpui::{App, Context, Div, Entity, FocusHandle, Focusable, Pixels, Role, ScrollHandle, SharedString, Stateful, Subscription, Window, div, prelude::*, px};
use lettera_config::Object;
use lettera_config::snippets::{MAX_SNIPPETS, Snippet, is_trigger_unique, is_valid_trigger};
use lettera_doc::Node;
use lettera_editor::{EditorEvent, EditorView};
use lettera_formats::markdown;
use lettera_theme::Palette;

use crate::environment::SNIPPETS;
use crate::look::{self, color};
use crate::menus::RenameTab;
use crate::palette::{Dismiss, field_style};
use crate::settings_panel::changed;
use crate::ui::{Sights, button};
use crate::Environment;

/// What the editors put in place of the abbreviations.
pub(crate) fn for_the_editor(cx: &App) -> Vec<lettera_editor::Snippet> {
    let snippets = cx.global::<Environment>().snippets.iter();
    let ready = snippets.filter_map(|snippet| {
        let content = Node::from_model(&markdown::read(&snippet.content, None).ok()?).ok()?;
        Some(lettera_editor::Snippet { trigger: snippet.trigger.clone(), text: snippet.content.clone(), content })
    });
    ready.collect()
}

fn change(cx: &mut App, change: impl FnOnce(&mut Vec<Snippet>)) {
    let environment = cx.global_mut::<Environment>();
    change(&mut environment.snippets);
    let saved = environment.save_snippets();
    changed(false, saved.then_some(()).ok_or(SNIPPETS), cx);
}

/// A snippet that is being written: a new one, or the one at a place.
struct Form {
    at: Option<usize>,
    trigger: Entity<EditorView>,
    label: Entity<EditorView>,
    content: Entity<EditorView>,
    error: Option<SharedString>,
    /// Who had the keys before.
    opener: Option<FocusHandle>,
    _events: [Subscription; 3],
}

pub struct SnippetList {
    add: FocusHandle,
    form: Option<Form>,
    /// There are too many for another one.
    is_full: bool,
    /// What is being written, or the button for another one; and then the snippets.
    sights: Sights,
}

impl SnippetList {
    /// `scroll` is what it is in.
    pub fn new(scroll: ScrollHandle, cx: &mut Context<Self>) -> Self {
        Self { sights: Sights::new(scroll), add: cx.focus_handle().tab_index(0).tab_stop(true), form: None, is_full: false }
    }

    fn open(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let environment = cx.global::<Environment>();
        self.is_full = at.is_none() && environment.snippets.len() >= MAX_SNIPPETS;
        if self.is_full {
            return cx.notify();
        }
        let old = at.and_then(|at| environment.snippets.get(at));
        let first = old.map_or(["", "", ""], |old| [&old.trigger, old.label.as_deref().unwrap_or_default(), &old.content]);
        let docs = first.map(lettera_doc::plain::document);
        let [Ok(trigger), Ok(label), Ok(content)] = docs else { return };
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        let mut field = |doc, name: &str, hint: &str, has_lines: bool| {
            let texts = &cx.global::<Environment>().texts;
            let (name, hint) = (texts.get(name), texts.get(hint));
            let field = cx.new(|cx| {
                let field = EditorView::field(doc, name, hint, style.clone(), window, cx);
                if has_lines { field.with_lines() } else { field }
            });
            let events = cx.subscribe_in(&field, window, |this: &mut Self, _, event, window, cx| match event {
                EditorEvent::Submitted => this.save(window, cx),
                EditorEvent::Changed => {
                    if let Some(form) = &mut this.form {
                        form.error = None;
                        cx.notify();
                    }
                }
                _ => {}
            });
            (field, events)
        };
        let (trigger, a) = field(trigger, "settings.snippets.trigger", "settings.snippets.triggerPlaceholder", false);
        let (label, b) = field(label, "settings.snippets.label", "settings.snippets.labelPlaceholder", false);
        let (content, c) = field(content, "settings.snippets.content", "settings.snippets.contentPlaceholder", true);
        let opener = window.focused(cx);
        window.focus(&trigger.focus_handle(cx), cx);
        self.form = Some(Form { at, trigger, label, content, error: None, opener, _events: [a, b, c] });
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let opener = self.form.take().and_then(|form| form.opener);
        window.focus(&opener.unwrap_or_else(|| self.add.clone()), cx);
        cx.notify();
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &mut self.form else { return };
        let [trigger, label, content] = [&form.trigger, &form.label, &form.content].map(|field| field.read(cx).text());
        let environment = cx.global::<Environment>();
        let mut others = environment.snippets.clone();
        // By its place, and not by its name: one of a file can have none.
        let old = form.at.filter(|at| *at < others.len()).map(|at| others.remove(at));
        let error = if !is_valid_trigger(&trigger) {
            Some(("settings.snippets.triggerInvalid", &form.trigger))
        } else if !is_trigger_unique(&trigger, &others, None) {
            Some(("settings.snippets.triggerDuplicate", &form.trigger))
        } else {
            content.trim().is_empty().then_some(("settings.snippets.contentEmpty", &form.content))
        };
        if let Some((error, field)) = error {
            form.error = Some(environment.texts.get(error));
            // Who writes now corrects it.
            window.focus(&field.focus_handle(cx), cx);
            field.clone().update(cx, |field, cx| field.select_text(window, cx));
            return cx.notify();
        }
        let (id, extra) = match old {
            Some(old) => (old.id, old.extra),
            None => (Some(format!("snippet-{}", uuid::Uuid::new_v4())), Object::default()),
        };
        let label = Some(if label.is_empty() { trigger.clone() } else { label });
        let (at, snippet) = (form.at, Snippet { id, trigger, content, label, extra });
        change(cx, |snippets| match at.and_then(|at| snippets.get_mut(at)) {
            Some(old) => *old = snippet,
            None => snippets.push(snippet),
        });
        self.close(window, cx);
    }

    fn delete(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        // What is being written may be about it, or about one that changes its place.
        self.form = None;
        self.is_full = false;
        change(cx, |snippets| {
            if at < snippets.len() {
                snippets.remove(at);
            }
        });
        // The button that had the keys is not there any more.
        window.focus(&self.add, cx);
        cx.notify();
    }

    fn outline(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
        button(id, label.clone(), colors).border_1().border_color(color(colors.border)).child(label)
    }

    fn form(&self, form: &Form, colors: &Palette, cx: &Context<Self>) -> Stateful<Div> {
        let texts = &cx.global::<Environment>().texts;
        let title = texts.get(if form.at.is_some() { "settings.snippets.editSnippet" } else { "settings.snippets.newSnippet" });
        let save = texts.get(if form.at.is_some() { "common.save" } else { "common.add" });
        let field = |key: &str, field: &Entity<EditorView>, height: Pixels| {
            let frame = div().h(height).px_2().py(px(5.)).rounded_md().border_1().border_color(color(colors.border)).child(field.clone());
            div().flex().flex_col().gap_1().child(texts.get(key)).child(frame)
        };
        let error = form.error.clone().map(|error| {
            div().id("snippet-error").role(Role::Alert).aria_label(error.clone()).text_color(color(colors.destructive)).child(error)
        });
        let buttons = div()
            .flex()
            .gap_2()
            .child(
                Self::outline("snippet-save", save, colors)
                    .debug_selector(|| "snippet-save".into())
                    .on_click(cx.listener(|this, _, window, cx| this.save(window, cx))),
            )
            .child(
                Self::outline("snippet-cancel", texts.get("common.cancel"), colors)
                    .on_click(cx.listener(|this, _, window, cx| this.close(window, cx))),
            );
        div()
            .id("snippet-form")
            .role(Role::Group)
            .aria_label(title.clone())
            // Escape leaves this first, and not the settings.
            .key_context("Overlay")
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.close(window, cx)))
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(color(colors.border))
            .child(title)
            .child(field("settings.snippets.trigger", &form.trigger, px(30.)))
            .child(field("settings.snippets.label", &form.label, px(30.)))
            .child(field("settings.snippets.content", &form.content, px(90.)))
            .children(error)
            .child(buttons)
    }
}

impl Render for SnippetList {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        self.sights.prepare(1 + cx.global::<Environment>().snippets.len(), window, cx);
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let quiet = color(colors.muted_foreground);
        let none = (environment.snippets.is_empty() && self.form.is_none())
            .then(|| div().text_color(quiet).child(texts.get("settings.snippets.empty")));
        let rows = environment.snippets.iter().enumerate().map(|(at, snippet)| {
            let label: SharedString = snippet.label.clone().unwrap_or_else(|| snippet.trigger.clone()).into();
            let action = |what: &'static str, shown: &str, key: &str| {
                let name = texts.with(key, "label", &label);
                button((what, at), name, &colors).debug_selector(|| format!("{what}-{at}")).child(texts.get(shown))
            };
            let edit = action("snippet-edit", "menu.edit.title", "settings.snippets.editLabel")
                .on_click(cx.listener(move |this, _, window, cx| this.open(Some(at), window, cx)));
            let delete = action("snippet-delete", "common.delete", "settings.snippets.deleteLabel")
                .text_color(color(colors.destructive))
                .on_click(cx.listener(move |this, _, window, cx| this.delete(at, window, cx)));
            let trigger = div()
                .flex_none()
                .px_1p5()
                .rounded_sm()
                .border_1()
                .border_color(color(colors.border))
                .font_family("JetBrains Mono")
                .child(snippet.trigger.clone());
            let line = div()
                .on_action(cx.listener(move |this, _: &RenameTab, window, cx| this.open(Some(at), window, cx)))
                .flex()
                .items_center()
                .gap_2()
                .child(trigger)
                .child(div().flex_1().min_w_0().truncate().text_color(quiet).child(label.clone()))
                .child(edit)
                .child(delete);
            self.sights.around(1 + at, line)
        });
        let rows: Vec<_> = rows.collect();
        let last = match &self.form {
            Some(form) => self.form(form, &colors, cx).into_any_element(),
            None => Self::outline("snippet-add", texts.get("settings.snippets.addSnippet"), &colors)
                .debug_selector(|| "snippet-add".into())
                .track_focus(&self.add)
                .on_click(cx.listener(|this, _, window, cx| this.open(None, window, cx)))
                .into_any_element(),
        };
        let full = self.is_full.then(|| {
            let text = texts.with("settings.snippets.maxReached", "count", &MAX_SNIPPETS.to_string());
            div().id("snippets-full").role(Role::Alert).aria_label(text.clone()).text_color(color(colors.destructive)).child(text)
        });
        div().flex().flex_col().gap_2().children(none).children(rows).child(self.sights.around(0, last).flex().flex_col().when(self.form.is_none(), |last| last.items_start())).children(full)
    }
}
