//! What is in a window with no documents: what to do, and the files of the last times.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use gpui::{
    Action, Animation, AnimationExt as _, AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Hsla, Role,
    SharedString, Stateful, Subscription, Window, div, ease_out_quint, prelude::*, px,
};
use lettera_config::settings::RecentFile;
use lettera_editor::{EditorEvent, EditorView};
use lettera_theme::Palette;
use lettera_workspace::paths::{extension, file_name, title_of};

use crate::icons::{sized, thin_path};
use crate::look::{self, color};
use crate::palette::field_style;
use crate::prose::prose;
use crate::settings_panel::{change, choose_folder};
use crate::title::Title;
use crate::ui::{LIT, Reads as _, Spoken as _, bare, hint, lit, quiet_button};
use crate::{Environment, keys, manuscript, menus, recent};

/// The user chose a file.
pub struct Chosen(pub String);

pub struct StartScreen {
    title: Entity<Title>,
    /// The folders of recent files that are in a project, with its name.
    projects: HashMap<String, SharedString>,
    query: Entity<EditorView>,
    wanted: String,
    focus: FocusHandle,
    _events: Subscription,
}

impl EventEmitter<Chosen> for StartScreen {}

impl Focusable for StartScreen {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

fn name(file: &RecentFile) -> &str {
    title_of(file.name.as_deref().unwrap_or_else(|| file_name(&file.path)))
}

impl StartScreen {
    /// After a change of the theme.
    pub fn restyle(&mut self, window: &Window, cx: &mut Context<Self>) {
        let style = field_style(&look::palette(window, cx), px(14.), cx);
        self.query.update(cx, |query, cx| query.set_style(style, cx));
        cx.notify();
    }

    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let doc = lettera_doc::plain::document("").ok()?;
        let style = field_style(&look::palette(window, cx), px(14.), cx);
        let texts = &cx.global::<Environment>().texts;
        let (label, placeholder) = (texts.get("start.searchLabel"), texts.get("start.searchPlaceholder"));
        let query = cx.new(|cx| EditorView::field(doc, label, placeholder, style, window, cx));
        Some(cx.new(|cx| {
            let events = cx.subscribe(&query, |this: &mut Self, field, event, cx| match event {
                EditorEvent::Changed => {
                    this.wanted = field.read(cx).text().trim().to_lowercase();
                    cx.notify();
                }
                EditorEvent::Submitted => {
                    let first = this.found(cx).first().map(|file| file.path.clone());
                    if let Some(path) = first.filter(|_| !this.wanted.is_empty()) {
                        cx.emit(Chosen(path));
                    }
                }
                _ => {}
            });
            Self::find_projects(cx);
            Self { title: cx.new(|cx| Title::new(window, cx)), projects: HashMap::new(), query, wanted: String::new(), focus: cx.focus_handle(), _events: events }
        }))
    }

    fn find_projects(cx: &mut Context<Self>) {
        let files = cx.global::<Environment>().settings.recent_files.iter();
        let folders: HashSet<String> = files.filter_map(|file| file.folder_path.clone()).collect();
        let found = cx.background_spawn(async move {
            let project = |folder: String| {
                let project = manuscript::project_of(&folder)?;
                Some((folder, project.file_name()?.to_string_lossy().into_owned().into()))
            };
            folders.into_iter().filter_map(project).collect()
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                this.projects = found;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    #[cfg(test)]
    pub fn title(&self) -> &Entity<Title> {
        &self.title
    }

    #[cfg(test)]
    pub fn query_focus(&self, cx: &App) -> FocusHandle {
        self.query.focus_handle(cx)
    }

    /// The recent files with the text in their name or in their folder.
    pub(crate) fn found(&self, cx: &App) -> Vec<RecentFile> {
        let has = |text: &str| text.to_lowercase().contains(&self.wanted);
        let files = cx.global::<Environment>().settings.recent_files.iter();
        files.filter(|file| has(name(file)) || has(file.folder_path.as_deref().unwrap_or_default())).cloned().collect()
    }

    fn file(&self, ix: usize, file: &RecentFile, now: i64, colors: &Palette, cx: &Context<Self>) -> impl IntoElement + use<> {
        let quiet = color(colors.muted_foreground);
        let ago = recent::ago(file, now, &cx.global::<Environment>().texts);
        let (path, folder) = (file.path.clone(), file.folder_path.clone().unwrap_or_default());
        let project = self.projects.get(&folder).cloned();
        let label = format!("{}, {folder}, {ago}", name(file));
        let (kind, back) = (extension(&file.path), strong(colors, 0.03));
        let small = |text: String| div().text_size(px(11.)).line_height(px(16.5)).text_color(quiet).child(text.to_uppercase());
        let first_line = div()
            .flex()
            .items_center()
            .gap_1p5()
            .text_size(px(14.))
            .line_height(px(20.))
            .font_weight(FontWeight::MEDIUM)
            .children(project.map(|project| small(format!("{project} ›")).flex_none()))
            .child(div().min_w_0().truncate().child(name(file).to_owned()));
        let line = (ix > 0).then(|| div().h(px(1.)).bg(color(colors.border).opacity(0.4)));
        div().id(("item", ix)).role(Role::ListItem).children(line).child(
            bare(("recent", ix), label.into(), colors)
                .debug_selector(|| format!("recent-{ix}"))
                .tab_index(0)
                .mx(px(-8.))
                .gap_4()
                .px_2()
                .py_4()
                .rounded_xl()
                .hover(move |s| s.bg(back))
                .child(sized("file-text", 20., quiet))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(first_line)
                        .child(div().mt_0p5().truncate().text_size(px(12.)).line_height(px(16.)).text_color(quiet).child(folder)),
                )
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap_3()
                        .when(!kind.is_empty(), |row| {
                            row.child(small(format!(".{kind}")).px_1p5().py_0p5().rounded_sm().bg(color(colors.muted).opacity(0.6)))
                        })
                        .child(div().min_w(px(64.)).flex().justify_end().text_size(px(12.)).line_height(px(16.)).text_color(quiet).child(ago)),
                )
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(path.clone())))),
        )
    }

    fn files(&self, window: &Window, colors: &Palette, cx: &Context<Self>) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let (now, found) = (recent::now(), self.found(cx));
        let rows: Vec<_> = found.iter().enumerate().map(|(ix, file)| self.file(ix, file, now, colors, cx)).collect();
        let status = match (self.wanted.is_empty(), found.len()) {
            (true, _) => SharedString::default(),
            (false, 0) => texts.get("start.noResults"),
            (false, count) => texts.with("start.resultsCount", "count", &count.to_string()),
        };
        let quiet = color(colors.muted_foreground);
        let empty = found.is_empty().then(|| {
            div().py_4().flex().justify_center().text_size(px(12.)).text_color(quiet).child(texts.get("start.noResults"))
        });
        let has_keys = self.query.focus_handle(cx).is_focused(window);
        let search = div()
            .id("recent-search")
            .role(Role::Search)
            .w(px(192.))
            .h(px(38.))
            .pl_3()
            .pr_4()
            .flex()
            .items_center()
            .gap_2()
            .rounded_xl()
            .border_1()
            .border_color(if has_keys { color(colors.primary).opacity(0.3) } else { color(colors.control_border) })
            .bg(strong(colors, 0.03))
            .child(sized("search", 16., quiet))
            .child(div().flex_1().min_w_0().h(px(21.)).child(self.query.clone()));
        div()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .mb_6()
                    .child(heading("recent-title", ("clock", 16.), texts.get("start.recent"), colors))
                    .child(search),
            )
            .child(div().id("recent-status").role(Role::Status).spoken().aria_label(status))
            .child(
                div()
                    .id("recent-files")
                    .role(Role::List)
                    .aria_label(texts.get("start.recent"))
                    .flex()
                    .flex_col()
                    .children(rows)
                    .children(empty),
            )
    }

    /// Who has no vault is told that there can be one, until they say no.
    fn vault(&self, colors: &Palette, cx: &App) -> Option<impl IntoElement + use<>> {
        let Environment { settings, texts, .. } = cx.global::<Environment>();
        if !settings.vault_folder.is_empty() || settings.sync_prompt_dismissed {
            return None;
        }
        let (choose, no) = (texts.get("start.vaultPrompt"), texts.get("start.vaultPromptDismiss"));
        let (ink, back) = (color(colors.muted_foreground), strong(colors, 0.05));
        const ROW: &str = "vault";
        Some(
            div()
                .group(ROW)
                .flex()
                .items_center()
                .gap_1()
                .text_size(px(12.))
                .child(
                    quiet_button("start-vault", choose.clone(), colors)
                        .debug_selector(|| "start-vault".into())
                        .gap_2()
                        .child(lit("folder-open", 14., colors))
                        .child(choose)
                        .on_click(|_, _, cx| choose_folder(|settings, path| settings.vault_folder = path, cx)),
                )
                .child(
                    bare("start-no-vault", no.clone(), colors)
                        .debug_selector(|| "start-no-vault".into())
                        .tab_index(0)
                        .rounded_sm()
                        .opacity(0.)
                        .group_hover(ROW, |s| s.opacity(1.))
                        .focus(|s| s.opacity(1.))
                        .hover(move |s| s.bg(back))
                        .tooltip(hint(no))
                        .child(sized("x", 12., ink))
                        .on_click(|_, _, cx| change(cx, |settings| settings.sync_prompt_dismissed = true)),
                ),
        )
    }

    /// The last file.
    fn last_file(&self, colors: &Palette, cx: &Context<Self>) -> Option<Stateful<Div>> {
        let environment = cx.global::<Environment>();
        let (file, texts) = (environment.settings.recent_files.first()?, &environment.texts);
        let (path, label) = (file.path.clone(), texts.get("start.continueWhereLeftOff"));
        let quiet = color(colors.muted_foreground);
        let words = div()
            .flex_1()
            .min_w_0()
            .child(div().text_size(px(11.)).line_height(px(16.5)).text_color(quiet).child(label.to_uppercase()))
            .child(div().mt_0p5().truncate().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(name(file).to_owned()));
        let picture = div()
            .size(px(40.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded_xl()
            .bg(strong(colors, 0.04))
            .child(lit("clock", 18., colors).path(thin_path("clock")));
        Some(
            framed("continue", format!("{label}: {}", name(file)).into(), colors)
                .w_full()
                .mb_6()
                .gap_4()
                .p_5()
                .child(picture)
                .child(words)
                .child(div().flex_none().text_size(px(12.)).text_color(quiet).child(recent::ago(file, recent::now(), texts)))
                .child(div().relative().left_0().group_hover(LIT, |s| s.left(px(2.))).child(lit("arrow-right", 16., colors)))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(path.clone())))),
        )
    }

    /// Those that the user pinned.
    fn pinned(&self, colors: &Palette, cx: &Context<Self>) -> Option<Div> {
        let environment = cx.global::<Environment>();
        let files = &environment.settings.pinned_files;
        if files.is_empty() {
            return None;
        }
        let border = color(colors.border);
        let files = files.iter().enumerate().map(|(ix, path)| {
            let (name, back) = (SharedString::from(title_of(path).to_owned()), strong(colors, 0.05));
            let (path, whole) = (path.clone(), path.clone());
            bare(("pinned", ix), name.clone(), colors)
                .tab_index(0)
                .max_w(px(220.))
                .gap_1p5()
                .px_3()
                .py_1p5()
                .rounded_full()
                .border_1()
                .border_color(border.opacity(0.5))
                .bg(strong(colors, 0.02))
                .hover(move |s| s.bg(back).border_color(border))
                .text_size(px(12.))
                .line_height(px(16.))
                .tooltip(hint(whole))
                .child(sized("pin", 12., color(colors.muted_foreground)))
                .child(div().min_w_0().truncate().child(name))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(path.clone()))))
        });
        let title = heading("pinned-title", ("pin", 14.), environment.texts.get("start.pinned"), colors);
        Some(div().mb_10().child(title.mb_3()).child(div().flex().flex_wrap().gap_2().children(files.collect::<Vec<_>>())))
    }

    /// What one can do, in squares.
    fn actions(&self, window: &Window, colors: &Palette, cx: &App) -> Div {
        let Environment { texts, shortcuts, .. } = cx.global::<Environment>();
        let mac = cfg!(target_os = "macos");
        let new = keys::of("file.new", shortcuts).unwrap_or_default();
        type Square = (&'static str, &'static str, &'static str, SharedString, Box<dyn Action>);
        let all: [Square; 4] = [
            ("start-new", "start.newDocument", "file-plus", new, Box::new(menus::New)),
            ("start-open", "start.import", "download", if mac { "⌘O" } else { "Ctrl+O" }.into(), Box::new(menus::Open)),
            ("start-folder", "start.openFolder", "folder-open", if mac { "⌘⇧O" } else { "Ctrl+Shift+O" }.into(), Box::new(menus::OpenFolder)),
            ("start-template", "start.fromTemplate", "layout-template", SharedString::default(), Box::new(menus::ShowTemplates)),
        ];
        let width = window.viewport_size().width;
        let columns = if width >= px(1024.) { 4 } else if width >= px(640.) { 2 } else { 1 };
        let quiet = color(colors.muted_foreground);
        let squares = all.into_iter().enumerate().map(|(ix, (id, key, picture, shown, action))| {
            let (name, about) = (texts.get(key), texts.get(&format!("{key}Desc")));
            let words = div()
                .w_full()
                .child(div().text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::MEDIUM).child(prose(name.clone())))
                .child(div().mt_0p5().text_size(px(12.)).line_height(px(16.5)).text_color(quiet).child(prose(about.clone())));
            let lit_back = strong(colors, 0.08);
            let square = framed(id, name, colors)
                .aria_description(about)
                .size_full()
                .relative()
                .flex_col()
                .items_start()
                .justify_start()
                .gap_6()
                .p_5()
                .child(lit(picture, 20., colors).path(thin_path(picture)))
                .child(words)
                .when(!shown.is_empty(), |square| {
                    square.child(
                        div()
                            .absolute()
                            .top_5()
                            .right_3()
                            .px(px(10.))
                            .py_1()
                            .rounded_lg()
                            .border_1()
                            .border_color(color(colors.border).opacity(0.4))
                            .bg(strong(colors, 0.05))
                            .group_hover(LIT, move |s| s.bg(lit_back))
                            .font_family("JetBrains Mono")
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(13.))
                            .line_height(px(13.))
                            .text_color(quiet)
                            .child(shown),
                    )
                })
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx));
            arrives(id, 100 + 50 * ix as u64, true, div().child(square))
        });
        div().mb_12().grid().grid_cols(columns).gap_4().children(squares.collect::<Vec<_>>())
    }

    fn foot(&self, colors: &Palette, cx: &App) -> Div {
        let texts = &cx.global::<Environment>().texts;
        let link = |id: &'static str, key: &str, action: Box<dyn Action>| {
            let name = texts.get(key);
            quiet_button(id, name.clone(), colors)
                .debug_selector(|| id.into())
                .text_size(px(14.))
                .line_height(px(20.))
                .child(name)
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        };
        div()
            .flex_none()
            .h(px(61.))
            .px_5()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .border_t_1()
            .border_color(color(colors.border).opacity(0.3))
            .child(div().flex_1().flex().children(self.vault(colors, cx)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap_4()
                    .child(link("start-settings", "start.settings", Box::new(menus::OpenSettings)))
                    .child(link("start-shortcuts", "start.shortcuts", Box::new(menus::ShowShortcuts))),
            )
    }
}

/// The color of the text, that is hardly seen.
fn strong(colors: &Palette, share: f32) -> Hsla {
    color(colors.foreground).opacity(share)
}

/// A large button with a line around it.
fn framed(id: &'static str, label: SharedString, colors: &Palette) -> Stateful<Div> {
    let (border, back) = (color(colors.border), strong(colors, 0.03));
    bare(id, label, colors)
        .debug_selector(|| id.to_owned())
        .group(LIT)
        .tab_index(0)
        .rounded_2xl()
        .border_1()
        .border_color(border.opacity(0.7))
        .hover(move |s| s.border_color(border).bg(back))
}

/// A part that comes a while after the screen is there, from below if it `rises`.
fn arrives(id: &'static str, after: u64, rises: bool, part: Div) -> AnyElement {
    const TIME: f32 = 400.;
    let whole = TIME + after as f32;
    let animation = Animation::new(Duration::from_millis(whole as u64));
    part.with_animation(id, animation, move |part, share| {
        let here = ease_out_quint()(((share * whole - after as f32) / TIME).clamp(0., 1.));
        part.relative().opacity(here).when(rises, |part| part.top(px(10. * (1. - here))))
    })
    .into_any_element()
}

fn heading(id: &'static str, (picture, size): (&'static str, f32), text: SharedString, colors: &Palette) -> Stateful<Div> {
    let quiet = color(colors.muted_foreground);
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(text.clone())
        .flex()
        .items_center()
        .gap_2()
        .text_size(px(14.))
        .line_height(px(20.))
        .text_color(quiet)
        .child(sized(picture, size, quiet))
        .child(text)
}

impl Render for StartScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let environment = cx.global::<Environment>();
        let subtitle = environment.texts.get("start.subtitle");
        let has_files = !environment.settings.recent_files.is_empty();
        let head = div().mb_12().child(self.title.clone()).child(
            div()
                .id("subtitle")
                .reads(subtitle.clone())
                .mt_3()
                .flex()
                .justify_center()
                .text_size(px(16.))
                .line_height(px(24.))
                .text_color(color(colors.muted_foreground))
                .child(subtitle),
        );
        let page = div()
            .max_w(px(672.))
            .mx_auto()
            .px_6()
            .pt(px(64.))
            .pb(px(48.))
            .child(arrives("head", 50, true, head))
            .children(self.last_file(&colors, cx).map(|file| arrives("last", 80, true, div().child(file))))
            .child(self.actions(window, &colors, cx))
            .children(self.pinned(&colors, cx).map(|files| arrives("pinned", 250, false, files)))
            .when(has_files, |page| page.child(arrives("files", 300, false, self.files(window, &colors, cx))));
        div()
            .id("start")
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .child(div().id("start-page").flex_1().min_h_0().overflow_y_scroll().child(page))
            .child(arrives("foot", 500, false, self.foot(&colors, cx)))
    }
}
