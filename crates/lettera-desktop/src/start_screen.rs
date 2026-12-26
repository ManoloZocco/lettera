//! What is in a window with no documents: what to do, and the files of the last times.

use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, FontWeight, Role, SharedString, Stateful,
    Subscription, Window, div, prelude::*, px,
};
use lettera_config::settings::RecentFile;
use lettera_editor::{EditorEvent, EditorView};
use lettera_theme::Palette;
use lettera_workspace::paths::{extension, file_name, title_of};

use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::palette::field_style;
use crate::ui::{button, plain};
use crate::settings_panel::{change, choose_folder};
use crate::{Environment, menus, recent};

/// The user chose a file.
pub struct Chosen(pub String);

pub struct StartScreen {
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
        let style = field_style(&look::palette(window, cx), px(12.), cx);
        self.query.update(cx, |query, cx| query.set_style(style, cx));
        cx.notify();
    }

    pub fn new(window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let doc = lettera_doc::plain::document("").ok()?;
        let style = field_style(&look::palette(window, cx), px(12.), cx);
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
            Self { query, wanted: String::new(), focus: cx.focus_handle(), _events: events }
        }))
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
        let label = format!("{}, {folder}, {ago}", name(file));
        let kind = extension(&file.path);
        div().id(("item", ix)).role(Role::ListItem).child(
            button(("recent", ix), label.into(), colors)
                .debug_selector(|| format!("recent-{ix}"))
                .w_full()
                .gap_3()
                .px_3()
                .py_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name(file).to_owned()))
                        .child(div().truncate().text_size(px(12.)).text_color(quiet).child(folder)),
                )
                .when(!kind.is_empty(), |row| {
                    row.child(div().text_size(px(11.)).text_color(quiet).child(format!(".{}", kind.to_uppercase())))
                })
                .child(div().w(px(100.)).flex().justify_end().text_size(px(12.)).text_color(quiet).child(ago))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(path.clone())))),
        )
    }

    fn files(&self, colors: &Palette, cx: &Context<Self>) -> AnyElement {
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let (now, found) = (recent::now(), self.found(cx));
        let rows: Vec<_> = found.iter().enumerate().map(|(ix, file)| self.file(ix, file, now, colors, cx)).collect();
        let status = match (self.wanted.is_empty(), found.len()) {
            (true, _) => SharedString::default(),
            (false, 0) => texts.get("start.noResults"),
            (false, count) => texts.with("start.resultsCount", "count", &count.to_string()),
        };
        let empty = found.is_empty().then(|| {
            div().py_4().flex().justify_center().text_color(color(colors.muted_foreground)).child(texts.get("start.noResults"))
        });
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(heading("recent-title", texts.get("start.recent"), colors))
                    .child(
                        div()
                            .id("recent-search")
                            .role(Role::Search)
                            .w(px(200.))
                            .h(px(28.))
                            .px_2()
                            .py(px(5.))
                            .rounded_sm()
                            .border_1()
                            .border_color(color(colors.border))
                            .child(self.query.clone()),
                    ),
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
            .into_any_element()
    }

    /// Who has no vault is told that there can be one, until they say no.
    fn vault(&self, colors: &Palette, cx: &App) -> Option<impl IntoElement + use<>> {
        let Environment { settings, texts, .. } = cx.global::<Environment>();
        if !settings.vault_folder.is_empty() || settings.sync_prompt_dismissed {
            return None;
        }
        let (choose, no) = (texts.get("start.vaultPrompt"), texts.get("start.vaultPromptDismiss"));
        let row = div().flex().justify_center().gap_1().text_size(px(12.)).text_color(color(colors.muted_foreground));
        Some(
            row.child(
                button("start-vault", choose.clone(), colors)
                    .debug_selector(|| "start-vault".into())
                    .child(choose)
                    .on_click(|_, _, cx| choose_folder(|settings, path| settings.vault_folder = path, cx)),
            )
            .child(
                button("start-no-vault", no.clone(), colors)
                    .debug_selector(|| "start-no-vault".into())
                    .child(no)
                    .on_click(|_, _, cx| change(cx, |settings| settings.sync_prompt_dismissed = true)),
            ),
        )
    }

    /// The last file, and those that the user pinned.
    fn first_files(&self, colors: &Palette, cx: &Context<Self>) -> impl IntoElement + use<> {
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let last = environment.settings.recent_files.first().map(|file| {
            let (path, label) = (file.path.clone(), texts.get("start.continueWhereLeftOff"));
            let ago = recent::ago(file, recent::now(), texts);
            button("continue", format!("{label}: {}", name(file)).into(), colors)
                .w_full()
                .justify_start()
                .gap_3()
                .px_4()
                .py_3()
                .border_1()
                .border_color(color(colors.border))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(div().text_size(px(11.)).text_color(color(colors.muted_foreground)).child(label))
                        .child(div().truncate().font_weight(FontWeight::MEDIUM).child(name(file).to_owned())),
                )
                .child(div().text_size(px(12.)).text_color(color(colors.muted_foreground)).child(ago))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(path.clone()))))
        });
        let pinned: Vec<_> = environment.settings.pinned_files.iter().enumerate().map(|(ix, path)| {
            let (name, path) = (SharedString::from(title_of(path).to_owned()), path.clone());
            button(("pinned", ix), name.clone(), colors)
                .max_w(px(200.))
                .border_1()
                .border_color(color(colors.border))
                .child(div().truncate().child(name))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Chosen(path.clone()))))
        }).collect();
        div().flex().flex_col().gap_4().children(last).when(!pinned.is_empty(), |files| {
            files.child(heading("pinned-title", texts.get("start.pinned"), colors)).child(div().flex().flex_wrap().gap_2().children(pinned))
        })
    }
}

fn heading(id: &'static str, text: SharedString, colors: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .role(Role::Heading)
        .aria_level(2)
        .aria_label(text.clone())
        .text_color(color(colors.muted_foreground))
        .child(text)
}

impl Render for StartScreen {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let environment = cx.global::<Environment>();
        let texts = &environment.texts;
        let action = |id: &'static str, key: &str, action: Box<dyn gpui::Action>| {
            let (name, about) = (texts.get(key), texts.get(&format!("{key}Desc")));
            button(id, name.clone(), &colors)
                .aria_description(about.clone())
                .flex_1()
                .flex_col()
                .items_start()
                .gap_1()
                .p_4()
                .border_1()
                .border_color(color(colors.border))
                .child(div().font_weight(FontWeight::MEDIUM).child(name))
                .child(div().text_size(px(12.)).text_color(color(colors.muted_foreground)).child(about))
                .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
        };
        div().id("start").track_focus(&self.focus).size_full().overflow_y_scroll().child(
            div()
                .max_w(px(672.))
                .mx_auto()
                .px_6()
                .pt(px(64.))
                .pb(px(48.))
                .flex()
                .flex_col()
                .gap_8()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_3()
                        .child(
                            div()
                                .id("name")
                                .role(Role::Heading)
                                .aria_level(1)
                                .aria_label("Lettera")
                                .font_family("Literata")
                                .text_size(px(48.))
                                .line_height(px(58.))
                                .child("Lettera"),
                        )
                        .child(plain(texts.get("start.subtitle")).text_color(color(colors.muted_foreground))),
                )
                .child(
                    div()
                        .flex()
                        .gap_4()
                        .child(action("start-new", "start.newDocument", Box::new(menus::New)))
                        .child(action("start-open", "start.openFile", Box::new(menus::Open)))
                        .child(action("start-folder", "start.openFolder", Box::new(menus::OpenFolder))),
                )
                .child(self.first_files(&colors, cx))
                .when(!environment.settings.recent_files.is_empty(), |page| page.child(self.files(&colors, cx)))
                .children(self.vault(&colors, cx)),
        )
    }
}
