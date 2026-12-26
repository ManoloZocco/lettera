//! The command palette: a field, and what it finds among the commands, the open tabs and the files
//! of the last days. `:12` goes to a line.

use gpui::{
    Action, App, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, Pixels, Role, ScrollStrategy,
    SharedString, Task, UniformListScrollHandle, Window, actions, div, prelude::*, px, rgba, uniform_list,
};
use lettera_editor::{EditorEvent, EditorView, actions as editor};
use lettera_theme::Palette as Colors;
use lettera_workspace::panes::{PreviewStatus, TabId};

use crate::shade::{Shade, Shaded as _};
use crate::ui::Spoken as _;
use crate::look::{self, color};
use crate::menus;
use crate::picture_edit::{InsertFromWeb, InsertPlaceholder};
use crate::tables::{EDITS, EditTable, InsertTable, size_in};
use crate::{Environment, Texts};

actions!(lettera_palette, [Dismiss]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", Dismiss, Some("Overlay"))]);
}

/// What the user chose.
pub enum Choice {
    Command(Box<dyn Action>),
    Tab(TabId),
    File(String),
    /// A line of the document, from 1.
    Line(usize),
    Nothing,
}

impl Clone for Choice {
    fn clone(&self) -> Self {
        match self {
            Self::Command(action) => Self::Command(action.boxed_clone()),
            Self::Tab(id) => Self::Tab(*id),
            Self::File(path) => Self::File(path.clone()),
            Self::Line(line) => Self::Line(*line),
            Self::Nothing => Self::Nothing,
        }
    }
}

pub struct Entry {
    pub label: SharedString,
    pub category: SharedString,
    pub keywords: Vec<String>,
    pub shortcut: Option<SharedString>,
    pub choice: Choice,
}

impl Entry {
    fn is_table(&self) -> bool {
        matches!(&self.choice, Choice::Command(action) if action.partial_eq(&InsertTable::default()))
    }
}

/// If the letters are all there, in that order, although far from each other.
fn is_scattered(text: &str, query: &str) -> bool {
    let mut text = text.chars();
    query.chars().all(|wanted| text.any(|c| c == wanted))
}

/// How well an entry answers: 0 has the text in its name, 1 in a keyword, 2 has only its letters.
fn rank(entry: &Entry, query: &str) -> Option<u8> {
    let label = entry.label.to_lowercase();
    let keywords: Vec<String> = entry.keywords.iter().map(|k| k.to_lowercase()).collect();
    let words = query.trim();
    if label.contains(words) {
        Some(0)
    } else if keywords.iter().any(|k| k.contains(words)) {
        Some(1)
    } else {
        let category = entry.category.to_lowercase();
        let scattered = |text: &String| is_scattered(text, query);
        (scattered(&label) || scattered(&category) || keywords.iter().any(scattered)).then_some(2)
    }
}

/// The entries that answer, the best first.
fn found(entries: &[Entry], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let mut found: Vec<(u8, usize)> =
        entries.iter().enumerate().filter_map(|(ix, entry)| Some((rank(entry, &query)?, ix))).collect();
    found.sort();
    found.into_iter().map(|(_, ix)| ix).collect()
}

/// The commands. `rich` is if there is a document to format, and `text` if there is any text.
pub fn commands(rich: bool, (text, split, in_table): (bool, bool, bool),
    preview: PreviewStatus, texts: &Texts, window: &Window, cx: &App) -> Vec<Entry> {
    let os = cx.platform_info().os;
    let mut entries = Vec::new();
    let mut add = |label: &str, category: &str, keywords: &[&str], action: Box<dyn Action>| {
        let context = gpui::KeyContext::parse("LetteraEditor").unwrap_or_default();
        let keys = window.highest_precedence_binding_for_action_in_context(&*action, context);
        entries.push(Entry {
            label: texts.get(label),
            category: texts.get(&format!("command.category.{category}")),
            keywords: keywords.iter().map(|&k| k.to_owned()).collect(),
            shortcut: keys.map(|keys| keys.keystrokes().iter().map(|key| key.display(os).to_string()).collect::<String>().into()),
            choice: Choice::Command(action),
        });
    };
    let turn: &[&str] = &["turn into", "trasforma"];
    if rich {
        add("toolbar.bold", "format", &[], Box::new(editor::Bold));
        add("toolbar.italic", "format", &[], Box::new(editor::Italic));
        add("toolbar.underline", "format", &[], Box::new(editor::Underline));
        add("toolbar.strikethrough", "format", &[], Box::new(editor::Strike));
        add("toolbar.code", "format", &[], Box::new(editor::Code));
        add("toolbar.highlight", "format", &[], Box::new(editor::Highlight));
        add("toolbar.superscript", "format", &[], Box::new(editor::Superscript));
        add("toolbar.subscript", "format", &[], Box::new(editor::Subscript));
        add("toolbar.link", "format", &["link", "url"], Box::new(menus::EditLink));
        add("toolbar.clearFormatting", "format", &[], Box::new(editor::ClearFormatting));
        add("toolbar.h1", "heading", turn, Box::new(editor::Heading1));
        add("toolbar.h2", "heading", turn, Box::new(editor::Heading2));
        add("toolbar.h3", "heading", turn, Box::new(editor::Heading3));
        add("toolbar.paragraph", "block", &["normal", "body", "text", "turn into", "trasforma"], Box::new(editor::Paragraph));
        add("toolbar.bulletList", "block", turn, Box::new(editor::BulletList));
        add("toolbar.orderedList", "block", turn, Box::new(editor::OrderedList));
        add("toolbar.taskList", "block", &["todo", "checkbox", "turn into", "trasforma"], Box::new(editor::TaskList));
        add("toolbar.blockquote", "block", turn, Box::new(editor::Quote));
        add("toolbar.callout", "block", &["note", "info"], Box::new(editor::Callout));
        for kind in editor::CALLOUT_TYPES {
            let words = ["callout", "riquadro", "box", kind];
            add(&format!("command.callout.{kind}"), "block", &words, Box::new(editor::CalloutOfType(kind)));
        }
        add("toolbar.codeBlock", "block", turn, Box::new(editor::CodeBlock));
        let math = ["latex", "math", "formula", "equazione", "equation"];
        add("command.mathInline", "block", &math, Box::new(menus::InsertFormula));
        add("command.mathBlock", "block", &math, Box::new(menus::FormulaBlock));
        let words = ["mermaid", "diagramma", "diagram", "flowchart", "schema"];
        add("command.mermaidDiagram", "block", &words, Box::new(menus::Diagram));
        add("command.insertImageFile", "block", &["picture", "photo", "foto", "figura"], Box::new(menus::InsertPictures));
        add("command.insertImageUrl", "block", &["immagine", "image", "url", "link", "web"], Box::new(InsertFromWeb));
        add("command.insertImagePlaceholder", "block", &["immagine", "image", "segnaposto", "placeholder"], Box::new(InsertPlaceholder));
    }
    if rich {
        add("toolbar.table", "block", &["tabella", "table", "columns", "rows", "grid"], Box::<InsertTable>::default());
        if in_table {
            for (edit, name, _) in EDITS {
                add(name, "block", &["tabella", "table"], Box::new(EditTable(edit)));
            }
        }
        let words = ["sinonimi", "synonyms", "thesaurus", "dizionario", "parola", "word"];
        add("command.thesaurus", "edit", &words, Box::new(menus::Synonyms));
    }
    if rich {
        add("cardMode.toggle", "view", &["schede", "carte", "cards", "slide", "paragrafi", "paragraph"], Box::new(menus::ToggleCards));
    }
    add("command.toggleSidebar", "view", &[], Box::new(menus::ToggleSidebar));
    add("command.toggleTypewriter", "view", &[], Box::new(menus::ToggleTypewriter));
    add("command.toggleFocus", "view", &[], Box::new(menus::ToggleFocus));
    add("command.toggleDistractionFree", "view", &[], Box::new(menus::TogglePage));
    add("command.toggleDialogueFocus", "view", &["dialogo", "dialogue", "quotes", "virgolette"], Box::new(menus::ToggleDialogue));
    if split {
        let words = ["scambia", "swap", "riquadri", "panes", "sinistra", "destra", "anteprima", "preview"];
        add("keybindings.action.view.swapPanes", "view", &words, Box::new(menus::SwapPanes));
    }
    if preview != PreviewStatus::Unavailable {
        let words = ["markdown", "anteprima", "preview", "sorgente", "source"];
        add("keybindings.action.view.markdownPreview", "view", &words, Box::new(menus::TogglePreview));
    }
    if matches!(preview, PreviewStatus::Active { .. }) {
        let words = ["scroll", "scorrimento", "sincronizza", "sync", "anteprima", "preview"];
        add("markdownPreview.scrollSync", "view", &words, Box::new(menus::FollowSource));
    }
    let words = ["ambient", "suoni", "sounds", "mixer", "pioggia", "rain", "play", "pausa", "pause"];
    add("ambient.togglePlayback", "app", &words, Box::new(menus::ToggleSounds));
    add("ambient.openMixer", "app", &words, Box::new(menus::ShowMixer));
    add("pomodoro.title", "app", &[], Box::new(menus::ShowPomodoro));
    add("command.newDocument", "file", &[], Box::new(menus::New));
    add("command.openFile", "file", &["open", "import", "apri", "file"], Box::new(menus::Open));
    add("command.openFolder", "file", &["folder", "directory", "cartella", "progetto"], Box::new(menus::OpenFolder));
    if rich {
        add("command.exportMarkdown", "export", &[], Box::new(menus::ExportMarkdown));
        add("command.exportHTML", "export", &[], Box::new(menus::ExportHtml));
        add("command.copyAsHtml", "edit", &[], Box::new(menus::CopyAsHtml));
        add("command.print", "export", &["stampante", "printer"], Box::new(menus::Print));
        add("command.exportPDF", "export", &[], Box::new(menus::ExportPdf));
        add("command.exportWord", "export", &["docx"], Box::new(menus::ExportWord));
        add("command.exportODT", "export", &["odt"], Box::new(menus::ExportOdt));
    }
    let words = ["compile", "compila", "manuscript", "manoscritto", "binder", "progetto", "project"];
    add("command.compileProject", "file", &words, Box::new(menus::CompileProject));
    let words = ["project", "binder", "progetto", "crea", "create", "manifest", "manoscritto"];
    add("command.createProject", "file", &words, Box::new(menus::CreateProject));
    add("command.openSettings", "app", &["preferences", "preferenze", "impostazioni"], Box::new(menus::OpenSettings));
    add("command.keyboardShortcuts", "app", &[], Box::new(menus::ShowShortcuts));
    add("help.whatsNew", "app", &["novità", "news", "release", "versione", "version"], Box::new(menus::ShowNews));
    if crate::update::OFFERED {
        add("about.checkForUpdates", "app", &["update", "aggiorna", "versione", "version"], Box::new(menus::CheckForUpdates));
    }
    if text {
        add("versions.title", "file", &["history", "cronologia", "backup"], Box::new(menus::ShowVersions));
        add("command.find", "edit", &[], Box::new(menus::Find));
        add("command.findReplace", "edit", &[], Box::new(menus::Replace));
        add("command.goToLine", "edit", &[], Box::new(menus::GoToLine));
        add("command.pastePlainText", "edit", &[], Box::new(editor::PasteText));
    }
    entries
}

/// The look of a field in a dialog.
pub fn field_style(colors: &Colors, size: Pixels, cx: &App) -> lettera_editor::Style {
    lettera_editor::Style {
        font: "Inter".into(),
        size,
        line_height: 1.5,
        measure: Pixels::MAX,
        paragraph_gap: 0.,
        first_indent: 0.,
        top: px(0.),
        bottom: px(0.),
        side: px(0.),
        colors: lettera_editor::Colors { background: gpui::transparent_black(), ..look::style(false, colors, cx).colors },
        ..lettera_editor::Style::default()
    }
}

pub struct CommandPalette {
    field: Entity<EditorView>,
    entries: Vec<Entry>,
    /// How many of them do not depend on what is written.
    own: usize,
    found: Vec<usize>,
    /// Letters are coming: what was found is told when they stop.
    typing: Option<Task<()>>,
    selected: usize,
    query: String,
    scroll: UniformListScrollHandle,
}

impl EventEmitter<Choice> for CommandPalette {}

impl Focusable for CommandPalette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl CommandPalette {
    /// `None` only if the text of the field cannot be a text.
    pub fn new(entries: Vec<Entry>, query: &str, window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
        let texts = &cx.global::<Environment>().texts;
        let (title, placeholder) = (texts.get("command.title"), texts.get("command.placeholder"));
        let style = field_style(&look::palette(window, cx), px(14.), cx);
        let doc = lettera_doc::plain::document(query).ok()?;
        let view = cx.new(|cx| {
            let mut view = EditorView::field(doc, title, placeholder, style, window, cx);
            // The colon of "Go to line" stays.
            view.go_to_end(window, cx);
            view
        });
        Some(cx.new(|cx| {
            cx.subscribe_in(&view, window, |this: &mut Self, view, event, _, cx| match event {
                EditorEvent::Changed => {
                    let query = view.read(cx).text();
                    this.search(query, cx);
                }
                EditorEvent::Submitted => this.choose(this.selected, cx),
                _ => {}
            })
            .detach();
            let mut this = Self {
                field: view,
                own: entries.len(),
                entries,
                found: Vec::new(),
                typing: None,
                selected: 0,
                query: String::new(),
                scroll: UniformListScrollHandle::new(),
            };
            this.search(query.to_owned(), cx);
            this
        }))
    }

    fn search(&mut self, query: String, cx: &mut Context<Self>) {
        self.entries.truncate(self.own);
        let table = self.entries.iter().position(|entry| entry.is_table());
        self.found = if query.starts_with(':') {
            Vec::new()
        } else if let (Some(size), Some(table)) = (size_in(&query), table) {
            let label = cx.global::<Environment>().texts.with("command.table.size", "rows", &size.rows.to_string());
            let label = label.replace("{{cols}}", &size.columns.to_string()).into();
            let category = self.entries[table].category.clone();
            self.entries.push(Entry { label, category, keywords: Vec::new(), shortcut: None, choice: Choice::Command(Box::new(size)) });
            vec![self.own]
        } else {
            found(&self.entries, &query)
        };
        (self.selected, self.query) = (0, query);
        self.typing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::ui::AFTER_THE_LETTER).await;
            this.update(cx, |this, cx| {
                this.typing = None;
                cx.notify();
            })
            .ok();
        }));
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    #[cfg(test)]
    pub fn labels(&self) -> Vec<String> {
        self.found.iter().map(|ix| self.entries[*ix].label.to_string()).collect()
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(line) = self.query.strip_prefix(':') {
            // What is not a line leaves everything as it is.
            if let Some(line) = line.trim().parse().ok().filter(|line| *line > 0) {
                cx.emit(Choice::Line(line));
            }
        } else if let Some(ix) = self.found.get(at) {
            cx.emit(self.entries[*ix].choice.clone());
        }
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        self.typing = None;
        let last = self.found.len().saturating_sub(1);
        self.selected = if down { (self.selected + 1).min(last) } else { self.selected.saturating_sub(1) };
        self.scroll.scroll_to_item(self.selected, ScrollStrategy::Nearest);
        cx.notify();
    }

    fn row(&self, at: usize, colors: &Colors, cx: &Context<Self>) -> impl IntoElement + use<> {
        let entry = &self.entries[self.found[at]];
        let selected = at == self.selected;
        div()
            .id(("entry", at))
            .role(Role::ListBoxOption)
            .aria_label(entry.label.clone())
            .aria_selected(selected)
            .flex()
            .items_center()
            .gap_3()
            .h(px(32.))
            .px_4()
            .w_full()
            .cursor_pointer()
            .text_size(px(12.))
            .text_color(color(if selected { colors.primary } else { colors.muted_foreground }))
            .when(selected, |row| row.bg(color(colors.primary.with_alpha(0.1))))
            .child(div().flex_1().truncate().child(entry.label.clone()))
            .child(div().text_color(color(colors.muted_foreground)).child(entry.category.clone()))
            .children(entry.shortcut.clone().map(|keys| {
                div().px_1p5().rounded_sm().border_1().border_color(color(colors.border)).child(keys)
            }))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.selected != at {
                    this.selected = at;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.choose(at, cx)))
    }
}

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let texts = &cx.global::<Environment>().texts;
        let (title, empty, line) = (texts.get("command.title"), texts.get("command.empty"), texts.get("command.goToLine"));
        let count = self.found.len();
        let line = self.query.strip_prefix(':').map(|wanted| SharedString::from(format!("{line} {wanted}")));
        let message = line.or((count == 0).then_some(empty));
        let results = texts.with("command.resultsCount", "count", &count.to_string());
        // The keys stay in the field: which one is chosen is told from here.
        let chosen = self.found.get(self.selected).map(|ix| self.entries[*ix].label.clone());
        let status = message.clone().unwrap_or_else(|| match chosen {
            _ if self.typing.is_some() => SharedString::default(),
            Some(chosen) if self.selected == 0 => format!("{results}. {chosen}").into(),
            Some(chosen) => chosen,
            None => results,
        });
        let list = match message {
            Some(message) => div().py_6().flex().justify_center().text_size(px(12.)).child(message).into_any_element(),
            None => uniform_list(
                "entries",
                count,
                cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                    range.map(|at| this.row(at, &colors, cx)).collect::<Vec<_>>()
                }),
            )
            .track_scroll(&self.scroll)
            .h(px(32. * count.min(8) as f32))
            .into_any_element(),
        };
        div()
            .key_context("Overlay")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Choice::Nothing)))
            .on_action(cx.listener(|this, _: &editor::Up, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &editor::Down, _, cx| this.step(true, cx)))
            .absolute()
            .inset_0()
            .occlude()
            .bg(rgba(0x00000033))
            .flex()
            .justify_center()
            .items_start()
            .pt(gpui::relative(0.2))
            .on_mouse_down(gpui::MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Choice::Nothing)))
            .child(
                div()
                    .id("palette")
                    .role(Role::Dialog)
                    .aria_label(title.clone())
                    .occlude()
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .w(px(440.))
                    .overflow_hidden()
                    .rounded_2xl()
                    .shade(Shade::Larger)
                    .bg(color(colors.background))
                    .border_1()
                    .border_color(color(colors.border))
                    .child(
                        div()
                            .px_4()
                            .py_3()
                            .border_b_1()
                            .border_color(color(colors.border))
                            .child(div().h(px(21.)).w_full().child(self.field.clone())),
                    )
                    .child(div().id("found").role(Role::Status).spoken().aria_label(status).absolute().size_0())
                    .child(div().id("options").role(Role::ListBox).aria_label(title).py_1().child(list)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(label: &str, category: &str, keywords: &[&str]) -> Entry {
        Entry {
            label: label.to_owned().into(),
            category: category.to_owned().into(),
            keywords: keywords.iter().map(|&k| k.to_owned()).collect(),
            shortcut: None,
            choice: Choice::Nothing,
        }
    }

    #[test]
    fn who_has_the_text_as_it_was_typed_comes_first() {
        let entries = [
            entry("Attiva/disattiva modalità concentrazione", "Vista", &[]),
            entry("Dizionario", "Modifica", &["sinonimi"]),
            entry("Sinonimi (Thesaurus)", "Modifica", &[]),
            entry("Grassetto", "Formato", &[]),
        ];
        assert_eq!(found(&entries, "Sinon"), [2, 1, 0]);
        assert_eq!(found(&entries, "mod"), [0, 1, 2]);
        assert_eq!(found(&entries, "frmt"), [3]);
        assert_eq!(found(&entries, ""), [0, 1, 2, 3]);
        assert!(found(&entries, "zzz").is_empty());
    }
}
