//! The snippets in the settings: an abbreviation, and the text that Tab or the space put in its place.

use gpui::{App, Context, Div, Entity, FocusHandle, Focusable, FontWeight, Role, ScrollHandle, SharedString, Stateful, Subscription, Window, div, prelude::*, px};
use lettera_config::Object;
use lettera_config::snippets::{MAX_SNIPPETS, Snippet, is_trigger_unique, is_valid_trigger};
use lettera_doc::Node;
use lettera_editor::{EditorEvent, EditorView};
use lettera_formats::markdown;
use lettera_theme::Palette;

use crate::controls::{Size, Tone, action, action_icon};
use crate::environment::SNIPPETS;
use crate::icons::sized;
use crate::look::{self, color};
use crate::menus::RenameTab;
use crate::palette::{Dismiss, field_style};
use crate::settings_controls::{SMALL, SizedAs as _, field_box};
use crate::settings_panel::changed;
use crate::ui::{Sights, Spoken as _, bare};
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

/// A snippet that is being written.
struct Form {
    /// How it was, if it is not a new one. Not its place: another window can change that.
    old: Option<Snippet>,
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

/// The names of the fields, and what they say while they are empty.
const TRIGGER: [&str; 2] = ["settings.snippets.trigger", "settings.snippets.triggerPlaceholder"];
const LABEL: [&str; 2] = ["settings.snippets.label", "settings.snippets.labelPlaceholder"];
const CONTENT: [&str; 2] = ["settings.snippets.content", "settings.snippets.contentPlaceholder"];

fn style(has_lines: bool, window: &Window, cx: &gpui::App) -> lettera_editor::Style {
    let mut style = field_style(&look::palette(window, cx), px(12.), cx);
    if has_lines {
        style.font = "JetBrains Mono".into();
    }
    style
}

impl SnippetList {
    /// `scroll` is what it is in.
    pub fn new(scroll: ScrollHandle, cx: &mut Context<Self>) -> Self {
        Self { sights: Sights::new(scroll), add: cx.focus_handle().tab_index(0).tab_stop(true), form: None, is_full: false }
    }

    /// Follows the colours and the language.
    pub fn restyle(&self, window: &Window, cx: &mut gpui::App) {
        let Some(form) = &self.form else { return };
        for (field, words) in [(&form.trigger, TRIGGER), (&form.label, LABEL), (&form.content, CONTENT)] {
            look::renew(field, style(words == CONTENT, window, cx), words, cx);
        }
    }

    fn open(&mut self, at: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let environment = cx.global::<Environment>();
        self.is_full = at.is_none() && environment.snippets.len() >= MAX_SNIPPETS;
        if self.is_full {
            return cx.notify();
        }
        let old = at.and_then(|at| environment.snippets.get(at)).cloned();
        let first = old.as_ref().map_or(["", "", ""], |old| [&old.trigger, old.label.as_deref().unwrap_or_default(), &old.content]);
        let docs = first.map(lettera_doc::plain::document);
        let [Ok(trigger), Ok(label), Ok(content)] = docs else { return };
        let mut field = |doc, [name, hint]: [&str; 2], has_lines: bool| {
            let style = style(has_lines, window, cx);
            let texts = &cx.global::<Environment>().texts;
            let (name, hint) = (texts.get(name), texts.get(hint));
            let field = cx.new(|cx| {
                let field = EditorView::field(doc, name, hint, style, window, cx);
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
        let (trigger, a) = field(trigger, TRIGGER, false);
        let (label, b) = field(label, LABEL, false);
        let (content, c) = field(content, CONTENT, true);
        let opener = window.focused(cx);
        window.focus(&trigger.focus_handle(cx), cx);
        self.form = Some(Form { old, trigger, label, content, error: None, opener, _events: [a, b, c] });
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
        // By all that it is, and not by its name: one of a file can have none.
        let at = form.old.as_ref().and_then(|old| others.iter().position(|other| other == old));
        let old = at.map(|at| others.remove(at));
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
        let snippet = Snippet { id, trigger, content, label, extra };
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

    fn form(&self, form: &Form, colors: &Palette, window: &Window, cx: &Context<Self>) -> Stateful<Div> {
        let texts = &cx.global::<Environment>().texts;
        let title = texts.get(if form.old.is_some() { "settings.snippets.editSnippet" } else { "settings.snippets.newSnippet" });
        let save = texts.get(if form.old.is_some() { "common.save" } else { "common.add" });
        let field = |key: &str, field: &Entity<EditorView>, height: f32| {
            let has_keys = field.focus_handle(cx).is_focused(window);
            let name = div().sized_as(SMALL).text_color(color(colors.muted_foreground)).child(texts.get(key));
            div().flex().flex_col().gap_1().child(name).child(field_box(has_keys, colors).h(px(height)).child(field.clone()))
        };
        let error = form.error.clone().map(|error| {
            let alert = div().id("snippet-error").role(Role::Alert).spoken().aria_label(error.clone()).sized_as(SMALL);
            alert.text_color(color(colors.destructive)).child(error)
        });
        let button = |id: &'static str, name: SharedString, tone| {
            action(id, name.clone(), tone, Size::Medium, colors).px_3().text_size(px(12.)).debug_selector(|| id.to_owned()).child(name)
        };
        let buttons = div()
            .flex()
            .gap_2()
            .child(button("snippet-save", save, Tone::Primary).on_click(cx.listener(|this, _, window, cx| this.save(window, cx))))
            .child(button("snippet-cancel", texts.get("common.cancel"), Tone::Secondary).on_click(cx.listener(|this, _, window, cx| this.close(window, cx))));
        let fields = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(field("settings.snippets.trigger", &form.trigger, 30.))
            .child(field("settings.snippets.label", &form.label, 30.))
            .child(field("settings.snippets.content", &form.content, 62.).pb_1p5());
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
            .rounded_xl()
            .border_1()
            .border_color(color(colors.border))
            .bg(color(colors.foreground).opacity(0.02))
            .child(div().sized_as((12., 16.)).font_weight(FontWeight::MEDIUM).child(title))
            .child(fields)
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
        let (strong, quiet, red) = (color(colors.foreground), color(colors.muted_foreground), color(colors.destructive));
        let none = (environment.snippets.is_empty() && self.form.is_none()).then(|| {
            let text = texts.get("settings.snippets.empty");
            let none = div().id("snippets-none").role(Role::Status).spoken().aria_label(text.clone()).py_4().flex().justify_center();
            none.sized_as((12., 16.)).text_color(quiet).child(text)
        });
        let rows = environment.snippets.iter().enumerate().map(|(at, snippet)| {
            let label: SharedString = snippet.label.clone().unwrap_or_else(|| snippet.trigger.clone()).into();
            let button = |what: &'static str, picture, key: &str| {
                action((what, at), texts.with(key, "label", &label), Tone::Ghost, Size::Icon, &colors)
                    .debug_selector(|| format!("{what}-{at}"))
                    .child(action_icon(picture, 12., Tone::Ghost, &colors))
            };
            let edit = button("snippet-edit", "pencil", "settings.snippets.editLabel")
                .on_click(cx.listener(move |this, _, window, cx| this.open(Some(at), window, cx)));
            let name = texts.with("settings.snippets.deleteLabel", "label", &label);
            let delete = bare(("snippet-delete", at), name, &colors)
                .debug_selector(|| format!("snippet-delete-{at}"))
                .group("snippet-delete")
                .tab_index(0)
                .flex_none()
                .size(px(24.))
                .rounded_lg()
                .hover(move |s| s.bg(strong.opacity(0.1)))
                .child(sized("trash2", 12., quiet).group_hover("snippet-delete", move |s| s.text_color(red)))
                .on_click(cx.listener(move |this, _, window, cx| this.delete(at, window, cx)));
            let trigger = div()
                .flex_none()
                .px_1p5()
                .py_0p5()
                .rounded_sm()
                .bg(strong.opacity(0.05))
                .border_1()
                .border_color(color(colors.border))
                .sized_as(SMALL)
                .font_family("JetBrains Mono")
                .text_color(color(colors.primary))
                .child(snippet.trigger.clone());
            let line = div()
                .on_action(cx.listener(move |this, _: &RenameTab, window, cx| this.open(Some(at), window, cx)))
                .flex()
                .items_center()
                .justify_between()
                .py_1p5()
                .px_2()
                .rounded_lg()
                .hover(move |s| s.bg(strong.opacity(0.05)))
                .child(div().flex().items_center().gap_2().min_w_0().child(trigger).child(div().min_w_0().truncate().sized_as((12., 16.)).text_color(quiet).child(label.clone())))
                .child(div().flex().flex_none().items_center().gap_1().child(edit).child(delete));
            self.sights.around(1 + at, line)
        });
        let rows: Vec<_> = rows.collect();
        let last = match &self.form {
            Some(form) => self.form(form, &colors, window, cx).into_any_element(),
            None => {
                let name = texts.get("settings.snippets.addSnippet");
                let button = bare("snippet-add", name.clone(), &colors)
                    .debug_selector(|| "snippet-add".into())
                    .group("snippet-add")
                    .track_focus(&self.add)
                    .h(px(24.))
                    .gap_1p5()
                    .sized_as((12., 16.))
                    .text_color(quiet)
                    .hover(move |s| s.text_color(strong))
                    .child(sized("plus", 14., quiet).group_hover("snippet-add", move |s| s.text_color(strong)))
                    .child(name)
                    .on_click(cx.listener(|this, _, window, cx| this.open(None, window, cx)));
                button.into_any_element()
            }
        };
        let full = self.is_full.then(|| {
            let text = texts.with("settings.snippets.maxReached", "count", &MAX_SNIPPETS.to_string());
            div().id("snippets-full").role(Role::Alert).spoken().aria_label(text.clone()).sized_as(SMALL).text_color(red).child(text)
        });
        let last = self.sights.around(0, last).flex().flex_col().when(self.form.is_none(), |last| last.items_start());
        div().flex().flex_col().gap_4().children(none).children(rows).child(last).children(full)
    }
}
