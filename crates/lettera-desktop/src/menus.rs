//! The commands of the app, their keys and the menu bar.

use gpui::{App, AsyncApp, Context, KeyBinding, Menu, MenuItem, OsAction, SystemMenuType, Window, actions};
use lettera_editor::actions as editor;

use crate::picture_edit::{InsertFromWeb, InsertPlaceholder};
use crate::settings_panel::{self, Section};
use crate::tables::{Edit, EditTable, InsertTable};
use crate::window::LetteraWindow;
use crate::{Environment, Start, open_window};

actions!(
    lettera,
    [
        New, NewWindow, CheckForUpdates, CommandPalette, CompileProject, CreateProject, OpenSettings, ShowAbout, ShowShortcuts, ShowTemplates, ShowMixer, ShowPomodoro, ToggleSounds, ShowVersions, CopyReport, ShowSnippets, Import, Export, InsertFootnote, ShowNews, ShowWelcome, ShowBackups, ShowFiles, ShowOutline, ShowSearch, ShowStatistics, ZoomIn, ZoomOut, ZoomReset, GoToLine, Find, Replace, Synonyms, EditLink, FocusFormatBar, ContextMenu, InsertFormula, FormulaBlock, Diagram, Open, OpenFolder, Save, SaveAs, CloseTab, RenameTab, FocusNext, FocusPrevious, ExportMarkdown, ExportHtml, CopyAsHtml, ExportPdf, ExportWord, ExportOdt, InsertPictures, Print, NextTab, PreviousTab, ToggleSidebar,
        ToggleSplit, ToggleOrientation, SwapPanes, TogglePreview, ToggleCards, AddCard, MoveCardUp, MoveCardDown, DeleteCard, CopyCard, UndoCards, FollowSource, ToggleTypewriter, ToggleFocus, ToggleDialogue, TogglePage, LeavePage, PageLarger, PageSmaller, PageWider, PageNarrower, Hide, HideOthers, ShowAll, Minimize, Zoom, Quit
    ]
);

/// The keys of the commands: ours, and then those that the user chose.
pub fn bind_keys(cx: &mut App) {
    cx.clear_key_bindings();
    editor::bind_keys(cx);
    crate::palette::bind_keys(cx);
    macro_rules! key {
        ($keys:literal) => {
            if cfg!(target_os = "macos") { concat!("cmd-", $keys) } else { concat!("ctrl-", $keys) }
        };
    }
    cx.bind_keys([
        KeyBinding::new(key!("k"), CommandPalette, None),
        KeyBinding::new(key!("g"), GoToLine, None),
        KeyBinding::new(key!("/"), ShowShortcuts, None),
        KeyBinding::new(key!(","), OpenSettings, None),
        // The plus is above the equals sign on some keyboards, and alone on others.
        KeyBinding::new(key!("="), ZoomIn, None),
        KeyBinding::new(key!("+"), ZoomIn, None),
        KeyBinding::new(key!("shift-="), ZoomIn, None),
        KeyBinding::new(key!("-"), ZoomOut, None),
        KeyBinding::new(key!("0"), ZoomReset, None),
        KeyBinding::new(key!("f"), Find, None),
        KeyBinding::new(key!("shift-f"), ShowSearch, None),
        KeyBinding::new(key!("shift-f"), InsertFootnote, Some("LetteraEditor")),
        KeyBinding::new(key!("shift-t"), Synonyms, None),
        KeyBinding::new(key!("shift-k"), EditLink, None),
        KeyBinding::new(key!("shift-m"), FormulaBlock, None),
        KeyBinding::new("alt-f10", FocusFormatBar, None),
        KeyBinding::new("shift-f10", ContextMenu, None),
        KeyBinding::new(key!("n"), New, None),
        KeyBinding::new(key!("alt-n"), NewWindow, None),
        KeyBinding::new(key!("o"), Open, None),
        KeyBinding::new(key!("shift-o"), OpenFolder, None),
        KeyBinding::new(key!("s"), Save, None),
        KeyBinding::new(key!("p"), Print, None),
        KeyBinding::new(key!("w"), CloseTab, None),
        KeyBinding::new("tab", FocusNext, Some("Lettera")),
        KeyBinding::new("shift-tab", FocusPrevious, Some("Lettera")),
        KeyBinding::new("f2", RenameTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new(key!("\\"), ToggleSidebar, None),
        KeyBinding::new(key!("shift-\\"), ToggleSplit, None),
        KeyBinding::new(key!("alt-\\"), ToggleOrientation, None),
        KeyBinding::new(key!("alt-s"), SwapPanes, None),
        KeyBinding::new(key!("alt-p"), TogglePreview, None),
        KeyBinding::new(key!("alt-t"), ToggleTypewriter, None),
        KeyBinding::new(key!("alt-f"), ToggleFocus, None),
        KeyBinding::new(key!("alt-d"), ToggleDialogue, None),
        KeyBinding::new(key!("alt-enter"), TogglePage, None),
        // Not in the fields of the panel, that are editors too.
        KeyBinding::new(key!("shift-enter"), AddCard, Some("Canvas > LetteraEditor")),
        KeyBinding::new(key!("shift-up"), MoveCardUp, Some("Canvas > LetteraEditor")),
        KeyBinding::new(key!("shift-down"), MoveCardDown, Some("Canvas > LetteraEditor")),
        KeyBinding::new(key!("shift-c"), CopyCard, Some("Cards")),
        KeyBinding::new(key!("shift-c"), CopyCard, Some("Canvas > LetteraEditor")),
        // In today's app it is ⌘⌫, that in every text deletes the line up to the cursor.
        KeyBinding::new(key!("shift-backspace"), DeleteCard, Some("Canvas > LetteraEditor")),
        KeyBinding::new(key!("alt-z"), UndoCards, Some("Cards")),
        KeyBinding::new(key!("shift-backspace"), EditTable(Edit::DeleteRow), Some("LetteraEditor")),
        KeyBinding::new(key!("alt-backspace"), EditTable(Edit::DeleteColumn), Some("LetteraEditor")),
        KeyBinding::new(key!("alt-shift-backspace"), EditTable(Edit::DeleteTable), Some("LetteraEditor")),
        KeyBinding::new("escape", LeavePage, Some("Page")),
        KeyBinding::new(key!("alt-="), PageLarger, Some("Page")),
        KeyBinding::new(key!("alt-+"), PageLarger, Some("Page")),
        KeyBinding::new(key!("alt--"), PageSmaller, Some("Page")),
        KeyBinding::new(key!("alt-shift-="), PageWider, Some("Page")),
        KeyBinding::new(key!("alt-shift-+"), PageWider, Some("Page")),
        KeyBinding::new(key!("alt-shift--"), PageNarrower, Some("Page")),
        KeyBinding::new(key!("q"), Quit, None),
        // In today's app these keys are both "Save as" and "Strikethrough", and it depends on where
        // they arrive first. Every app saves with them: the text is struck with the X.
        KeyBinding::new(key!("shift-s"), SaveAs, None),
        KeyBinding::new(key!("shift-s"), SaveAs, Some("LetteraEditor")),
        KeyBinding::new(key!("shift-x"), editor::Strike, Some("LetteraEditor")),
    ]);
    // On macOS ⌘H hides the app.
    #[cfg(not(target_os = "macos"))]
    cx.bind_keys([KeyBinding::new("ctrl-h", Replace, None)]);
    #[cfg(target_os = "macos")]
    cx.bind_keys([
        KeyBinding::new("cmd-alt-r", Replace, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        KeyBinding::new("cmd-m", Minimize, None),
    ]);
    crate::keys::bind(cx);
}

pub fn install(cx: &mut App) {
    bind_keys(cx);
    // There some keys are the signs of the keyboard.
    #[cfg(target_os = "linux")]
    cx.on_keyboard_layout_change(bind_keys).detach();
    cx.on_action(|_: &NewWindow, cx| open_window(Start::Empty, cx));
    // With a window open it is the window that answers. On macOS the app can have none.
    // The one of the settings leaves it to one with documents.
    cx.on_action(|_: &New, cx| start_in_front(Start::New, cx));
    cx.on_action(|_: &Open, cx| start_in_front(Start::Ask, cx));
    cx.on_action(|_: &ShowNews, cx| in_front(cx, LetteraWindow::show_news).unwrap_or_default());
    cx.on_action(|_: &ShowWelcome, cx| in_front(cx, LetteraWindow::show_welcome).unwrap_or_default());
    cx.on_action(|_: &ShowBackups, cx| settings_panel::open_backups(cx));
    cx.on_action(|_: &OpenSettings, cx| settings_panel::open(None, cx));
    cx.on_action(|_: &ShowAbout, cx| settings_panel::open(Some(Section::About), cx));
    cx.on_action(|_: &ShowShortcuts, cx| in_front(cx, LetteraWindow::show_shortcuts).unwrap_or_default());
    cx.on_action(|_: &ShowSnippets, cx| settings_panel::open(Some(Section::Snippets), cx));
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &CheckForUpdates, cx| crate::update::look(true, cx));
    cx.on_action(quit);
    cx.on_window_closed(|cx, _| {
        // As in the other apps of macOS, closing the last window does not end the app there.
        if crate::front(cx).is_some() {
            return;
        }
        if !cfg!(target_os = "macos") {
            cx.quit();
        } else if let Some(settings) = settings_panel::window(cx) {
            // Alone they would have no documents to change.
            settings.update(cx, |_, window, _| window.remove_window()).ok();
        }
    })
    .detach();
}

/// Does something in the window with documents that is in front, that comes before the others. If there is one.
fn in_front(cx: &mut App, does: impl FnOnce(&mut LetteraWindow, &mut Window, &mut Context<LetteraWindow>)) -> Option<()> {
    crate::front(cx)?
        .update(cx, |this, window, cx| {
            window.activate_window();
            does(this, window, cx);
        })
        .ok()
}

fn start_in_front(start: Start, cx: &mut App) {
    let given = start.clone();
    if in_front(cx, |this, window, cx| this.start(given, window, cx)).is_none() {
        open_window(start, cx);
    }
}

/// The menu bar, in the language of the settings.
pub fn in_the_menu_bar(cx: &mut App) {
    let menus = menus(cx);
    cx.set_menus(menus);
}

/// If the app may end: every window has its say. If one stays, they all do.
pub(crate) async fn may_end(cx: &mut AsyncApp) -> bool {
    let windows: Vec<_> = cx.update(|cx| cx.windows()).iter().filter_map(|w| w.downcast::<LetteraWindow>()).collect();
    for window in &windows {
        let may_close = window.update(cx, |this, window, cx| {
            if this.is_waiting() {
                window.activate_window();
            }
            this.may_close(window, cx)
        });
        if let Ok(may_close) = may_close
            && !may_close.await
        {
            for window in &windows {
                window.update(cx, |this, window, cx| this.stay(window, cx)).ok();
            }
            return false;
        }
    }
    true
}

fn quit(_: &Quit, cx: &mut App) {
    cx.spawn(async move |cx| {
        if may_end(cx).await {
            cx.update(|cx| cx.quit());
        }
    })
    .detach();
}

fn menus(cx: &App) -> Vec<Menu> {
    let texts = &cx.global::<Environment>().texts;
    let t = |key: &str| texts.get(key);
    let separator = MenuItem::separator;
    let mut help = vec![MenuItem::action(t("menu.help.whatsNew"), ShowNews)];
    if crate::update::OFFERED {
        help.push(MenuItem::action(t("about.checkForUpdates"), CheckForUpdates));
    }
    let mut menus = Vec::new();
    let is_mac = cfg!(target_os = "macos");
    if is_mac {
        menus.push(Menu::new("Lettera").items([
            MenuItem::action(t("menu.help.about"), ShowAbout),
            separator(),
            MenuItem::action(t("menu.window.settings"), OpenSettings),
            separator(),
            MenuItem::os_submenu(t("menu.app.services"), SystemMenuType::Services),
            separator(),
            MenuItem::action(t("menu.app.hide"), Hide),
            MenuItem::action(t("menu.app.hideOthers"), HideOthers),
            MenuItem::action(t("menu.app.showAll"), ShowAll),
            separator(),
            MenuItem::action(t("menu.file.quit"), Quit),
        ]));
    } else {
        help.extend([separator(), MenuItem::action(t("menu.help.about"), ShowAbout)]);
    }
    let mut file = vec![
        MenuItem::action(t("menu.file.new"), New),
        MenuItem::action(t("menu.file.open"), Open),
        MenuItem::action(t("menu.file.openFolder"), OpenFolder),
        MenuItem::action(t("menu.file.close"), CloseTab),
        separator(),
        MenuItem::action(t("menu.file.save"), Save),
        MenuItem::action(t("menu.file.saveAs"), SaveAs),
        MenuItem::action(t("versions.title"), ShowVersions),
        separator(),
        MenuItem::action(t("menu.file.import"), Import),
        MenuItem::action(t("menu.file.export"), Export),
        MenuItem::action(t("command.compileProject"), CompileProject),
        separator(),
        MenuItem::action(t("menu.file.print"), Print),
    ];
    let mut window = vec![
        MenuItem::action(t("menu.window.shortcuts"), ShowShortcuts),
        separator(),
        MenuItem::action(t("menu.window.minimize"), Minimize),
        MenuItem::action(t("menu.window.maximize"), Zoom),
    ];
    if !is_mac {
        file.extend([separator(), MenuItem::action(t("menu.file.quit"), Quit)]);
        window.insert(0, MenuItem::action(t("menu.window.settings"), OpenSettings));
    }
    // In the order of today's app; what it has only elsewhere is at the end of each group.
    menus.extend([
        Menu::new(t("menu.file.title")).items(file),
        Menu::new(t("menu.edit.title")).items([
            MenuItem::os_action(t("menu.edit.undo"), editor::Undo, OsAction::Undo),
            MenuItem::os_action(t("menu.edit.redo"), editor::Redo, OsAction::Redo),
            separator(),
            MenuItem::os_action(t("menu.edit.cut"), editor::Cut, OsAction::Cut),
            MenuItem::os_action(t("menu.edit.copy"), editor::Copy, OsAction::Copy),
            MenuItem::os_action(t("menu.edit.paste"), editor::Paste, OsAction::Paste),
            MenuItem::action(t("command.pastePlainText"), editor::PasteText),
            MenuItem::os_action(t("menu.edit.selectAll"), editor::SelectAll, OsAction::SelectAll),
            separator(),
            MenuItem::action(t("menu.edit.find"), Find),
            MenuItem::action(t("menu.edit.replace"), Replace),
            MenuItem::action(t("menu.edit.gotoLine"), GoToLine),
            MenuItem::action(t("keybindings.action.edit.duplicateSelection"), editor::Duplicate),
            separator(),
            MenuItem::action(t("menu.edit.thesaurus"), Synonyms),
        ]),
        Menu::new(t("keybindings.group.format")).items([
            MenuItem::action(t("toolbar.bold"), editor::Bold),
            MenuItem::action(t("toolbar.italic"), editor::Italic),
            MenuItem::action(t("toolbar.underline"), editor::Underline),
            MenuItem::action(t("toolbar.strikethrough"), editor::Strike),
            MenuItem::action(t("toolbar.code"), editor::Code),
            MenuItem::action(t("toolbar.highlight"), editor::Highlight),
            MenuItem::action(t("toolbar.superscript"), editor::Superscript),
            MenuItem::action(t("toolbar.subscript"), editor::Subscript),
            MenuItem::action(t("toolbar.link"), EditLink),
            MenuItem::action(t("toolbar.clearFormatting"), editor::ClearFormatting),
            separator(),
            MenuItem::action(t("toolbar.paragraph"), editor::Paragraph),
            MenuItem::action(t("toolbar.h1"), editor::Heading1),
            MenuItem::action(t("toolbar.h2"), editor::Heading2),
            MenuItem::action(t("toolbar.h3"), editor::Heading3),
            separator(),
            MenuItem::action(t("toolbar.bulletList"), editor::BulletList),
            MenuItem::action(t("toolbar.orderedList"), editor::OrderedList),
            MenuItem::action(t("toolbar.taskList"), editor::TaskList),
            MenuItem::action(t("toolbar.blockquote"), editor::Quote),
            MenuItem::action(t("toolbar.codeBlock"), editor::CodeBlock),
            separator(),
            MenuItem::action(t("toolbar.alignLeft"), editor::AlignLeft),
            MenuItem::action(t("toolbar.alignCenter"), editor::AlignCenter),
            MenuItem::action(t("toolbar.alignRight"), editor::AlignRight),
            MenuItem::action(t("toolbar.alignJustify"), editor::Justify),
        ]),
        Menu::new(t("menu.insert.title")).items([
            MenuItem::action(t("toolbar.table"), InsertTable::default()),
            MenuItem::action(t("toolbar.horizontalRule"), editor::HorizontalRule),
            separator(),
            MenuItem::action(t("toolbar.callout"), editor::Callout),
            MenuItem::action(t("menu.insert.footnote"), InsertFootnote),
            MenuItem::action(t("command.mathInline"), InsertFormula),
            MenuItem::action(t("command.mathBlock"), FormulaBlock),
            MenuItem::action(t("command.mermaidDiagram"), Diagram),
            separator(),
            MenuItem::action(t("command.insertImageFile"), InsertPictures),
            MenuItem::action(t("command.insertImageUrl"), InsertFromWeb),
            MenuItem::action(t("command.insertImagePlaceholder"), InsertPlaceholder),
        ]),
        Menu::new(t("menu.view.title")).items([
            MenuItem::action(t("keybindings.action.view.commandPalette"), CommandPalette),
            MenuItem::action(t("menu.view.toggleSidebar"), ToggleSidebar),
            MenuItem::action(t("menu.view.toggleSplit"), ToggleSplit),
            MenuItem::action(t("keybindings.action.view.splitOrientation"), ToggleOrientation),
            MenuItem::action(t("menu.view.swapPanes"), SwapPanes),
            MenuItem::action(t("menu.view.markdownPreview"), TogglePreview),
            separator(),
            MenuItem::action(t("menu.view.typewriter"), ToggleTypewriter),
            MenuItem::action(t("menu.view.focus"), ToggleFocus),
            MenuItem::action(t("menu.view.distractionFree"), TogglePage),
            MenuItem::action(t("menu.view.dialogueFocus"), ToggleDialogue),
            MenuItem::action(t("cardMode.toggle"), ToggleCards),
            separator(),
            MenuItem::action(t("statusBar.zoomIn"), ZoomIn),
            MenuItem::action(t("statusBar.zoomOut"), ZoomOut),
            MenuItem::action(t("statusBar.zoomReset"), ZoomReset),
        ]),
        Menu::new(t("menu.tools.title")).items([
            MenuItem::action(t("menu.tools.search"), ShowSearch),
            MenuItem::action(t("sidebar.stats"), ShowStatistics),
            separator(),
            MenuItem::action(t("menu.tools.snippets"), ShowSnippets),
            MenuItem::action(t("help.welcome"), ShowWelcome),
            MenuItem::action(t("command.copyCrashReport"), CopyReport),
        ]),
        Menu::new(t("menu.window.title")).items(window),
        Menu::new(t("menu.help.title")).items(help),
    ]);
    menus
}
