//! The panel that makes one file of the chapters of a project.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, Role, ScrollStrategy, SharedString,
    Subscription, Toggled, UniformListScrollHandle, Window, div, prelude::*, px, relative, uniform_list,
};
use lettera_editor::{EditorEvent, EditorView};
use lettera_formats::export::{LineSpacing, Margins, PageNumbers};
use lettera_theme::Palette;
use lettera_workspace::panes::Kind;
use lettera_workspace::paths::folder;

use crate::ui::Spoken as _;
use crate::export::Format;
use crate::look::{self, color};
use crate::manuscript::{self, Project, Separator, Style, Trouble, is_project, project_of};
use crate::notices::Remedy;
use crate::pages::{Make, PagesView};
use crate::palette::field_style;
use crate::ui::{Keys, button, choice, dialog, option, step_inside, steps, switch};
use crate::{Environment, LetteraWindow, sync};

/// The fonts that a manuscript can have.
const FONTS: [&str; 4] = ["Literata", "Inter", "Georgia", "Times New Roman"];
/// The formats, with their names.
const FORMATS: [(Format, &str); 5] =
    [(Format::Pdf, "PDF"), (Format::Word, "Word"), (Format::Odt, "ODT"), (Format::Html, "HTML"), (Format::Markdown, "Markdown")];

/// The user is done.
pub struct Closed;

/// A change of the style that a control makes.
type Set = Rc<dyn Fn(&mut Style)>;

pub struct CompilePanel {
    project: Project,
    /// What it will be on the paper.
    pages: Entity<PagesView>,
    /// The chapter that the keys are at.
    at: usize,
    /// The names of the variables, with the fields of their values.
    variables: Vec<(String, Entity<EditorView>, Subscription)>,
    /// The name and the value of a new one.
    new: [Entity<EditorView>; 2],
    /// What a screen reader hears after a move.
    said: SharedString,
    focus: FocusHandle,
    list: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<Closed> for CompilePanel {}

impl Focusable for CompilePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.list.clone()
    }
}

/// A chapter that the user is dragging.
#[derive(Clone)]
struct Dragged {
    at: usize,
    title: SharedString,
    colors: Palette,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let colors = &self.colors;
        div().px_3().py_1().rounded_md().text_size(px(13.)).bg(color(colors.background)).text_color(color(colors.foreground)).child(self.title.clone())
    }
}

/// A field with a text in it.
pub(crate) fn field(label: SharedString, text: &str, window: &mut Window, cx: &mut App) -> Option<Entity<EditorView>> {
    let field = new_field(label, text, window, cx)?;
    Some(cx.new(|cx| field(window, cx)))
}

/// The same, where Enter starts a new line.
pub(crate) fn area(label: SharedString, text: &str, window: &mut Window, cx: &mut App) -> Option<Entity<EditorView>> {
    let field = new_field(label, text, window, cx)?;
    Some(cx.new(|cx| field(window, cx).with_lines()))
}

fn new_field(label: SharedString, text: &str, window: &Window, cx: &App) -> Option<impl FnOnce(&mut Window, &mut Context<EditorView>) -> EditorView + use<>> {
    let doc = lettera_doc::plain::document(text).ok()?;
    let style = field_style(&look::palette(window, cx), px(12.), cx);
    Some(move |window: &mut Window, cx: &mut Context<EditorView>| EditorView::field(doc, label.clone(), label, style, window, cx))
}

/// Says something that went wrong in the window in front: the one that asked may not be there.
fn tell(key: &'static str, detail: String, cx: &mut App) {
    cx.defer(move |cx| {
        let window = cx.active_window().or_else(|| cx.windows().first().copied());
        let Some(window) = window.and_then(|window| window.downcast::<LetteraWindow>()) else { return };
        window
            .update(cx, |this, _, cx| {
                let text = cx.global::<Environment>().texts.get(key);
                this.notify("compile", text, Some(detail.into()), None, cx);
            })
            .ok();
    });
}

impl CompilePanel {
    pub fn new(project: Project, window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let texts = &cx.global::<Environment>().texts;
        let names = [texts.get("compile.varKeyPlaceholder"), texts.get("compile.varValuePlaceholder")];
        let [name, value] = names.map(|name| field(name, "", window, cx));
        let new = [name?, value?];
        Some(cx.new(|cx| {
            // Also when something else takes the place of the panel.
            cx.on_release(|this: &mut Self, cx| this.save(cx)).detach();
            let this = cx.weak_entity();
            let source = Rc::new(move |cx: &mut App| this.read_with(cx, Self::make_pages).ok().flatten());
            let mut this = Self {
                project,
                pages: cx.new(|cx| PagesView::new(source, cx)),
                at: 0,
                variables: Vec::new(),
                new,
                said: SharedString::default(),
                focus: cx.focus_handle(),
                list: cx.focus_handle().tab_stop(true),
                scroll: UniformListScrollHandle::new(),
            };
            for (name, value) in this.project.style.variables.clone() {
                this.add_field(name, &value, window, cx);
            }
            this
        }))
    }

    #[cfg(test)]
    pub fn count_pages(&self, cx: &App) -> Option<usize> {
        self.pages.read(cx).count()
    }

    #[cfg(test)]
    pub fn project(&self) -> &Project {
        &self.project
    }

    /// The field of the name of a new variable, or the one of its value.
    #[cfg(test)]
    pub fn new_focus(&self, ix: usize, cx: &App) -> FocusHandle {
        self.new[ix].focus_handle(cx)
    }

    fn save(&mut self, cx: &mut App) {
        if let Err(error) = self.project.save() {
            tell("project.saveFailed", error, cx);
        }
    }

    /// After a change of the theme.
    pub fn restyle(&mut self, window: &Window, cx: &mut Context<Self>) {
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        for field in self.variables.iter().map(|(_, field, _)| field).chain(&self.new) {
            field.update(cx, |field, cx| field.set_style(style.clone(), cx));
        }
        cx.notify();
    }

    fn make_pages(&self, cx: &App) -> Option<Make> {
        let chapters = self.project.wanted();
        let (folder, title, style) = (self.project.folder.clone(), self.project.title.clone(), self.project.style.clone());
        let settings = cx.global::<Environment>().settings.clone();
        (!chapters.is_empty()).then(|| Box::new(move || manuscript::pages(&folder, &chapters, &title, &style, &settings)) as Make)
    }

    /// The manuscript is not the one of before.
    fn changed(&mut self, cx: &mut Context<Self>) {
        self.pages.update(cx, |pages, cx| pages.refresh(cx));
        cx.notify();
    }

    // The chapters.

    fn toggle(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(chapter) = self.project.chapters.get(at) else { return };
        let (id, chosen) = (&chapter.file.id, &mut self.project.chosen);
        if !chosen.remove(id) {
            chosen.insert(id.clone());
        }
        self.at = at;
        self.changed(cx);
    }

    fn are_all_chosen(&self) -> bool {
        self.project.chapters.iter().all(|chapter| self.project.chosen.contains(&chapter.file.id))
    }

    fn toggle_all(&mut self, cx: &mut Context<Self>) {
        if self.are_all_chosen() {
            self.project.chosen.clear();
        } else {
            self.project.chosen = self.project.chapters.iter().map(|chapter| chapter.file.id.clone()).collect();
        }
        self.changed(cx);
    }

    fn move_to(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let count = self.project.chapters.len();
        if from == to || from >= count || to >= count {
            return;
        }
        let chapter = self.project.chapters.remove(from);
        let said = cx.global::<Environment>().texts.get("compile.movedTo");
        self.said = said
            .replace("{{position}}", &(to + 1).to_string())
            .replace("{{total}}", &count.to_string())
            .replace("{{title}}", &chapter.file.title)
            .into();
        self.project.chapters.insert(to, chapter);
        self.changed(cx);
        self.go_to(to, cx);
    }

    fn go_to(&mut self, at: usize, cx: &mut Context<Self>) {
        self.at = at;
        self.scroll.scroll_to_item(at, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn list_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let last = self.project.chapters.len().saturating_sub(1);
        let (up, down) = (self.at.saturating_sub(1), (self.at + 1).min(last));
        let moves = event.keystroke.modifiers.alt;
        match event.keystroke.key.as_str() {
            "up" if moves => self.move_to(self.at, up, cx),
            "down" if moves => self.move_to(self.at, down, cx),
            "up" => self.go_to(up, cx),
            "down" => self.go_to(down, cx),
            "home" => self.go_to(0, cx),
            "end" => self.go_to(last, cx),
            "space" | "enter" => self.toggle(self.at, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    fn row(&self, at: usize, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let (file, count) = (&self.project.chapters[at].file, self.project.chapters.len());
        let chosen = self.project.chosen.contains(&file.id);
        let title: SharedString = file.title.clone().into();
        let about = match file.missing {
            true => texts.get("compile.missing"),
            false => format!("{} {}", texts.number(file.word_count), texts.get("compile.words")).into(),
        };
        let arrow = |sign: &'static str, key: &str, to: Option<usize>, cx: &mut Context<Self>| {
            let Some(to) = to else {
                // Only its room: there is nothing to press.
                return div().id((sign, at)).px_2().py_1().opacity(0.3).child(sign).on_click(|_, _, cx| cx.stop_propagation());
            };
            let label = format!("{}: {title}", texts_get(key, cx)).into();
            button((sign, at), label, colors).debug_selector(|| format!("chapter{sign}{at}")).tab_stop(false).child(sign).on_click(cx.listener(
                move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.move_to(at, to, cx);
                },
            ))
        };
        let up = arrow("↑", "compile.moveUp", at.checked_sub(1), cx);
        let down = arrow("↓", "compile.moveDown", Some(at + 1).filter(|to| *to < count), cx);
        let tick = div()
            .flex_none()
            .size(px(14.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_sm()
            .border_1()
            .border_color(color(if chosen { colors.primary } else { colors.muted_foreground }))
            .text_size(px(11.))
            .when(chosen, |tick| tick.child("✓"));
        let dragged = Dragged { at, title: title.clone(), colors: *colors };
        let over = color(colors.muted);
        choice("chapter", at, count, at == self.at, format!("{title}, {about}").into(), colors)
            .aria_selected(chosen)
            .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
            .gap_2()
            .child(tick)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(!chosen, |name| name.text_color(color(colors.muted_foreground)))
                    .when(file.missing, |name| name.text_color(color(colors.destructive)))
                    .child(title.clone()),
            )
            .child(div().flex_none().text_size(px(11.)).text_color(color(colors.muted_foreground)).child(about))
            .child(div().flex().flex_none().child(up).child(down))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(at, cx)))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<Dragged>(move |row, _, _, _| row.bg(over))
            .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| this.move_to(dragged.at, at, cx)))
            .into_any_element()
    }

    fn chapters(&self, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let words: usize = self.project.wanted().iter().map(|chapter| chapter.file.word_count).sum();
        let (chosen, count) = (self.project.chosen.len(), self.project.chapters.len());
        let about = format!("{chosen} / {count} — {} {}", texts.number(words), texts.get("compile.words"));
        let all = texts.get(if self.are_all_chosen() { "compile.deselectAll" } else { "compile.selectAll" });
        let name = texts.get("compile.documents");
        let colors_ = *colors;
        let rows = uniform_list(
            "chapters",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range.filter(|at| *at < this.project.chapters.len()).map(|at| this.row(at, &colors_, cx)).collect::<Vec<_>>()
            }),
        );
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px_3()
                    .py_1()
                    .text_size(px(12.))
                    .child(div().id("chapters-count").role(Role::Status).spoken().aria_label(about.clone()).child(about))
                    .child(
                        button("chapters-all", all.clone(), colors)
                            .debug_selector(|| "chapters-all".to_owned())
                            .text_color(color(colors.primary))
                            .child(all)
                            .on_click(cx.listener(|this, _, _, cx| this.toggle_all(cx))),
                    ),
            )
            .child(div().id("chapter-moved").role(Role::Status).spoken().aria_label(self.said.clone()))
            .child(
                div()
                    .id("chapters-list")
                    .role(Role::ListBox)
                    .aria_label(name)
                    .track_focus(&self.list)
                    .on_key_down(cx.listener(|this, event, _, cx| this.list_key(event, cx)))
                    .flex_1()
                    .min_h_0()
                    .px_2()
                    .pb_2()
                    .child(rows.track_scroll(&self.scroll).size_full()),
            )
    }

    // How it is made.

    fn change(&mut self, set: impl Fn(&mut Style), cx: &mut Context<Self>) {
        set(&mut self.project.style);
        self.changed(cx);
    }

    /// A few things to choose from. The names that are not in the texts are shown as they are.
    fn choices<T: Clone + PartialEq + 'static>(
        &self,
        id: &'static str,
        now: &T,
        set: fn(&mut Style, T),
        options: impl IntoIterator<Item = (T, &'static str)>,
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let label = texts_get(id, cx);
        let options = options.into_iter().enumerate().map(|(ix, (value, name))| {
            let name = if name.starts_with("compile.") { texts_get(name, cx) } else { name.into() };
            option((id, ix), name.clone(), value == *now, colors)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| this.change(|style| set(style, value.clone()), cx)))
        });
        let options: Vec<_> = options.collect();
        let group = div().id(id).role(Role::Group).aria_label(label.clone()).flex().flex_wrap().gap_1().children(options);
        div().flex().flex_col().gap_1().child(label).child(group).into_any_element()
    }

    fn switch(&self, id: &'static str, on: bool, set: Set, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let label = texts_get(id, cx);
        let switch = switch(id, label.clone(), on, colors).on_click(cx.listener(move |this, _, _, cx| this.change(|style| set(style), cx)));
        div().flex().items_center().justify_between().child(label).child(switch).into_any_element()
    }

    fn style(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let style = &self.project.style;
        let head = |key: &str, cx: &App| {
            div().mt_2().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(color(colors.muted_foreground)).child(texts_get(key, cx)).into_any_element()
        };
        let separators =
            [(Separator::Page, "compile.sep.pageBreak"), (Separator::Rule, "compile.sep.hr"), (Separator::Space, "compile.sep.space")];
        let mut rows = vec![
            head("compile.separation", cx),
            self.choices("compile.separator", &style.separator, |s, value| s.separator = value, separators, colors, cx),
            self.switch("compile.autoHeading", style.titles, Rc::new(|s| s.titles = !s.titles), colors, cx),
        ];
        if style.titles {
            rows.push(self.choices("compile.headingLevel", &style.level, |s, value| s.level = value, [(1, "H1"), (2, "H2"), (3, "H3")], colors, cx));
        }
        let this = cx.weak_entity();
        let step = Rc::new(move |more: bool, _: &mut Window, cx: &mut App| {
            let size = |s: &mut Style| s.size = (s.size + if more { 1. } else { -1. }).clamp(8., 24.);
            this.update(cx, |this, cx| this.change(size, cx)).ok();
        });
        let label = texts_get("compile.fontSize", cx);
        let size = steps("compile.fontSize", label.clone(), (style.size, format!("{} pt", style.size).into()), (8., 24.), step, colors);
        let spacings = [(LineSpacing::Single, "compile.ls.single"), (LineSpacing::OnePointFive, "1.5"), (LineSpacing::Double, "compile.ls.double")];
        let margins =
            [(Margins::Narrow, "compile.margins.narrow"), (Margins::Normal, "compile.margins.normal"), (Margins::Wide, "compile.margins.wide")];
        let fonts = FONTS.map(|font| (font.to_owned(), font));
        rows.extend([
            head("compile.typography", cx),
            self.choices("compile.font", &style.font, |s, value| s.font = value, fonts, colors, cx),
            div().flex().items_center().justify_between().child(label).child(size).into_any_element(),
            self.choices("compile.lineSpacing", &style.spacing, |s, value| s.spacing = value, spacings, colors, cx),
            head("compile.layout", cx),
            self.choices("compile.margins", &style.margins, |s, value| s.margins = value, margins, colors, cx),
            self.switch("compile.pageNumbers", style.numbers, Rc::new(|s| s.numbers = !s.numbers), colors, cx),
        ]);
        if style.numbers {
            let places = [(PageNumbers::BottomCenter, "compile.pn.center"), (PageNumbers::BottomRight, "compile.pn.right")];
            rows.push(self.choices("compile.pageNumberPos", &style.numbers_at, |s, value| s.numbers_at = value, places, colors, cx));
        }
        rows.push(head("compile.variables", cx));
        rows.extend(self.variable_rows(colors, cx));
        rows
    }

    // The variables.

    fn add_field(&mut self, name: String, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = field(name.clone().into(), value, window, cx) else { return };
        let key = name.clone();
        let events = cx.subscribe(&field, move |this, field, event, cx| {
            if matches!(event, EditorEvent::Changed) {
                let value = field.read(cx).text();
                this.project.style.variables.insert(key.clone(), value);
                this.changed(cx);
            }
        });
        self.variables.push((name, field, events));
    }

    fn add_variable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let [name, value] = [0, 1].map(|ix| self.new[ix].read(cx).text());
        // Those that a document can name.
        let name: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || "_-".contains(*c)).collect();
        if name.is_empty() {
            return;
        }
        self.variables.retain(|(other, ..)| *other != name);
        self.project.style.variables.insert(name.clone(), value.clone());
        self.add_field(name, &value, window, cx);
        let labels = ["compile.varKeyPlaceholder", "compile.varValuePlaceholder"].map(|key| texts_get(key, cx));
        if let [Some(name), Some(value)] = labels.map(|label| field(label, "", window, cx)) {
            window.focus(&name.focus_handle(cx), cx);
            self.new = [name, value];
        }
        self.changed(cx);
    }

    fn variable_rows(&self, colors: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let boxed = |field: &Entity<EditorView>| {
            div().flex_1().min_w_0().h(px(26.)).px_2().py_1().rounded_md().border_1().border_color(color(colors.border)).child(field.clone())
        };
        let remove = texts_get("common.delete", cx);
        let row = |(ix, (name, field, _)): (usize, &(String, Entity<EditorView>, Subscription))| {
            let key = name.clone();
            let gone = button(("variable-remove", ix), format!("{remove}: {name}").into(), colors)
                .debug_selector(|| format!("variable-remove-{ix}"))
                .child("×")
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.variables.retain(|(name, ..)| *name != key);
                    this.project.style.variables.remove(&key);
                    // This button goes away with its row.
                    window.focus(&this.new[0].focus_handle(cx), cx);
                    this.changed(cx);
                }));
            let name = div().w(px(80.)).flex_none().truncate().font_family("JetBrains Mono").text_size(px(11.)).child(name.clone());
            div().flex().items_center().gap_1().child(name).child(boxed(field)).child(gone).into_any_element()
        };
        let mut rows: Vec<_> = self.variables.iter().enumerate().map(row).collect();
        let add = button("variable-add", texts_get("compile.addVariable", cx), colors)
            .debug_selector(|| "variable-add".to_owned())
            .border_1()
            .border_color(color(colors.border))
            .child("+")
            .on_click(cx.listener(|this, _, window, cx| this.add_variable(window, cx)));
        let [name, value] = &self.new;
        rows.push(div().flex().items_center().gap_1().child(boxed(name)).child(boxed(value)).child(add).into_any_element());
        rows
    }

    // The file.

    /// The name to propose, that is not the one of a file that is there.
    fn name(&self, place: &Path, format: Format) -> String {
        let title: String = self.project.title.chars().map(|c| if "/\\:".contains(c) { '-' } else { c }).collect();
        let name = |n: usize| {
            let count = if n > 1 { format!(" {n}") } else { String::new() };
            format!("{title}{count}.{}", format.extension())
        };
        (1..).map(name).find(|name| !place.join(name).exists()).unwrap_or(title)
    }

    pub(crate) fn export(&mut self, format: Format, cx: &mut Context<Self>) {
        let chapters = self.project.wanted();
        if chapters.is_empty() {
            return;
        }
        let (folder, title, style) = (self.project.folder.clone(), self.project.title.clone(), self.project.style.clone());
        let settings = cx.global::<Environment>().settings.clone();
        // In the project it would be one more chapter the next time.
        let place = if format == Format::Markdown { folder.parent().unwrap_or(&folder) } else { &folder }.to_owned();
        let path = cx.prompt_for_new_path(&place, Some(&self.name(&place, format)));
        // It goes on without the panel.
        cx.spawn(async move |_, cx| {
            let Ok(Ok(Some(path))) = path.await else { return };
            let written = cx.background_spawn(async move {
                let bytes = manuscript::bytes(&folder, &chapters, &title, &style, format, &settings)?;
                lettera_disk::atomic_write(&path, &bytes).map(|()| path)
            });
            let written = written.await;
            cx.update(|cx| match written {
                Ok(path) => sync::saved(&path.to_string_lossy(), cx),
                Err(error) => tell("export.failed", error, cx),
            });
        })
        .detach();
    }

    fn step(&mut self, next: bool, window: &mut Window, cx: &mut Context<Self>) {
        step_inside(&self.focus, next, window, cx);
    }
}

fn texts_get(key: &str, cx: &App) -> SharedString {
    cx.global::<Environment>().texts.get(key)
}

impl Render for CompilePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let border = color(colors.border);
        let is_empty = self.project.wanted().is_empty();
        // In a small window there is no room for the pages, and the foot has to be there.
        let room = window.viewport_size();
        let has_pages = room.width > px(900.);
        let height = px(500.).min(room.height - px(150.)).max(px(120.));
        let chapters = self.chapters(&colors, cx).border_r_1().border_color(border);
        let chapters = if has_pages { chapters.w(px(330.)) } else { chapters.flex_1().min_w_0() };
        let pages = has_pages.then(|| div().flex_1().min_w_0().child(self.pages.clone()));
        let style = self.style(&colors, cx);
        let style = div().id("compile-style").w(px(290.)).max_w(relative(0.55)).border_l_1().border_color(border).overflow_y_scroll().p_3().flex().flex_col().gap_2().text_size(px(12.)).children(style);
        let body = div().flex().h(height).child(chapters).children(pages).child(style).into_any_element();
        let none = is_empty.then(|| {
            let text = texts_get("compile.noDocuments", cx);
            div().id("compile-none").role(Role::Status).spoken().aria_label(text.clone()).flex_1().text_color(color(colors.muted_foreground)).child(text)
        });
        let export = texts_get("compile.export", cx);
        let formats = FORMATS.map(|(format, name)| {
            button(("compile-export", format as usize), format!("{export}: {name}").into(), &colors)
                .debug_selector(|| format!("compile-{name}"))
                .border_1()
                .border_color(border)
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| this.export(format, cx)))
        });
        let foot = div().flex().flex_wrap().items_center().justify_end().gap_1p5().px_4().py_2().border_t_1().border_color(border);
        let foot = foot.children(none).when(!is_empty, |foot| foot.child(export).children(formats)).into_any_element();
        let title = format!("{}: {}", texts_get("compile.title", cx), self.project.title).into();
        let keys: Keys<Self> = (|cx| cx.emit(Closed), Self::step);
        dialog(("compile", title, px(1020.)), Some(&self.focus), keys, &colors, vec![body, foot], cx)
    }
}

impl LetteraWindow {
    /// The project of the active document, or the one of the open folder.
    fn project_folder(&self) -> Option<PathBuf> {
        let of_document = self.panes.active().and_then(|tab| project_of(folder(tab.path.as_deref()?)));
        of_document.or_else(|| project_of(self.folder.as_deref()?))
    }

    /// Opens the panel to make a manuscript. With `creating`, the open folder becomes a project if it is not one.
    pub fn compile_project(&mut self, creating: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.compile.is_some() {
            return;
        }
        let texts = self.texts(cx);
        let folder = match (self.project_folder(), &self.folder) {
            // Not one inside another: the chapters would be in both.
            (_, Some(folder)) if creating => project_of(folder).unwrap_or_else(|| folder.into()),
            (Some(folder), _) => folder,
            (None, Some(_)) => {
                let button = (texts.get("project.create.action"), Remedy::CreateProject);
                return self.notify("compile", texts.get("project.create.hint"), None, Some(button), cx);
            }
            (None, None) => return self.notify("compile", texts.get("project.create.noFolder"), None, None, cx),
        };
        let is_new = !is_project(&folder);
        // What was just written may not be on the disk yet.
        let mut unsaved = HashMap::new();
        // This window cannot be read from here, and is not among the others.
        let others: Vec<_> = cx.windows().iter().filter_map(|window| window.downcast::<Self>()?.read(cx).ok()).collect();
        for tab in others.into_iter().chain([&*self]).flat_map(|window| window.panes.tabs()) {
            if let (true, Some(path)) = (tab.unsaved && tab.kind != Kind::Image, &tab.path)
                && let Ok(text) = tab.content.to_text()
            {
                unsaved.insert(PathBuf::from(path), text);
            }
        }
        let project = cx.background_spawn(async move { Project::open(folder, &unsaved) });
        cx.spawn_in(window, async move |this, cx| {
            let project = project.await;
            this.update_in(cx, |this, window, cx| match project {
                Ok(project) => {
                    if is_new {
                        let text = this.texts(cx).with("project.create.success", "title", &project.title);
                        this.notify("compile", text, None, None, cx);
                        this.read_files(cx);
                    }
                    this.show_compile(project, window, cx);
                }
                Err(trouble) => {
                    let (key, detail) = match trouble {
                        Trouble::Unreadable(detail) => ("project.unreadable", detail),
                        Trouble::NotMade(detail) => ("project.create.error", detail),
                    };
                    this.notify("compile", this.texts(cx).get(key), Some(detail.into()), None, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn show_compile(&mut self, project: Project, window: &mut Window, cx: &mut Context<Self>) {
        (self.palette, self.settings, self.versions, self.backups) = (None, None, None, None);
        self.compile = CompilePanel::new(project, window, cx).map(|panel| {
            let events = cx.subscribe_in(&panel, window, |this, panel, _: &Closed, window, cx| {
                panel.update(cx, |panel, cx| panel.save(cx));
                this.compile = None;
                this.give_keys(window, cx);
                cx.notify();
            });
            (panel, events)
        });
        self.give_keys(window, cx);
        cx.notify();
    }
}
