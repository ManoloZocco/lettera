//! The panel that makes one file of the chapters of a project.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla, KeyDownEvent, Pixels, Role, ScrollStrategy, SharedString,
    Stateful, Subscription, Toggled, UniformListScrollHandle, Window, black, div, prelude::*, px, relative, uniform_list,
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
use crate::notices::{Mood, Remedy};
use crate::pages::{Make, PagesView};
use crate::palette::field_style;
use crate::controls::{Scale, Size, Tone, Track, action, action_icon, scale_slider, small_select};
use crate::icons::sized;
use crate::popup::{HasMenus, Item, Menus, Place};
use crate::shade::{Shade, Shaded as _};
use crate::ui::{Keys, bare, sheet, sheet_close, step_inside, switch};
use crate::{Environment, LetteraWindow, sync};

/// The fonts that a manuscript can have.
const FONTS: [&str; 4] = ["Literata", "Inter", "Georgia", "Times New Roman"];
/// The formats, with their names.
const FORMATS: [(Format, &str); 5] =
    [(Format::Pdf, "PDF"), (Format::Word, "DOCX"), (Format::Odt, "ODT"), (Format::Html, "HTML"), (Format::Markdown, "Markdown")];

/// The user is done.
pub struct Closed;

/// How wide the columns beside the pages are.
const COLUMN: Pixels = px(280.);
/// How high a chapter is in the list.
const CHAPTER: Pixels = px(28.5);
/// The name of a row, for what is seen only under the pointer.
const ROW: &str = "compile-row";

/// A change of the style that a control makes.
type Set = Rc<dyn Fn(&mut Style)>;

/// What a menu of the panel does.
#[derive(Clone)]
enum Does {
    Set(Set),
    Export(Format),
}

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
    menus: Menus<Does>,
    /// The one of the button that exports.
    format: Format,
    /// What a screen reader hears after a move.
    said: SharedString,
    focus: FocusHandle,
    list: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<Closed> for CompilePanel {}

impl HasMenus<Does> for CompilePanel {
    fn menus(&mut self) -> &mut Menus<Does> {
        &mut self.menus
    }

    fn chosen(&mut self, what: Does, _: &mut Window, cx: &mut Context<Self>) {
        match what {
            Does::Set(set) => self.change(|style| set(style), cx),
            Does::Export(format) => {
                self.format = format;
                self.export(format, cx);
            }
        }
    }
}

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
        div().px_3().py_1().rounded_lg().text_size(px(13.)).bg(color(colors.background)).text_color(color(colors.foreground)).child(self.title.clone())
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

/// The same, with the small text of this panel.
fn small_field(label: SharedString, text: &str, window: &mut Window, cx: &mut App) -> Option<Entity<EditorView>> {
    let field = field(label, text, window, cx)?;
    let style = small_style(window, cx);
    field.update(cx, |field, cx| field.set_style(style, cx));
    Some(field)
}

fn small_style(window: &Window, cx: &App) -> lettera_editor::Style {
    field_style(&look::palette(window, cx), px(11.), cx)
}

/// The name of a column.
fn heading(text: &str) -> Div {
    div().text_size(px(12.)).line_height(px(16.)).font_weight(FontWeight::MEDIUM).child(text.to_uppercase())
}

/// Says something that went wrong in the window in front: the one that asked may not be there.
fn tell(key: &'static str, detail: String, cx: &mut App) {
    cx.defer(move |cx| {
        let Some(window) = crate::front(cx) else { return };
        window
            .update(cx, |this, _, cx| {
                let text = cx.global::<Environment>().texts.get(key);
                this.notify(Mood::Bad, "compile", text, Some(detail.into()), None, cx);
            })
            .ok();
    });
}

impl CompilePanel {
    pub fn new(project: Project, window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let texts = &cx.global::<Environment>().texts;
        let names = [texts.get("compile.varKeyPlaceholder"), texts.get("compile.varValuePlaceholder")];
        let [name, value] = names.map(|name| small_field(name, "", window, cx));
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
                menus: Menus::default(),
                format: Format::Pdf,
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

    /// What there is in the menu that is open, and where it is.
    #[cfg(test)]
    pub fn menu(&self, cx: &App) -> Option<Vec<SharedString>> {
        Some(self.menus.open()?.read(cx).labels())
    }

    #[cfg(test)]
    pub fn menu_at(&self, cx: &App) -> Option<usize> {
        Some(self.menus.open()?.read(cx).selected())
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
        let style = small_style(window, cx);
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

    fn row(&self, at: usize, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let (file, count) = (&self.project.chapters[at].file, self.project.chapters.len());
        let chosen = self.project.chosen.contains(&file.id);
        let title: SharedString = file.title.clone().into();
        let about = match file.missing {
            true => texts.get("compile.missing"),
            false => format!("{} {}", texts.number(file.word_count), texts.get("compile.words")).into(),
        };
        let words = (!file.missing).then(|| texts.number(file.word_count));
        let arrow = |id: &'static str, icon, key: &str, to: Option<usize>, cx: &mut Context<Self>| {
            let button = action((id, at), format!("{}: {title}", texts_get(key, cx)).into(), Tone::Ghost, Size::Icon, colors)
                .debug_selector(|| format!("{id}-{at}"))
                // The list has its own keys for this.
                .tab_stop(false)
                .child(action_icon(icon, 12., Tone::Ghost, colors));
            let Some(to) = to else {
                let button = button.a11y_synthetic_children(|b| b.parent_node().set_disabled()).opacity(0.5).cursor_not_allowed();
                return button.on_click(|_, _, cx| cx.stop_propagation());
            };
            button.on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.move_to(at, to, cx);
            }))
        };
        let up = arrow("chapter-up", "chevron-up", "compile.moveUp", at.checked_sub(1), cx);
        let down = arrow("chapter-down", "chevron-down", "compile.moveDown", Some(at + 1).filter(|to| *to < count), cx);
        let arrows = div()
            .absolute()
            .right_1()
            .top(px(2.25))
            .flex()
            .gap_0p5()
            .rounded_lg()
            .bg(color(colors.background))
            .shade(Shade::Small)
            .opacity(0.)
            .group_hover(ROW, |arrows| arrows.opacity(1.))
            .child(up)
            .child(down);
        let (strong, quiet, red) = (color(colors.foreground), color(colors.muted_foreground), color(colors.destructive));
        let tick = div().flex_none().size(px(13.)).flex().items_center().justify_center().rounded(px(2.5)).border_1();
        let tick = match chosen {
            true => tick.border_color(color(colors.primary)).bg(color(colors.primary)).child(sized("check", 11., color(colors.primary_foreground))),
            false => tick.border_color(color(colors.control_border)),
        };
        let icon = match file.missing {
            true => sized("triangle-alert", 12., red),
            false => sized("file-text", 12., if chosen { strong } else { quiet }).opacity(0.4),
        };
        let dragged = Dragged { at, title: title.clone(), colors: *colors };
        let over = color(colors.primary).opacity(0.1);
        let has_keys = at == self.at && self.list.is_focused(window) && window.last_input_was_keyboard();
        let name = div().flex_1().min_w_0().truncate().when(file.missing, |name| name.line_through().text_color(red)).child(title.clone());
        let words = words.map(|words| div().flex_none().text_color(quiet).child(words));
        let row = bare(("chapter", at), format!("{title}, {about}").into(), colors)
            .debug_selector(|| format!("chapter-{at}"))
            .group(ROW)
            .role(Role::ListBoxOption)
            .aria_position_in_set(at + 1)
            .aria_size_of_set(count)
            .aria_selected(chosen)
            .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
            .when(at == self.at, |row| row.aria_active_descendant())
            .relative()
            .flex_1()
            .min_w_0()
            .h(CHAPTER)
            .mx_1()
            .px_2()
            .gap_2()
            .justify_start()
            .rounded_lg()
            .text_size(px(11.))
            .line_height(px(16.5))
            .text_color(if chosen { strong } else { quiet })
            .when(has_keys, |row| row.bg(strong.opacity(0.05)))
            .child(sized("grip-vertical", 12., quiet))
            .child(tick)
            .child(icon)
            .child(name)
            .children(words)
            .child(arrows)
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(at, cx)))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .drag_over::<Dragged>(move |row, _, _, _| row.bg(over))
            .on_drop(cx.listener(move |this, dragged: &Dragged, _, cx| this.move_to(dragged.at, at, cx)));
        div().w_full().flex().child(row).into_any_element()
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
            cx.processor(move |this, range: std::ops::Range<usize>, window, cx| {
                range.filter(|at| *at < this.project.chapters.len()).map(|at| this.row(at, &colors_, window, cx)).collect::<Vec<_>>()
            }),
        );
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex_none()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(color(colors.border))
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .child(
                        div().mb_1().flex().items_center().justify_between().child(heading(&name)).child(
                            bare("chapters-all", all.clone(), colors)
                                .debug_selector(|| "chapters-all".to_owned())
                                .tab_index(0)
                                .h(px(24.))
                                .text_color(color(colors.primary))
                                .hover(|s| s.opacity(0.8))
                                .child(all)
                                .on_click(cx.listener(|this, _, _, cx| this.toggle_all(cx))),
                        ),
                    )
                    .child(div().id("chapters-count").role(Role::Status).spoken().aria_label(about.clone()).text_color(color(colors.muted_foreground)).child(about)),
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
                    .py_1()
                    .child(rows.track_scroll(&self.scroll).size_full()),
            )
    }

    // How it is made.

    fn change(&mut self, set: impl Fn(&mut Style), cx: &mut Context<Self>) {
        set(&mut self.project.style);
        self.changed(cx);
    }

    /// A row of the settings: its name, and what changes it.
    fn line(label: SharedString, control: impl IntoElement) -> Div {
        div().flex().items_center().justify_between().gap_2().px_1().child(div().min_w_0().child(label)).child(control)
    }

    /// A few things to choose from. The names that are not in the texts are shown as they are.
    fn choices<T: Clone + PartialEq + 'static>(
        &mut self,
        id: &'static str,
        now: &T,
        set: fn(&mut Style, T),
        options: impl IntoIterator<Item = (T, &'static str)>,
        colors: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = texts_get(id, cx);
        let named = |(value, name): (T, &'static str)| (value, if name.starts_with("compile.") { texts_get(name, cx) } else { name.into() });
        let options: Vec<(T, SharedString)> = options.into_iter().map(named).collect();
        let shown = options.iter().find(|(value, _)| value == now).map(|(_, name)| name.clone()).unwrap_or_default();
        let button = small_select(id, label.clone(), shown, options.iter().map(|(_, name)| name.clone()), colors);
        let now = now.clone();
        let items = move |_: &App| {
            let item = |(value, name): &(T, SharedString)| {
                let (is_on, value) = (*value == now, value.clone());
                Item::new(name.clone(), Does::Set(Rc::new(move |style| set(style, value.clone())))).on(is_on)
            };
            options.iter().map(item).collect()
        };
        Self::line(label.clone(), self.menus.on(button, (id, label), Place::Below, items, cx))
    }

    fn switch(&self, id: &'static str, on: bool, set: fn(&mut Style), colors: &Palette, cx: &mut Context<Self>) -> Div {
        let label = texts_get(id, cx);
        let switch = switch(id, label.clone(), on, colors).on_click(cx.listener(move |this, _, _, cx| this.change(set, cx)));
        Self::line(label, switch)
    }

    fn style(&mut self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> [Div; 4] {
        let style = self.project.style.clone();
        let group = |key: &str, rows: Vec<Div>, cx: &App| {
            let name = div().mb_2().px_1().font_weight(FontWeight::SEMIBOLD).text_color(color(colors.muted_foreground)).child(texts_get(key, cx).to_uppercase());
            div().mb_4().child(name).child(div().flex().flex_col().gap_2().children(rows))
        };
        let separators =
            [(Separator::Page, "compile.sep.pageBreak"), (Separator::Rule, "compile.sep.hr"), (Separator::Space, "compile.sep.space")];
        let mut apart = vec![
            self.choices("compile.separator", &style.separator, |s, value| s.separator = value, separators, colors, cx),
            self.switch("compile.autoHeading", style.titles, |s| s.titles = !s.titles, colors, cx),
        ];
        if style.titles {
            apart.push(self.choices("compile.headingLevel", &style.level, |s, value| s.level = value, [(1, "H1"), (2, "H2"), (3, "H3")], colors, cx));
        }
        let this = cx.weak_entity();
        let slide = Rc::new(move |size: f64, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| this.change(|s| s.size = size, cx)).ok();
        });
        let label = texts_get("compile.fontSize", cx);
        let text: SharedString = format!("{}pt", style.size).into();
        let scale = Scale { value: style.size, range: (10., 14.), step: 1., arrow: 1., text: text.clone() };
        let slider = div().w(px(64.)).child(scale_slider("compile.fontSize", label.clone(), scale, Track::Filled, false, slide, colors));
        let size = div().flex().items_center().gap_1().child(slider).child(div().w_6().flex().justify_end().text_color(color(colors.muted_foreground)).child(text));
        let spacings = [(LineSpacing::Single, "compile.ls.single"), (LineSpacing::OnePointFive, "1.5"), (LineSpacing::Double, "compile.ls.double")];
        let letters = vec![
            self.choices("compile.font", &style.font, |s, value| s.font = value, FONTS.map(|font| (font.to_owned(), font)), colors, cx),
            Self::line(label, size).h(px(16.5)),
            self.choices("compile.lineSpacing", &style.spacing, |s, value| s.spacing = value, spacings, colors, cx),
        ];
        let margins =
            [(Margins::Narrow, "compile.margins.narrow"), (Margins::Normal, "compile.margins.normal"), (Margins::Wide, "compile.margins.wide")];
        let mut page = vec![
            self.choices("compile.margins", &style.margins, |s, value| s.margins = value, margins, colors, cx),
            self.switch("compile.pageNumbers", style.numbers, |s| s.numbers = !s.numbers, colors, cx),
        ];
        if style.numbers {
            let places = [(PageNumbers::BottomCenter, "compile.pn.center"), (PageNumbers::BottomRight, "compile.pn.right")];
            page.push(self.choices("compile.pageNumberPos", &style.numbers_at, |s, value| s.numbers_at = value, places, colors, cx));
        }
        let variables = vec![self.variable_rows(colors, window, cx)];
        [
            group("compile.separation", apart, cx),
            group("compile.typography", letters, cx),
            group("compile.layout", page, cx),
            group("compile.variables", variables, cx),
        ]
    }

    // The variables.

    fn add_field(&mut self, name: String, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = small_field(name.clone().into(), value, window, cx) else { return };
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

    /// The name of the new variable, with only what a document can write.
    fn new_name(&self, cx: &App) -> String {
        self.new[0].read(cx).text().chars().filter(|c| c.is_ascii_alphanumeric() || "_-".contains(*c)).collect()
    }

    fn add_variable(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (name, value) = (self.new_name(cx), self.new[1].read(cx).text());
        if name.is_empty() {
            return;
        }
        self.variables.retain(|(other, ..)| *other != name);
        self.project.style.variables.insert(name.clone(), value.clone());
        self.add_field(name, &value, window, cx);
        let labels = ["compile.varKeyPlaceholder", "compile.varValuePlaceholder"].map(|key| texts_get(key, cx));
        if let [Some(name), Some(value)] = labels.map(|label| small_field(label, "", window, cx)) {
            window.focus(&name.focus_handle(cx), cx);
            self.new = [name, value];
        }
        self.changed(cx);
    }

    fn variable_rows(&self, colors: &Palette, window: &Window, cx: &mut Context<Self>) -> Div {
        let remove = texts_get("common.delete", cx);
        let (strong, quiet, red) = (color(colors.foreground), color(colors.muted_foreground), color(colors.destructive));
        let (primary, edge) = (color(colors.primary), color(colors.control_border));
        let row = |(ix, (name, field, _)): (usize, &(String, Entity<EditorView>, Subscription))| {
            let key = name.clone();
            let gone = bare(("variable-remove", ix), format!("{remove}: {name}").into(), colors)
                .debug_selector(|| format!("variable-remove-{ix}"))
                .tab_index(0)
                .group("variable-remove")
                .flex_none()
                .size(px(24.))
                .rounded_sm()
                .opacity(0.)
                .group_hover(ROW, |s| s.opacity(1.))
                .focus_visible(|s| s.opacity(1.))
                .child(sized("x", 12., quiet).group_hover("variable-remove", move |s| s.text_color(red)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.variables.retain(|(name, ..)| *name != key);
                    this.project.style.variables.remove(&key);
                    // This button goes away with its row.
                    window.focus(&this.new[0].focus_handle(cx), cx);
                    this.changed(cx);
                }));
            let name = div().max_w(px(90.)).flex_none().truncate().rounded_sm().px_1p5().py_0p5().bg(color(colors.muted)).text_color(quiet).font_family("JetBrains Mono").child(name.clone());
            let is_here = field.focus_handle(cx).is_focused(window);
            let value = div().flex_1().min_w_0().px_1().py_0p5().border_b_1().border_color(if is_here { primary } else { gpui::transparent_black() });
            let value = value.when(!is_here, |value| value.hover(move |s| s.border_color(edge))).child(field.clone());
            div().id(("variable", ix)).group(ROW).flex().items_center().gap_1p5().px_1().py_0p5().rounded_lg().hover(move |s| s.bg(strong.opacity(0.05))).child(name).child(value).child(gone)
        };
        let rows: Vec<_> = self.variables.iter().enumerate().map(row).collect();
        let add = action("variable-add", texts_get("compile.addVariable", cx), Tone::Primary, Size::Icon, colors)
            .debug_selector(|| "variable-add".to_owned())
            .font_weight(FontWeight::MEDIUM)
            .child("+");
        let add = match self.new_name(cx).is_empty() {
            true => add.tab_stop(false).a11y_synthetic_children(|b| b.parent_node().set_disabled()).opacity(0.5).cursor_not_allowed(),
            false => add.on_click(cx.listener(|this, _, window, cx| this.add_variable(window, cx))),
        };
        let boxed = |field: &Entity<EditorView>| div().h(px(26.5)).px_1p5().py_1().rounded_lg().border_1().border_color(edge).child(field.clone());
        let [name, value] = &self.new;
        let new = div().mt(px(if rows.is_empty() { 4. } else { 6. })).pt_2().border_t_1().border_dashed().border_color(color(colors.border)).flex().items_center().gap_1();
        let new = new.child(boxed(name).flex_none().w(px(75.))).child(boxed(value).flex_1().min_w_0()).child(add);
        div().flex().flex_col().gap_1p5().children(rows).child(new)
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
        let quiet = color(colors.muted_foreground);
        let bar = || div().flex_none().flex().items_center().justify_between().px_4().py_2().border_color(border).bg(black().opacity(0.02));
        let head = bar()
            .border_b_1()
            .child(div().flex().items_center().gap_3().min_w_0().child(sized("grip-horizontal", 14., quiet)).child(heading(&self.title(cx)).min_w_0().truncate()))
            .child(sheet_close(|cx: &mut Context<Self>| cx.emit(Closed), &colors, cx));
        // In a small window there is no room for the pages, and the foot has to be there.
        let room = window.viewport_size();
        let (width, height) = ((room.width * 0.95).min(px(1200.)), (room.height * 0.85).min(px(800.)));
        let has_pages = room.width > px(900.);
        let chapters = self.chapters(&colors, cx).border_r_1().border_color(border);
        let chapters = if has_pages { chapters.w(COLUMN).flex_none() } else { chapters.flex_1().min_w_0() };
        let pages = has_pages.then(|| {
            self.pages.update(cx, |pages, cx| pages.fit(width - COLUMN * 2. - px(4.), cx));
            self.preview((border, quiet), cx)
        });
        let name = div().flex_none().px_3().py_2().border_b_1().border_color(border).child(heading(&texts_get("compile.settings", cx)));
        let style = div().id("compile-style").flex_1().min_h_0().overflow_y_scroll().p_3().text_size(px(11.)).line_height(px(16.5)).children(self.style(&colors, window, cx));
        let style = div().flex().flex_col().w(COLUMN).max_w(relative(0.6)).flex_none().border_l_1().border_color(border).child(name).child(style);
        let body = div().flex().flex_1().min_h_0().child(chapters).children(pages).child(style);
        let foot = bar().justify_end().border_t_1().child(self.export_button(&colors, cx));
        let content = div().flex().flex_col().h(height).child(head).child(body).child(foot).children(self.menus.open()).into_any_element();
        let keys: Keys<Self> = (|cx| cx.emit(Closed), Self::step);
        sheet(("compile", self.title(cx), width), Some(&self.focus), keys, &colors, vec![content], cx)
    }
}

impl CompilePanel {
    fn title(&self, cx: &App) -> SharedString {
        format!("{} — {}", texts_get("compile.title", cx), self.project.title).into()
    }

    /// The pages, with how much there is in them.
    fn preview(&self, (border, quiet): (Hsla, Hsla), cx: &App) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let wanted = self.project.wanted();
        let middle = div().flex_1().min_w_0().flex().flex_col().text_color(quiet);
        if wanted.is_empty() {
            let text = texts.get("compile.noDocuments");
            let none = div().id("compile-none").role(Role::Status).spoken().aria_label(text.clone()).flex_1().flex().items_center().justify_center();
            return middle.child(none.text_size(px(12.)).child(text));
        }
        let words: usize = wanted.iter().map(|chapter| chapter.file.word_count).sum();
        let (chapters, words) = (format!("{} {}", wanted.len(), texts.get("compile.chapters")), format!("{} {}", texts.number(words), texts.get("compile.words")));
        let count = div().flex_none().flex().justify_between().px_4().py(px(6.)).border_b_1().border_color(border).text_size(px(11.)).line_height(px(16.5));
        middle.bg(black().opacity(0.06)).child(count.child(chapters).child(words)).child(div().flex_1().min_h_0().child(self.pages.clone()))
    }

    /// The button that exports, with the one of the other formats beside it.
    fn export_button(&mut self, colors: &Palette, cx: &mut Context<Self>) -> Div {
        let format = self.format;
        let name = FORMATS.iter().find(|(of, _)| *of == format).map_or("", |(_, name)| name);
        let label: SharedString = format!("{} {name}", texts_get("compile.export", cx)).into();
        let choose = texts_get("compile.chooseFormat", cx);
        let is_off = self.project.wanted().is_empty();
        let (ink, back, line) = match is_off {
            true => (color(colors.muted_foreground), color(colors.muted), color(colors.muted_foreground).opacity(0.1)),
            false => (color(colors.primary_foreground), color(colors.primary), color(colors.primary_foreground).opacity(0.2)),
        };
        let part = |id, label| bare(id, label, colors).h(px(32.)).text_color(ink).bg(back);
        let main = part("compile-export", label.clone()).debug_selector(|| "compile-export".to_owned()).rounded_none().rounded_l_xl().gap_2().px_4();
        let main = main.text_size(px(12.)).font_weight(FontWeight::MEDIUM).child(sized("download", 14., ink)).child(label);
        let more = part("compile-formats", choose.clone()).debug_selector(|| "compile-formats".to_owned()).relative().rounded_none().rounded_r_xl().px_2().border_l_1().border_color(line).child(sized("chevron-down", 12., ink));
        let both = div().flex();
        if is_off {
            let off = |button: Stateful<Div>| button.a11y_synthetic_children(|b| b.parent_node().set_disabled()).cursor_not_allowed();
            return both.child(off(main)).child(off(more));
        }
        let lit = move |button: Stateful<Div>| button.tab_index(0).hover(move |s| s.bg(back.opacity(0.9)));
        let items = |_: &App| FORMATS.map(|(format, name)| Item::new(name.into(), Does::Export(format))).into();
        both.child(lit(main).on_click(cx.listener(move |this, _, _, cx| this.export(format, cx))))
            .child(self.menus.on(lit(more), ("compile-formats", choose), Place::Above, items, cx))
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
                return self.notify(Mood::Plain, "compile", texts.get("project.create.hint"), None, Some(button), cx);
            }
            (None, None) => return self.notify(Mood::Bad, "compile", texts.get("project.create.noFolder"), None, None, cx),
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
                        this.notify(Mood::Good, "compile", text, None, None, cx);
                        this.read_files(cx);
                    }
                    this.show_compile(project, window, cx);
                }
                Err(trouble) => {
                    let (key, detail) = match trouble {
                        Trouble::Unreadable(detail) => ("project.unreadable", detail),
                        Trouble::NotMade(detail) => ("project.create.error", detail),
                    };
                    this.notify(Mood::Bad, "compile", this.texts(cx).get(key), Some(detail.into()), None, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn show_compile(&mut self, project: Project, window: &mut Window, cx: &mut Context<Self>) {
        self.palette = None;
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
