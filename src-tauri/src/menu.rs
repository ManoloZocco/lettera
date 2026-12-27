//! Native menu bar for Lettera.
//!
//! Builds a Tauri v2 native menu (Lettera / File / Edit / Format / Insert /
//! View / Tools / Window / Help) and forwards custom menu items to the
//! frontend via the `menu://command` event.
//!
//! Predefined items (Cut/Copy/Paste/Minimize/Maximize/…) are wired directly
//! to the OS and are NOT forwarded to the frontend. Quit is not one of them:
//! the one of the OS ends the app at once, with what is not saved.
//!
//! Menu labels are intentionally hard-coded in English: Tauri v2 menu labels
//! are static Rust strings, and runtime re-translation when the i18n language
//! changes would require tearing down and rebuilding the entire menu. The
//! `menu.*` i18n keys in `src/locales/{en,it}.json` are provided so an
//! in-app visual mirror of the menu can be localized if ever needed.

use crate::commands::menu::MenuEnabledUpdate;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{
    menu::{
        Menu, MenuBuilder, MenuEvent, MenuItemBuilder, MenuItemKind, PredefinedMenuItem,
        SubmenuBuilder,
    },
    AppHandle, Emitter, Runtime,
};

const QUIT: &str = "app.quit";

/// If there is a page that asks about what is not saved (useCloseGuard) before
/// it quits. Without one, while it loads or once it is gone, Quit ends the app.
static IS_QUIT_GUARDED: AtomicBool = AtomicBool::new(false);

pub fn set_quit_guarded(is_guarded: bool) {
    IS_QUIT_GUARDED.store(is_guarded, Ordering::SeqCst);
}

fn ends_at_once(id: &str) -> bool {
    id == QUIT && !IS_QUIT_GUARDED.load(Ordering::SeqCst)
}

#[derive(Clone, Serialize)]
pub struct MenuCommandPayload {
    pub id: String,
}

pub fn apply_enabled_updates<R: Runtime>(
    app: &AppHandle<R>,
    updates: &[MenuEnabledUpdate],
) -> tauri::Result<()> {
    let Some(menu) = app.menu() else {
        return Ok(());
    };

    for update in updates {
        set_menu_item_enabled(&menu, &update.id, update.enabled)?;
    }

    Ok(())
}

fn set_menu_item_enabled<R: Runtime>(
    menu: &Menu<R>,
    id: &str,
    enabled: bool,
) -> tauri::Result<()> {
    for item in menu.items()? {
        if let Some(submenu) = item.as_submenu() {
            if let Some(child) = submenu.get(id) {
                return set_item_enabled(&child, enabled);
            }
        } else if item.id() == id {
            return set_item_enabled(&item, enabled);
        }
    }

    Ok(())
}

fn set_item_enabled<R: Runtime>(item: &MenuItemKind<R>, enabled: bool) -> tauri::Result<()> {
    match item {
        MenuItemKind::MenuItem(item) => item.set_enabled(enabled),
        MenuItemKind::Check(item) => item.set_enabled(enabled),
        MenuItemKind::Icon(item) => item.set_enabled(enabled),
        MenuItemKind::Submenu(_) | MenuItemKind::Predefined(_) => Ok(()),
    }
}

/// Builds the native menu bar.
pub fn build_menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    // ── Lettera (macOS app menu) ───────────────────────────────────────
    #[cfg(target_os = "macos")]
    let app_menu = SubmenuBuilder::new(app, "Lettera")
        .item(&PredefinedMenuItem::about(app, Some("About Lettera"), None)?)
        .separator()
        .item(
            &MenuItemBuilder::with_id("window.settings", "Settings…")
                .accelerator("CmdOrCtrl+,")
                .build(app)?,
        )
        .item(&PredefinedMenuItem::services(app, None)?)
        .separator()
        .item(&PredefinedMenuItem::hide(app, None)?)
        .item(&PredefinedMenuItem::hide_others(app, None)?)
        .item(&PredefinedMenuItem::show_all(app, None)?)
        .separator()
        .item(
            &MenuItemBuilder::with_id(QUIT, "Quit Lettera")
                .accelerator("Cmd+Q")
                .build(app)?,
        )
        .build()?;

    // ── File ────────────────────────────────────────────────────────────
    #[cfg_attr(target_os = "macos", allow(unused_mut))]
    let mut file = SubmenuBuilder::new(app, "File")
        .item(
            &MenuItemBuilder::with_id("file.new", "New")
                .accelerator("CmdOrCtrl+N")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.open", "Open…")
                .accelerator("CmdOrCtrl+O")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.open-folder", "Open Folder…")
                .accelerator("CmdOrCtrl+Shift+O")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.close-tab", "Close Tab")
                .accelerator("CmdOrCtrl+W")
                .build(app)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("file.save", "Save")
                .accelerator("CmdOrCtrl+S")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("file.save-as", "Save As…")
                .accelerator("CmdOrCtrl+Shift+S")
                .build(app)?,
        )
        .separator()
        .item(&MenuItemBuilder::with_id("file.import", "Import…").build(app)?)
        .item(&MenuItemBuilder::with_id("file.export", "Export…").build(app)?)
        .item(&MenuItemBuilder::with_id("file.compile", "Compile Project…").build(app)?)
        .separator()
        .item(
            &MenuItemBuilder::with_id("file.print", "Print…")
                .accelerator("CmdOrCtrl+P")
                .build(app)?,
        );

    // On macOS, Quit lives in the application menu and should not appear in File.
    #[cfg(not(target_os = "macos"))]
    {
        file = file
            .separator()
            .item(&MenuItemBuilder::with_id(QUIT, "Quit").build(app)?);
    }

    let file = file.build()?;

    // ── Edit ────────────────────────────────────────────────────────────
    let edit = SubmenuBuilder::new(app, "Edit")
        .item(
            &MenuItemBuilder::with_id("edit.undo", "Undo")
                .accelerator("CmdOrCtrl+Z")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.redo", "Redo")
                .accelerator("CmdOrCtrl+Shift+Z")
                .build(app)?,
        )
        .separator()
        .item(&PredefinedMenuItem::cut(app, Some("Cut"))?)
        .item(&PredefinedMenuItem::copy(app, Some("Copy"))?)
        .item(&PredefinedMenuItem::paste(app, Some("Paste"))?)
        .item(
            &MenuItemBuilder::with_id("edit.pastePlainText", "Paste Without Formatting")
                .accelerator("CmdOrCtrl+Shift+V")
                .build(app)?,
        )
        .item(&PredefinedMenuItem::select_all(app, Some("Select All"))?)
        .separator()
        .item(
            &MenuItemBuilder::with_id("edit.find", "Find")
                .accelerator("CmdOrCtrl+F")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.replace", "Replace")
                .accelerator("CmdOrCtrl+H")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.gotoLine", "Go to Line…")
                .accelerator("CmdOrCtrl+G")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("edit.duplicateSelection", "Duplicate Selection")
                .accelerator("CmdOrCtrl+Shift+D")
                .build(app)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("edit.thesaurus", "Synonyms…")
                .accelerator("CmdOrCtrl+Shift+T")
                .build(app)?,
        )
        .build()?;

    // ── Format ──────────────────────────────────────────────────────────
    let format = SubmenuBuilder::new(app, "Format")
        .item(
            &MenuItemBuilder::with_id("format.bold", "Bold")
                .accelerator("CmdOrCtrl+B")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("format.italic", "Italic")
                .accelerator("CmdOrCtrl+I")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("format.underline", "Underline")
                .accelerator("CmdOrCtrl+U")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("format.strikethrough", "Strikethrough")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("format.code", "Inline Code")
                .accelerator("CmdOrCtrl+E")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("format.highlight", "Highlight")
                .accelerator("CmdOrCtrl+Shift+H")
                .build(app)?,
        )
        .separator()
        .item(&MenuItemBuilder::with_id("format.paragraph", "Paragraph").build(app)?)
        .item(
            &MenuItemBuilder::with_id("format.h1", "Heading 1")
                .accelerator("CmdOrCtrl+Alt+1")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("format.h2", "Heading 2")
                .accelerator("CmdOrCtrl+Alt+2")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("format.h3", "Heading 3")
                .accelerator("CmdOrCtrl+Alt+3")
                .build(app)?,
        )
        .separator()
        .item(&MenuItemBuilder::with_id("format.bulletList", "Bullet List").build(app)?)
        .item(&MenuItemBuilder::with_id("format.orderedList", "Ordered List").build(app)?)
        .item(&MenuItemBuilder::with_id("format.blockquote", "Blockquote").build(app)?)
        .item(&MenuItemBuilder::with_id("format.codeBlock", "Code Block").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("format.alignLeft", "Align Left").build(app)?)
        .item(&MenuItemBuilder::with_id("format.alignCenter", "Align Center").build(app)?)
        .item(&MenuItemBuilder::with_id("format.alignRight", "Align Right").build(app)?)
        .item(&MenuItemBuilder::with_id("format.alignJustify", "Justify").build(app)?)
        .build()?;

    // ── Insert ──────────────────────────────────────────────────────────
    let insert = SubmenuBuilder::new(app, "Insert")
        .item(&MenuItemBuilder::with_id("insert.table", "Table…").build(app)?)
        .item(&MenuItemBuilder::with_id("insert.horizontalRule", "Horizontal Rule").build(app)?)
        .separator()
        .item(&MenuItemBuilder::with_id("insert.callout", "Callout").build(app)?)
        .item(&MenuItemBuilder::with_id("insert.footnote", "Footnote").build(app)?)
        .item(&MenuItemBuilder::with_id("insert.mathInline", "Math Inline").build(app)?)
        .item(&MenuItemBuilder::with_id("insert.mathBlock", "Math Block").build(app)?)
        .item(&MenuItemBuilder::with_id("insert.mermaidDiagram", "Mermaid Diagram").build(app)?)
        .build()?;

    // ── View ────────────────────────────────────────────────────────────
    // Zoom accelerators use `CmdOrCtrl+=` (not `CmdOrCtrl+Plus`): on US/EU
    // layouts the physical `=` key emits `+` only with Shift. Tauri v2
    // resolves accelerators against physical keys, so `CmdOrCtrl+=` matches
    // both Cmd+= and Cmd+Shift+= without requiring Shift.
    // NOTE: on Italian keyboards '+' lives on a *different* physical key, so
    // `CmdOrCtrl+=` misses it. A JS keydown handler in App.tsx covers that
    // case by checking event.key === "+" with !shiftKey.
    let view = SubmenuBuilder::new(app, "View")
        .item(
            &MenuItemBuilder::with_id("view.commandPalette", "Command Palette")
                .accelerator("CmdOrCtrl+K")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.toggleSidebar", "Toggle Sidebar")
                .accelerator("CmdOrCtrl+\\")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.toggleSplit", "Toggle Split View")
                .accelerator("CmdOrCtrl+Shift+\\")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.splitOrientation", "Toggle Split Orientation")
                .accelerator("CmdOrCtrl+Alt+\\")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.swapPanes", "Swap Panes")
                .accelerator("CmdOrCtrl+Alt+S")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.markdownPreview", "Markdown Preview")
                .accelerator("CmdOrCtrl+Alt+P")
                .build(app)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("view.typewriter", "Typewriter Mode")
                .accelerator("CmdOrCtrl+Alt+T")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.focus", "Focus Mode")
                .accelerator("CmdOrCtrl+Alt+F")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.distractionFree", "Distraction Free")
                .accelerator("CmdOrCtrl+Alt+Enter")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.dialogueFocus", "Dialogue Focus")
                .accelerator("CmdOrCtrl+Alt+D")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.cardMode", "Card Mode")
                .build(app)?,
        )
        .separator()
        .item(
            &MenuItemBuilder::with_id("view.zoomIn", "Zoom In")
                .accelerator("CmdOrCtrl+=")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.zoomOut", "Zoom Out")
                .accelerator("CmdOrCtrl+-")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("view.zoomReset", "Reset Zoom")
                .accelerator("CmdOrCtrl+0")
                .build(app)?,
        )
        .build()?;

    // ── Tools ───────────────────────────────────────────────────────────
    let tools = SubmenuBuilder::new(app, "Tools")
        .item(
            &MenuItemBuilder::with_id("tools.workspaceSearch", "Workspace Search")
                .build(app)?,
        )
        .item(&MenuItemBuilder::with_id("tools.statistics", "Statistics").build(app)?)
        .separator()
        .item(
            &MenuItemBuilder::with_id("tools.snippets", "Manage Snippets…")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("tools.showWelcome", "Show Welcome Window")
                .build(app)?,
        )
        .item(
            &MenuItemBuilder::with_id("tools.copyCrashReport", "Copy Crash Report")
                .build(app)?,
        )
        .build()?;

    // ── Window ──────────────────────────────────────────────────────────
    #[cfg_attr(target_os = "macos", allow(unused_mut))]
    let mut window = SubmenuBuilder::new(app, "Window");

    #[cfg(not(target_os = "macos"))]
    {
        window = window.item(
            &MenuItemBuilder::with_id("window.settings", "Settings…")
                .accelerator("CmdOrCtrl+,")
                .build(app)?,
        );
    }

    let window = window
        .item(
            &MenuItemBuilder::with_id("window.shortcuts", "Keyboard Shortcuts…")
                .accelerator("CmdOrCtrl+/")
                .build(app)?,
        )
        .separator()
        .item(&PredefinedMenuItem::minimize(app, Some("Minimize"))?)
        .item(&PredefinedMenuItem::maximize(app, Some("Maximize"))?)
        .build()?;

    // ── Help ────────────────────────────────────────────────────────────
    #[cfg_attr(target_os = "macos", allow(unused_mut))]
    let mut help = SubmenuBuilder::new(app, "Help")
        .item(&MenuItemBuilder::with_id("help.whatsNew", "What's New…").build(app)?)
        .item(
            &MenuItemBuilder::with_id("help.checkForUpdates", "Check for Updates…")
                .build(app)?,
        );

    #[cfg(not(target_os = "macos"))]
    {
        help = help
            .separator()
            .item(&MenuItemBuilder::with_id("help.about", "About Lettera").build(app)?);
    }

    let help = help.build()?;

    // ── Assemble ────────────────────────────────────────────────────────
    #[cfg(target_os = "macos")]
    {
        MenuBuilder::new(app)
            .item(&app_menu)
            .item(&file)
            .item(&edit)
            .item(&format)
            .item(&insert)
            .item(&view)
            .item(&tools)
            .item(&window)
            .item(&help)
            .build()
    }

    #[cfg(not(target_os = "macos"))]
    {
        MenuBuilder::new(app)
            .item(&file)
            .item(&edit)
            .item(&format)
            .item(&insert)
            .item(&view)
            .item(&tools)
            .item(&window)
            .item(&help)
            .build()
    }
}

/// Forwards custom menu items to the frontend as `menu://command` events.
///
/// Predefined items (cut/copy/paste/minimize/…) generate menu events
/// with opaque numeric ids that do not contain a dot — we filter those out
/// so the OS can continue to handle them natively.
pub fn on_menu_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    let id = event.id().as_ref();
    if !id.contains('.') {
        return;
    }
    if ends_at_once(id) {
        app.exit(0);
        return;
    }
    if let Err(err) = app.emit(
        "menu://command",
        MenuCommandPayload {
            id: id.to_string(),
        },
    ) {
        log::warn!("Failed to emit menu://command for {id}: {err}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quit_ends_the_app_at_once_only_without_a_page_that_asks() {
        assert!(ends_at_once(QUIT));
        set_quit_guarded(true);
        assert!(!ends_at_once(QUIT));
        set_quit_guarded(false);
        assert!(ends_at_once(QUIT));
        assert!(!ends_at_once("file.save"));
    }
}
