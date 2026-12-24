//! How a window looks.

use gpui::{
    AnyElement, ClickEvent, Context, Div, FontWeight, IntoElement, KeyDownEvent, MouseButton, Render, Role,
    SharedString, Stateful, Window, WindowControlArea, div, prelude::*, px, relative, uniform_list,
};
use lettera_disk::FileEntry;
use lettera_theme::Palette;
use lettera_workspace::files::Language;
use lettera_workspace::MainView;
use lettera_workspace::panes::{Split, TabId};
use lettera_workspace::paths::file_name;

use crate::look::{color, palette};
use crate::menus::{
    CloseTab, CommandPalette, CopyAsHtml, OpenSettings, ShowVersions, ZoomIn, ZoomOut, ZoomReset, ExportHtml, ExportMarkdown, ExportOdt, ExportPdf, ExportWord, Find, FocusNext, FocusPrevious, GoToLine, Minimize, New, NextTab, Open, OpenFolder, PreviousTab, RenameTab, Replace, Save, SaveAs, SwapPanes,
    ToggleOrientation, ToggleSidebar, ToggleSplit, Zoom,
};
use crate::export::Format;
use crate::palette::Dismiss;
use crate::settings_panel;
use crate::window::LetteraWindow;

/// The room for the three buttons of macOS.
const TRAFFIC_LIGHTS: f32 = if cfg!(target_os = "macos") { 78. } else { 8. };

/// A number with a separator between the thousands, as the language of the app wants.
fn number(value: usize, italian: bool) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (ix, digit) in digits.chars().enumerate() {
        // Italian writes 1234, and 12.345.
        if ix > 0 && (digits.len() - ix).is_multiple_of(3) && (!italian || digits.len() > 4) {
            out.push(if italian { '.' } else { ',' });
        }
        out.push(digit);
    }
    out
}

pub(crate) fn button(id: impl Into<gpui::ElementId>, label: SharedString, colors: &Palette) -> Stateful<Div> {
    let hover = color(colors.muted);
    div()
        .id(id)
        .role(Role::Button)
        .aria_label(label)
        .tab_index(0)
        .flex()
        .items_center()
        .justify_center()
        .px_2()
        .py_1()
        .rounded_md()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .focus_visible(|s| s.border_1())
}

/// A tab that the user is dragging, and how it looks under the pointer.
#[derive(Clone)]
struct Dragged {
    pane: usize,
    id: TabId,
    name: SharedString,
    colors: Palette,
}

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .text_size(px(13.))
            .bg(color(self.colors.background))
            .text_color(color(self.colors.foreground))
            .border_1()
            .border_color(color(self.colors.border))
            .child(self.name.clone())
    }
}

impl LetteraWindow {
    fn tab_bar(&self, pane: usize, colors: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let texts = self.texts(cx);
        let (unsaved, new) = (texts.get("tabs.unsaved"), texts.get("tabs.newTab"));
        let active = self.panes.panes()[pane].active().map(|tab| tab.id());
        let tabs = self.panes.panes()[pane].tabs();
        let count = tabs.len();
        let tabs: Vec<_> = tabs.iter().enumerate().map(|(ix, tab)| {
            let (id, selected) = (tab.id(), Some(tab.id()) == active);
            let label = if tab.unsaved { format!("{}, {unsaved}", tab.title) } else { tab.title.clone() };
            let background = if selected { colors.background } else { colors.sidebar };
            let text = if selected { colors.foreground } else { colors.muted_foreground };
            let renaming = self.renaming.as_ref().filter(|(renamed, ..)| *renamed == id).map(|(_, field, _)| field.clone());
            if let Some(field) = renaming {
                return div()
                    .id(("tab", ix + pane * 1000))
                    .key_context("Overlay")
                    .on_action(cx.listener(|this, _: &Dismiss, window, cx| this.end_rename(false, window, cx)))
                    .flex_shrink_1()
                    .w(px(160.))
                    .h(px(28.))
                    .px_2()
                    .py(px(3.))
                    .rounded_md()
                    .border_1()
                    .border_color(color(colors.primary))
                    .bg(color(colors.background))
                    .child(field);
            }
            let (hover, name) = (color(colors.muted), SharedString::from(tab.title.clone()));
            let ring = color(colors.primary);
            let dragged = Dragged { pane, id, name, colors: *colors };
            div()
                .id(("tab", ix + pane * 1000))
                .debug_selector(|| format!("tab-{pane}-{ix}"))
                .role(Role::Tab)
                .aria_label(label)
                .aria_selected(selected)
                .aria_position_in_set(ix + 1)
                .aria_size_of_set(count)
                .when_some(self.tab_focus.get(&id), |tab, focus| tab.track_focus(focus))
                .tab_index(0)
                .tab_stop(selected)
                .border_1()
                .border_color(gpui::transparent_black())
                .focus_visible(move |s| s.border_color(ring))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                    this.tab_key(pane, id, &event.keystroke, window, cx);
                }))
                .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
                .drag_over::<Dragged>(move |s, _, _, _| s.bg(hover))
                .on_drop(cx.listener(move |this, dragged: &Dragged, window, cx| {
                    let from = this.panes.panes()[pane].tabs().iter().position(|tab| tab.id() == dragged.id);
                    if let Some(from) = from.filter(|_| dragged.pane == pane) {
                        this.move_tab(pane, from, ix, window, cx);
                    }
                }))
                .flex()
                .flex_shrink_1()
                .min_w(px(60.))
                .max_w(px(220.))
                .items_center()
                .gap_1()
                .pl_3()
                .pr_1()
                .h(px(28.))
                .rounded_md()
                .bg(color(background))
                .text_color(color(text))
                .on_click(cx.listener(move |this, _, window, cx| this.activate(pane, id, window, cx)))
                .on_aux_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
                    if event.is_middle_click() {
                        this.close(id, window, cx);
                    }
                }))
                .child(div().flex_1().truncate().child(tab.title.clone()))
                .when(tab.unsaved, |tab| {
                    tab.child(div().size(px(6.)).flex_none().rounded_full().bg(color(colors.primary)))
                })
                .child(
                    // Not for who uses the keys or a screen reader: Delete closes a tab.
                    div()
                        .id(("close", ix + pane * 1000))
                        .px_1()
                        .rounded_md()
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .child("×")
                        .on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.close(id, window, cx);
                        })),
                )
        }).collect();
        div()
            .id(("tabs", pane))
            .role(Role::TabList)
            .aria_label(if self.panes.split().is_some() {
                texts.with("tabs.listPane", "pane", &(pane + 1).to_string())
            } else {
                texts.get("tabs.list")
            })
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap_1()
            .children(tabs)
            .child(button(("new", pane), new, colors).child("+").on_click(cx.listener(move |this, _, window, cx| {
                this.focus_pane(pane, window, cx);
                this.new_document(window, cx);
            })))
            .into_any_element()
    }

    fn title_bar(&self, colors: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let sidebar = self.texts(cx).get("titlebar.toggleSidebar");
        div()
            .id("title-bar")
            .window_control_area(WindowControlArea::Drag)
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .h(px(40.))
            .pl(px(TRAFFIC_LIGHTS))
            .pr_2()
            .bg(color(colors.sidebar))
            .border_b_1()
            .border_color(color(colors.border))
            .child(
                button("sidebar", sidebar, colors)
                    .aria_expanded(self.sidebar_open)
                    .child("☰")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle_sidebar(cx))),
            )
            .when(self.panes.split().is_none(), |bar| bar.child(self.tab_bar(0, colors, cx)))
    }

    /// A row for each file that can be seen, with how deep it is.
    fn rows<'a>(&self, files: &'a [FileEntry], level: usize, rows: &mut Vec<(usize, &'a FileEntry)>) {
        for file in files {
            rows.push((level, file));
            if self.expanded.contains(&file.path) {
                self.rows(file.children.as_deref().unwrap_or_default(), level + 1, rows);
            }
        }
    }

    fn file_row(&self, level: usize, file: &FileEntry, colors: &Palette, cx: &Context<Self>) -> AnyElement {
        let open = self.expanded.contains(&file.path);
        let mark = if !file.is_directory { "" } else if open { "▾" } else { "▸" };
        let (path, is_folder, hover) = (file.path.clone(), file.is_directory, color(colors.sidebar_accent));
        let selected = self.panes.active().and_then(|tab| tab.path.as_deref()) == Some(file.path.as_str());
        div()
            .id(SharedString::from(file.path.clone()))
            .debug_selector(|| format!("file-{}", file.name))
            .role(Role::TreeItem)
            .aria_label(file.name.clone())
            .aria_level(level + 1)
            .aria_selected(selected)
            .when(is_folder, |row| row.aria_expanded(open))
            .flex()
            .items_center()
            .w_full()
            .h(px(26.))
            .pl(px(8. + 14. * level as f32))
            .pr_2()
            .rounded_md()
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .when(selected, |row| row.bg(hover))
            .child(div().w(px(16.)).flex_none().child(mark))
            .child(div().flex_1().truncate().child(file.name.clone()))
            .on_click(cx.listener(move |this, _, window, cx| {
                if !is_folder {
                    return this.open(&path, None, window, cx).detach();
                }
                if !this.expanded.remove(&path) {
                    this.expanded.insert(path.clone());
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn sidebar(&self, colors: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let texts = self.texts(cx);
        let (label, open) = (texts.get("sidebar.landmark"), texts.get("start.openFolder"));
        let hint = texts.get(if self.folder.is_none() { "sidebar.openFolder" } else { "sidebar.emptyFolder" });
        let tree = texts.get("sidebar.treeLabel");
        let mut rows = Vec::new();
        self.rows(&self.files, 0, &mut rows);
        let (empty, count, colors_) = (rows.is_empty(), rows.len(), *colors);
        // Only those that are on the screen are made.
        let rows = uniform_list(
            "files",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let mut rows = Vec::new();
                this.rows(&this.files, 0, &mut rows);
                let shown = rows.get(range).unwrap_or_default();
                shown.iter().map(|(level, file)| this.file_row(*level, file, &colors_, cx)).collect::<Vec<_>>()
            }),
        );
        let width = cx.global::<crate::Environment>().settings.sidebar_width as f32;
        div()
            .id("side")
            .role(Role::Complementary)
            .aria_label(label)
            .flex()
            .flex_col()
            .flex_none()
            .w(px(width))
            .h_full()
            .p_2()
            .gap_1()
            .bg(color(colors.sidebar))
            .text_color(color(colors.sidebar_foreground))
            .border_r_1()
            .border_color(color(colors.border))
            .children(self.folder.as_deref().map(|folder| {
                div().px_2().py_1().truncate().font_weight(FontWeight::SEMIBOLD).child(file_name(folder).to_owned())
            }))
            .when(empty, |side| {
                side.child(div().px_2().text_color(color(colors.muted_foreground)).child(hint))
                    .child(button("open-folder", open.clone(), colors).child(open).on_click(cx.listener(|this, _, window, cx| {
                        this.ask_folder(window, cx);
                    })))
            })
            .when(!empty, |side| {
                side.child(
                    div().id("tree").role(Role::Tree).aria_label(tree).flex_1().min_h_0().child(rows.size_full()),
                )
            })
    }

    fn pane(&mut self, pane: usize, colors: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let id: Option<TabId> = self.panes.panes()[pane].active().map(|tab| tab.id());
        let view = id.and_then(|id| self.view(id, window, cx));
        let split = self.panes.split();
        let ratio = if pane == 0 { self.panes.ratio() } else { 1. - self.panes.ratio() };
        let bar = split.is_some().then(|| {
            div().flex().flex_none().h(px(36.)).px_2().items_center().bg(color(colors.sidebar)).child(self.tab_bar(pane, colors, cx))
        });
        div()
            .debug_selector(|| format!("pane-{pane}"))
            .flex()
            .flex_col()
            .flex_grow_1()
            .flex_shrink_1()
            .flex_basis(relative(if split.is_some() { ratio } else { 1. }))
            .min_w_0()
            .min_h_0()
            .bg(color(colors.background))
            .when(pane == 1 && split == Some(Split::Horizontal), |p| p.border_l_1().border_color(color(colors.border)))
            .when(pane == 1 && split == Some(Split::Vertical), |p| p.border_t_1().border_color(color(colors.border)))
            .capture_any_mouse_down(cx.listener(move |this, _, window, cx| this.focus_pane(pane, window, cx)))
            .children(bar)
            .children(view.map(|view| div().flex_1().min_h_0().child(view)))
            .into_any_element()
    }

    fn status_bar(&self, colors: &Palette, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let tab = self.panes.active()?;
        let texts = self.texts(cx);
        let italian = cx.global::<crate::Environment>().settings.language == "it";
        let state = if self.saving > 0 {
            "statusBar.saving"
        } else if tab.unsaved {
            "statusBar.unsaved"
        } else {
            "statusBar.saved"
        };
        let counts = self.status.counts.map(|counts| {
            let minutes = lettera_lang::count::reading_minutes(counts.words);
            [
                format!("{} {}", number(counts.words, italian), texts.get("common.words")),
                format!("{} {}", number(counts.characters, italian), texts.get("common.chars")),
                format!("{minutes} {}", texts.get("status.minRead")),
            ]
        });
        let place = format!(
            "{} {} · {} {}",
            texts.get("statusBar.ln"), self.status.line, texts.get("statusBar.col"), self.status.column
        );
        let code = tab.content.is_plain().then(|| {
            let language = tab.path.as_deref().and_then(Language::of).map(Language::label);
            let language = language.map_or_else(|| texts.get("code.language.plain"), SharedString::from);
            div().flex().gap_4().child(language).children(tab.content.old_encoding())
        });
        Some(
            div()
                .id("status")
                .role(Role::Status)
                .aria_label(texts.get("statusBar.label"))
                .flex()
                .flex_none()
                .items_center()
                .gap_4()
                .h(px(28.))
                .px_3()
                .text_size(px(12.))
                .bg(color(colors.sidebar))
                .text_color(color(colors.muted_foreground))
                .border_t_1()
                .border_color(color(colors.border))
                .children(code)
                .children(counts.into_iter().flatten())
                .child(div().flex_1())
                .child(place)
                .when(tab.path.is_some() || tab.unsaved, |bar| bar.child(texts.get(state))),
        )
    }

    fn notices(&self, colors: &Palette, cx: &mut Context<Self>) -> impl IntoElement {
        let close = self.texts(cx).get("common.close");
        let notices: Vec<_> = self.notices.iter().enumerate().map(|(ix, notice)| {
            let (key, other) = (notice.key.clone(), notice.key.clone());
            let button_ = notice.button.clone().map(|(label, remedy)| {
                button(("remedy", ix), label.clone(), colors).text_color(color(colors.primary)).child(label).on_click(
                    cx.listener(move |this, _, window, cx| this.remedy(&key, &remedy, window, cx)),
                )
            });
            div()
                .id(("notice", ix))
                .role(Role::Alert)
                .aria_label(notice.text.clone())
                .flex()
                .items_center()
                .gap_3()
                .max_w(px(460.))
                .p_3()
                .rounded_lg()
                .shadow_lg()
                .occlude()
                .bg(color(colors.popover))
                .text_color(color(colors.popover_foreground))
                .border_1()
                .border_color(color(colors.border))
                .child(
                    div().flex_1().min_w_0().child(notice.text.clone()).children(notice.detail.clone().map(|detail| {
                        div().text_size(px(12.)).text_color(color(colors.muted_foreground)).child(detail)
                    })),
                )
                .children(button_)
                .child(button(("dismiss", ix), close.clone(), colors).child("×").on_click(
                    cx.listener(move |this, _, _, cx| this.dismiss(&other, cx)),
                ))
        }).collect();
        div().absolute().bottom(px(40.)).right(px(16.)).flex().flex_col().gap_2().children(notices)
    }
}

impl Render for LetteraWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = palette(window, cx);
        let main = match MainView::new(self.panes.active().is_some(), self.restoring, true) {
            MainView::Editor => {
                let split = self.panes.split();
                let mut panes = vec![self.pane(0, &colors, window, cx)];
                if split.is_some() {
                    panes.push(self.pane(1, &colors, window, cx));
                }
                let main = div().relative().flex().flex_1().min_w_0().min_h_0().children(panes);
                let main = if split == Some(Split::Vertical) { main.flex_col() } else { main };
                main.children(self.find.as_ref().map(|(find, _)| find.clone())).into_any_element()
            }
            MainView::Start => div().flex_1().min_w_0().children(self.start_screen(window, cx)).into_any_element(),
            MainView::Nothing => div().flex_1().into_any_element(),
        };
        div()
            .key_context("Lettera")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &New, window, cx| this.new_document(window, cx)))
            .on_action(cx.listener(|this, _: &CommandPalette, window, cx| this.toggle_palette("", window, cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, window, cx| this.toggle_settings(window, cx)))
            .on_action(cx.listener(|this, _: &ShowVersions, window, cx| this.toggle_versions(window, cx)))
            .on_action(|_: &ZoomIn, _, cx| settings_panel::change(cx, |s| s.set_editor_zoom(s.editor_zoom + 0.05)))
            .on_action(|_: &ZoomOut, _, cx| settings_panel::change(cx, |s| s.set_editor_zoom(s.editor_zoom - 0.05)))
            .on_action(|_: &ZoomReset, _, cx| settings_panel::change(cx, |s| s.set_editor_zoom(1.)))
            .on_action(cx.listener(|this, _: &Find, window, cx| this.open_find(false, window, cx)))
            .on_action(cx.listener(|this, _: &Replace, window, cx| this.open_find(true, window, cx)))
            .on_action(|_: &FocusNext, window, cx| window.focus_next(cx))
            .on_action(|_: &FocusPrevious, window, cx| window.focus_prev(cx))
            .on_action(cx.listener(|this, _: &ExportMarkdown, window, cx| this.export(Format::Markdown, window, cx)))
            .on_action(cx.listener(|this, _: &ExportHtml, window, cx| this.export(Format::Html, window, cx)))
            .on_action(cx.listener(|this, _: &CopyAsHtml, _, cx| this.copy_as_html(cx)))
            .on_action(cx.listener(|this, _: &ExportPdf, window, cx| this.export(Format::Pdf, window, cx)))
            .on_action(cx.listener(|this, _: &ExportWord, window, cx| this.export(Format::Word, window, cx)))
            .on_action(cx.listener(|this, _: &ExportOdt, window, cx| this.export(Format::Odt, window, cx)))
            .on_action(cx.listener(|this, _: &RenameTab, window, cx| this.start_rename(window, cx)))
            .on_action(cx.listener(|this, _: &GoToLine, window, cx| this.toggle_palette(":", window, cx)))
            .on_action(cx.listener(|this, _: &Open, window, cx| this.ask_file(window, cx)))
            .on_action(cx.listener(|this, _: &OpenFolder, window, cx| this.ask_folder(window, cx)))
            .on_action(cx.listener(|this, _: &Save, window, cx| this.save_active(window, cx)))
            .on_action(cx.listener(|this, _: &SaveAs, window, cx| {
                if let Some(id) = this.panes.active().map(|tab| tab.id()) {
                    this.save_as(id, window, cx).detach();
                }
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| match this.panes.active().map(|tab| tab.id()) {
                Some(id) => this.close(id, window, cx),
                None => window.remove_window(),
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.step(1, window, cx)))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| this.step(-1, window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &ToggleSplit, window, cx| this.toggle_split(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleOrientation, _, cx| this.toggle_orientation(cx)))
            .on_action(cx.listener(|this, _: &SwapPanes, window, cx| this.swap_panes(window, cx)))
            .on_action(|_: &Minimize, window, _| window.minimize_window())
            .on_action(|_: &Zoom, window, _| window.zoom_window())
            .on_mouse_down(MouseButton::Left, |_, _, _| {})
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .font_family("Inter")
            .text_size(px(13.))
            .bg(color(colors.background))
            .text_color(color(colors.foreground))
            .child(self.title_bar(&colors, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(self.sidebar_open, |body| body.child(self.sidebar(&colors, cx)))
                    .child(main),
            )
            .children(self.status_bar(&colors, cx))
            .child(self.notices(&colors, cx))
            .children(self.versions.as_ref().map(|(versions, _)| versions.clone()))
            .children(self.settings.as_ref().map(|(settings, _)| settings.clone()))
            .children(self.palette.as_ref().map(|(palette, _)| palette.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::number;

    #[test]
    fn thousands_are_separated_as_the_language_wants() {
        assert_eq!(number(999, true), "999");
        assert_eq!(number(1234, true), "1234");
        assert_eq!(number(12345, true), "12.345");
        assert_eq!(number(1234, false), "1,234");
        assert_eq!(number(1_234_567, false), "1,234,567");
    }
}
