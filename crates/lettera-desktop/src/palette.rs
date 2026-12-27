//! The command palette: a field, and what it finds among the commands, the open tabs and the files
//! of the last days. `:12` goes to a line.

use gpui::{
    Action, AnyElement, App, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, KeyDownEvent, MouseButton,
    Pixels, Point, Role, ScrollHandle, SharedString, Task, Window, actions, div, point, prelude::*, px, rgba,
};
use lettera_editor::{EditorEvent, EditorView, actions as editor};
use lettera_theme::Palette as Colors;
use lettera_workspace::panes::{PreviewStatus, TabId};

use crate::scrollbar::Scrolls as _;
use crate::motion::{Enters as _, Pace};
use crate::shade::{Shade, Shaded as _};
use crate::ui::Spoken as _;
use crate::icons::icon;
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
    pub icon: &'static str,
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

/// The entries that answer, the best first. After a slash the letters have to be together.
fn found(entries: &[Entry], query: &str, slash: bool) -> Vec<usize> {
    let query = query.to_lowercase();
    let near = |entry: &Entry| match rank(entry, &query)? {
        2 if slash && !entry.category.to_lowercase().contains(query.trim()) => None,
        rank => Some(rank),
    };
    let mut found: Vec<(u8, usize)> = entries.iter().enumerate().filter_map(|(ix, entry)| Some((near(entry)?, ix))).collect();
    found.sort();
    found.into_iter().map(|(_, ix)| ix).collect()
}

/// The commands. `rich` is if there is a document to format, and `text` if there is any text.
pub fn commands(rich: bool, (text, split, in_table): (bool, bool, bool),
    preview: PreviewStatus, texts: &Texts, window: &Window) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut add = |icon: &'static str, label: &str, category: &str, keywords: &[&str], action: Box<dyn Action>| {
        let context = gpui::KeyContext::parse("LetteraEditor").unwrap_or_default();
        let keys = window.highest_precedence_binding_for_action_in_context(&*action, context);
        entries.push(Entry {
            icon,
            label: texts.get(label),
            category: texts.get(&format!("command.category.{category}")),
            keywords: keywords.iter().map(|&k| k.to_owned()).collect(),
            shortcut: keys.map(|keys| keys.keystrokes().iter().map(|key| crate::keys::of_stroke(key.inner()).to_string()).collect::<String>().into()),
            choice: Choice::Command(action),
        });
    };
    let turn: &[&str] = &["turn into", "trasforma"];
    let math = ["latex", "math", "formula", "equazione", "equation"];
    if rich {
        add("bold", "toolbar.bold", "format", &[], Box::new(editor::Bold));
        add("italic", "toolbar.italic", "format", &[], Box::new(editor::Italic));
        add("underline", "toolbar.underline", "format", &[], Box::new(editor::Underline));
        add("strikethrough", "toolbar.strikethrough", "format", &[], Box::new(editor::Strike));
        add("code", "toolbar.code", "format", &[], Box::new(editor::Code));
        add("highlighter", "toolbar.highlight", "format", &[], Box::new(editor::Highlight));
        add("heading1", "toolbar.h1", "heading", turn, Box::new(editor::Heading1));
        add("heading2", "toolbar.h2", "heading", turn, Box::new(editor::Heading2));
        add("heading3", "toolbar.h3", "heading", turn, Box::new(editor::Heading3));
        let words = ["normal", "body", "text", "turn into", "trasforma"];
        add("pilcrow", "toolbar.paragraph", "block", &words, Box::new(editor::Paragraph));
        add("list", "toolbar.bulletList", "block", turn, Box::new(editor::BulletList));
        add("list-ordered", "toolbar.orderedList", "block", turn, Box::new(editor::OrderedList));
        add("square-check-big", "toolbar.taskList", "block", &["todo", "checkbox", "turn into", "trasforma"], Box::new(editor::TaskList));
        add("quote", "toolbar.blockquote", "block", turn, Box::new(editor::Quote));
        add("message-square-quote", "toolbar.callout", "block", &["note", "info"], Box::new(editor::Callout));
        for kind in editor::CALLOUT_TYPES {
            let words = ["callout", "riquadro", "box", kind];
            add("message-square-quote", &format!("command.callout.{kind}"), "block", &words, Box::new(editor::CalloutOfType(kind)));
        }
        add("minus", "toolbar.horizontalRule", "block", &[], Box::new(editor::HorizontalRule));
        add("code", "toolbar.codeBlock", "block", turn, Box::new(editor::CodeBlock));
        add("sigma", "command.mathBlock", "block", &math, Box::new(menus::FormulaBlock));
        let words = ["mermaid", "diagramma", "diagram", "flowchart", "schema"];
        add("workflow", "command.mermaidDiagram", "block", &words, Box::new(menus::Diagram));
        add("table2", "toolbar.table", "block", &["tabella", "table", "columns", "rows", "grid"], Box::<InsertTable>::default());
        let words = ["immagine", "image", "picture", "photo", "foto", "figura"];
        add("image", "command.insertImageFile", "block", &words, Box::new(menus::InsertPictures));
        add("link", "command.insertImageUrl", "block", &["immagine", "image", "url", "link", "web"], Box::new(InsertFromWeb));
        add("square", "command.insertImagePlaceholder", "block", &["immagine", "image", "segnaposto", "placeholder"], Box::new(InsertPlaceholder));
    }
    add("align-center", "command.toggleTypewriter", "view", &[], Box::new(menus::ToggleTypewriter));
    add("eye", "command.toggleFocus", "view", &[], Box::new(menus::ToggleFocus));
    add("maximize", "command.toggleDistractionFree", "view", &[], Box::new(menus::TogglePage));
    add("message-square-quote", "command.toggleDialogueFocus", "view", &["dialogo", "dialogue", "quotes", "virgolette"], Box::new(menus::ToggleDialogue));
    add("panel-left", "command.toggleSidebar", "view", &[], Box::new(menus::ToggleSidebar));
    if split {
        let words = ["scambia", "swap", "riquadri", "panes", "sinistra", "destra", "anteprima", "preview"];
        add("arrow-left-right", "keybindings.action.view.swapPanes", "view", &words, Box::new(menus::SwapPanes));
    }
    if preview != PreviewStatus::Unavailable {
        let words = ["markdown", "anteprima", "preview", "sorgente", "source"];
        add("markdown", "keybindings.action.view.markdownPreview", "view", &words, Box::new(menus::TogglePreview));
    }
    if matches!(preview, PreviewStatus::Active { .. }) {
        let words = ["scroll", "scorrimento", "sincronizza", "sync", "anteprima", "preview"];
        add("link2", "markdownPreview.scrollSync", "view", &words, Box::new(menus::FollowSource));
    }
    if rich {
        let words = ["schede", "carte", "cards", "slide", "paragrafi", "paragraph"];
        add("layout-template", "cardMode.toggle", "view", &words, Box::new(menus::ToggleCards));
    }
    add("file-text", "command.newDocument", "file", &[], Box::new(menus::New));
    add("folder-open", "command.openFile", "file", &["open", "import", "apri", "file"], Box::new(menus::Open));
    add("folder-open", "command.openFolder", "file", &["folder", "directory", "cartella", "progetto"], Box::new(menus::OpenFolder));
    let words = ["ambient", "suoni", "sounds", "mixer", "pioggia", "rain", "play", "pausa", "pause"];
    add("audio-lines", "ambient.togglePlayback", "app", &words, Box::new(menus::ToggleSounds));
    add("settings", "command.openSettings", "app", &["preferences", "preferenze", "impostazioni"], Box::new(menus::OpenSettings));
    let words = ["compile", "compila", "manuscript", "manoscritto", "binder", "progetto", "project"];
    add("book-open", "command.compileProject", "file", &words, Box::new(menus::CompileProject));
    let words = ["project", "binder", "progetto", "crea", "create", "manifest", "manoscritto"];
    add("book-open", "command.createProject", "file", &words, Box::new(menus::CreateProject));
    add("keyboard", "command.keyboardShortcuts", "app", &[], Box::new(menus::ShowShortcuts));
    add("sparkles", "help.whatsNew", "app", &["novità", "news", "release", "versione", "version"], Box::new(menus::ShowNews));
    let words = ["welcome", "intro", "benvenuto", "guida", "setup", "tour", "onboarding"];
    add("compass", "help.welcome", "app", &words, Box::new(menus::ShowWelcome));
    add("bug", "command.copyCrashReport", "app", &[], Box::new(menus::CopyReport));
    if text {
        add("hash", "command.goToLine", "edit", &[], Box::new(menus::GoToLine));
    }
    if rich {
        let words = ["sinonimi", "synonyms", "thesaurus", "dizionario", "parola", "word"];
        add("book-a", "command.thesaurus", "edit", &words, Box::new(menus::Synonyms));
    }
    if text {
        add("clipboard", "command.pastePlainText", "edit", &[], Box::new(editor::PasteText));
    }
    if rich {
        add("code", "command.copyAsHtml", "edit", &[], Box::new(menus::CopyAsHtml));
    }
    if text {
        add("search", "command.find", "edit", &[], Box::new(menus::Find));
        add("replace", "command.findReplace", "edit", &[], Box::new(menus::Replace));
    }
    if rich {
        add("download", "command.exportMarkdown", "export", &[], Box::new(menus::ExportMarkdown));
        add("download", "command.exportHTML", "export", &[], Box::new(menus::ExportHtml));
        add("download", "command.exportPDF", "export", &[], Box::new(menus::ExportPdf));
        add("printer", "command.print", "export", &["print", "stampa", "stampante", "printer"], Box::new(menus::Print));
        add("download", "command.exportWord", "export", &["docx"], Box::new(menus::ExportWord));
        add("download", "command.exportODT", "export", &["odt"], Box::new(menus::ExportOdt));
        // Those that the palette of today's app does not have.
        add("superscript", "toolbar.superscript", "format", &[], Box::new(editor::Superscript));
        add("subscript", "toolbar.subscript", "format", &[], Box::new(editor::Subscript));
        add("link", "toolbar.link", "format", &["link", "url"], Box::new(menus::EditLink));
        add("eraser", "toolbar.clearFormatting", "format", &[], Box::new(editor::ClearFormatting));
        add("scroll-text", "menu.insert.footnote", "block", &["note", "footnote"], Box::new(menus::InsertFootnote));
        add("sigma", "command.mathInline", "block", &math, Box::new(menus::InsertFormula));
    }
    if in_table {
        for (edit, name, _) in EDITS {
            add("table2", name, "block", &["tabella", "table"], Box::new(EditTable(edit)));
        }
    }
    add("sliders-horizontal", "ambient.openMixer", "app", &["ambient", "suoni", "sounds", "mixer"], Box::new(menus::ShowMixer));
    add("timer", "pomodoro.title", "app", &[], Box::new(menus::ShowPomodoro));
    if crate::update::OFFERED {
        add("refresh-cw", "about.checkForUpdates", "app", &["update", "aggiorna", "versione", "version"], Box::new(menus::CheckForUpdates));
    }
    if text {
        add("history", "versions.title", "file", &["history", "cronologia", "backup"], Box::new(menus::ShowVersions));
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

/// The most rows, or columns, that the squares of a new table can choose.
const LARGEST: usize = 10;
/// How large the menu of the slash is, and how far from the edges of the window.
const SLASH: (Pixels, Pixels, Pixels) = (px(380.), px(320.), px(16.));

/// The squares that choose how large a new table is.
struct Squares {
    size: InsertTable,
    /// How many there are now: they grow while the mouse goes through them with its button down.
    shown: InsertTable,
    dragging: bool,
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
    scroll: ScrollHandle,
    /// Where the cursor is, if a slash in the text opened this: a menu beside it, and not a dialog.
    slash: Option<Bounds<Pixels>>,
    squares: Squares,
    /// If the squares are there also without a text to look for.
    choosing: bool,
    /// The rows and the columns, for the keyboard.
    numbers: [FocusHandle; 2],
}

impl EventEmitter<Choice> for CommandPalette {}

impl Focusable for CommandPalette {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

/// The keys of a command, as they are on the keyboard.
fn keys(shown: SharedString, colors: &Colors) -> impl IntoElement + use<> {
    div()
        .flex_none()
        .px(px(6.))
        .py(px(2.))
        .rounded_sm()
        .border_1()
        .border_color(color(colors.border))
        .bg(color(colors.foreground.with_alpha(0.05)))
        .font_family("JetBrains Mono")
        .text_size(px(11.))
        .line_height(px(16.5))
        .text_color(color(colors.muted_foreground))
        .child(shown)
}

impl CommandPalette {
    /// `None` only if the text of the field cannot be a text.
    pub fn new(entries: Vec<Entry>, query: &str, slash: Option<Bounds<Pixels>>, window: &mut Window, cx: &mut App) -> Option<Entity<Self>> {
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
                scroll: ScrollHandle::new(),
                slash,
                squares: Squares { size: InsertTable::default(), shown: InsertTable { rows: 3, columns: 3 }, dragging: false },
                choosing: false,
                numbers: [(); 2].map(|()| cx.focus_handle().tab_stop(true)),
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
            let choice = Choice::Command(Box::new(size));
            self.entries.push(Entry { icon: "table2", label, category, keywords: Vec::new(), shortcut: None, choice });
            vec![self.own]
        } else {
            found(&self.entries, &query, self.slash.is_some())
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
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    #[cfg(test)]
    pub fn labels(&self) -> Vec<String> {
        self.found.iter().map(|ix| self.entries[*ix].label.to_string()).collect()
    }

    /// If the squares of a new table are under the list.
    fn has_squares(&self) -> bool {
        let table = self.found.get(self.selected).is_some_and(|ix| self.entries[*ix].is_table());
        table && (self.choosing || !self.query.trim().is_empty())
    }

    fn choose(&mut self, at: usize, cx: &mut Context<Self>) {
        if let Some(line) = self.query.strip_prefix(':') {
            // What is not a line leaves everything as it is.
            if let Some(line) = line.trim().parse().ok().filter(|line| *line > 0) {
                cx.emit(Choice::Line(line));
            }
        } else if let Some(ix) = self.found.get(at).copied() {
            if !self.entries[ix].is_table() {
                return cx.emit(self.entries[ix].choice.clone());
            }
            // After a slash, how large it is comes first.
            if self.slash.is_some() && !(self.choosing && at == self.selected) {
                (self.choosing, self.selected) = (true, at);
                return cx.notify();
            }
            self.make_table(cx);
        }
    }

    fn make_table(&self, cx: &mut Context<Self>) {
        cx.emit(Choice::Command(Box::new(self.squares.size.clone())));
    }

    fn step(&mut self, down: bool, cx: &mut Context<Self>) {
        self.typing = None;
        let last = self.found.len().saturating_sub(1);
        self.selected = if down { (self.selected + 1).min(last) } else { self.selected.saturating_sub(1) };
        self.scroll.scroll_to_item(self.selected);
        cx.notify();
    }

    fn row(&self, at: usize, colors: &Colors, cx: &Context<Self>) -> impl IntoElement + use<> {
        let entry = &self.entries[self.found[at]];
        let selected = at == self.selected;
        let ink = color(if selected { colors.primary } else { colors.muted_foreground });
        // An open tab is told from a file of the last days.
        let is_tab = matches!(entry.choice, Choice::Tab(_));
        div()
            .id(("entry", at))
            .role(Role::ListBoxOption)
            .aria_label(entry.label.clone())
            .aria_selected(selected)
            .flex()
            .flex_none()
            .items_center()
            .gap_3()
            .px_4()
            .py_2()
            .w_full()
            .cursor_pointer()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(ink)
            .when(selected, |row| row.bg(color(colors.primary.with_alpha(0.1))))
            .child(icon(entry.icon, if is_tab { color(colors.primary) } else { ink }))
            .child(div().flex_1().min_w_0().truncate().child(entry.label.clone()))
            .child(
                div()
                    .flex_none()
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .text_color(color(colors.muted_foreground))
                    .child(entry.category.clone()),
            )
            .children(entry.shortcut.clone().map(|shown| keys(shown, colors)))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.selected != at {
                    this.selected = at;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| this.choose(at, cx)))
    }

    /// The mouse is on a square.
    fn on_square(&mut self, rows: usize, columns: usize, pressed: bool, cx: &mut Context<Self>) {
        let squares = &mut self.squares;
        squares.dragging = pressed;
        let size = InsertTable { rows, columns };
        if squares.size == size {
            return;
        }
        if pressed {
            let more = |at: usize, shown: usize| if at == shown { (shown + 1).min(LARGEST) } else { shown };
            squares.shown = InsertTable { rows: more(rows, squares.shown.rows), columns: more(columns, squares.shown.columns) };
        }
        squares.size = size;
        cx.notify();
    }

    fn number_key(&mut self, columns: bool, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let size = &mut self.squares.size;
        let number = if columns { &mut size.columns } else { &mut size.rows };
        let to = match event.keystroke.key.as_str() {
            "up" => *number + 1,
            "down" => *number - 1,
            "enter" => {
                cx.stop_propagation();
                return self.make_table(cx);
            }
            // A one, and then a zero.
            "0" if *number == 1 => LARGEST,
            digit => match digit.parse() {
                Ok(digit) => digit,
                Err(_) => return,
            },
        };
        *number = to.clamp(1, LARGEST);
        cx.stop_propagation();
        cx.notify();
    }

    fn squares(&self, colors: &Colors, window: &Window, cx: &Context<Self>) -> AnyElement {
        let texts = &cx.global::<Environment>().texts;
        let Squares { size, shown, .. } = &self.squares;
        let title = texts.with("command.table.size", "rows", &size.rows.to_string()).replace("{{cols}}", &size.columns.to_string());
        let quiet = color(colors.muted_foreground);
        let numbers = [("command.table.rows", size.rows), ("command.table.cols", size.columns)].into_iter().enumerate();
        let numbers = numbers.map(|(ix, (name, number))| {
            let name = texts.get(name);
            let lit = self.numbers[ix].is_focused(window);
            let field = div()
                .id(("number", ix))
                .track_focus(&self.numbers[ix])
                .role(Role::SpinButton)
                .aria_label(name.clone())
                .aria_numeric_value(number as f64)
                .aria_min_numeric_value(1.)
                .aria_max_numeric_value(LARGEST as f64)
                .w_12()
                .h_6()
                .px_1()
                .flex()
                .items_center()
                .rounded_sm()
                .border_1()
                .border_color(color(if lit { colors.primary } else { colors.control_border }))
                .bg(color(colors.secondary))
                .text_color(color(colors.foreground))
                .child(number.to_string())
                .on_key_down(cx.listener(move |this, event, _, cx| this.number_key(ix == 1, event, cx)));
            div().flex().items_center().gap_1p5().child(name).child(field)
        });
        let rows = (1..=shown.rows).map(|row| {
            div().flex().gap_1().children((1..=shown.columns).map(|column| {
                let inside = row <= size.rows && column <= size.columns;
                let (edge, back) = if inside { (colors.primary, colors.primary.with_alpha(0.35)) } else { (colors.border, colors.background) };
                div()
                    .id(("square", row * 100 + column))
                    .debug_selector(|| format!("square-{row}-{column}"))
                    .size_4()
                    .rounded_sm()
                    .border_1()
                    .border_color(color(edge))
                    .bg(color(back))
                    .on_mouse_move(cx.listener(move |this, event: &gpui::MouseMoveEvent, _, cx| {
                        this.on_square(row, column, event.pressed_button == Some(MouseButton::Left), cx);
                    }))
                    .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| this.on_square(row, column, true, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| {
                        if this.squares.dragging {
                            this.make_table(cx);
                        }
                    }))
            }))
        });
        div()
            .border_t_1()
            .border_color(color(colors.border))
            .px_3()
            .py_2()
            .text_size(px(11.))
            .line_height(px(16.5))
            .text_color(quiet)
            .child(div().mb_2().child(title))
            .child(div().mb_2().flex().items_center().gap_3().children(numbers))
            .child(div().flex().flex_col().gap_1().children(rows))
            .into_any_element()
    }

    /// Where the menu of a slash goes: under the cursor, or above it where there is no room.
    fn place(&self, window: &Window) -> Option<Point<Pixels>> {
        let (width, height, margin) = SLASH;
        let (cursor, room) = (self.slash?, window.viewport_size());
        let below = cursor.bottom() + px(8.);
        let top = if below + height + margin <= room.height { below } else { margin.max(below - height - px(24.)) };
        Some(point(cursor.left().max(margin).min(room.width - width - margin), top))
    }
}

const SPRING: Pace = Pace::Spring(500., 35.);

impl Render for CommandPalette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colors = look::palette(window, cx);
        let texts = &cx.global::<Environment>().texts;
        let (title, empty, line) = (texts.get("command.title"), texts.get("command.empty"), texts.get("command.goToLine"));
        let escape = texts.get("command.esc");
        let count = self.found.len();
        let line = self.query.strip_prefix(':').map(|wanted| SharedString::from(format!("{line} {wanted}")));
        let ink = if line.is_some() { colors.primary } else { colors.muted_foreground };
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
        let list = div().id("options").role(Role::ListBox).aria_label(title.clone()).max_h(px(260.)).py_1().flex().flex_col().overflow_y_scroll();
        let list = match message {
            Some(message) => list.child(
                div().px_4().py_6().flex().justify_center().text_size(px(12.)).line_height(px(16.)).text_color(color(ink)).child(message),
            ),
            None => list.children((0..count).map(|at| self.row(at, &colors, cx))),
        };
        let place = self.place(window);
        let panel = div()
            .id("palette")
            .debug_selector(|| "palette".into())
            .role(Role::Dialog)
            .aria_label(title)
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_2xl()
            .shade(Shade::Largest)
            .bg(color(colors.background))
            .border_1()
            .border_color(color(colors.border))
            .child(
                div()
                    .px_4()
                    .py_3()
                    .flex()
                    .items_center()
                    .gap_2()
                    .border_b_1()
                    .border_color(color(colors.border))
                    .child(icon("search", color(colors.muted_foreground)))
                    .child(
                        // The ring is around the letters, as the system draws it in today's app.
                        div().relative().h(px(21.)).flex_1().min_w_0().child(self.field.clone()).child(
                            div().absolute().inset(px(-2.)).rounded(px(6.)).shadow(crate::ui::ring(&colors)),
                        ),
                    )
                    .child(keys(escape, &colors)),
            )
            .child(div().id("found").role(Role::Status).spoken().aria_label(status).absolute().size_0())
            .child(list.scrolled_by("bar", &self.scroll))
            .children(self.has_squares().then(|| self.squares(&colors, window, cx)));
        div()
            .key_context("Overlay")
            .on_action(cx.listener(|_, _: &Dismiss, _, cx| cx.emit(Choice::Nothing)))
            .on_action(cx.listener(|this, _: &editor::Up, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &editor::Down, _, cx| this.step(true, cx)))
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(Choice::Nothing)))
            .map(|cover| match place {
                Some(place) => cover.child(panel.absolute().left(place.x).top(place.y).w(SLASH.0).enters("leaf", -8., SPRING)),
                None => cover.bg(rgba(0x00000033)).flex().justify_center().items_start().pt(window.viewport_size().height * 0.2).child(panel.w(px(440.)).enters("leaf", -8., SPRING)),
            })
            .enters("veil", 0., Pace::Time(100))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(label: &str, category: &str, keywords: &[&str]) -> Entry {
        Entry {
            icon: "file",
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
        assert_eq!(found(&entries, "Sinon", false), [2, 1, 0]);
        assert_eq!(found(&entries, "mod", false), [0, 1, 2]);
        assert_eq!(found(&entries, "frmt", false), [3]);
        assert_eq!(found(&entries, "", false), [0, 1, 2, 3]);
        assert!(found(&entries, "zzz", false).is_empty());
        assert!(found(&entries, "frmt", true).is_empty());
        assert_eq!((found(&entries, "sinon", true), found(&entries, "format", true)), (vec![2, 1], vec![3]));
    }
}
