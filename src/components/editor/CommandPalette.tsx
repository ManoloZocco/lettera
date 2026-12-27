import { useState, useEffect, useRef, useMemo, useCallback, useId } from "react";
import { useTranslation } from "react-i18next";
import { motion, AnimatePresence } from "@/lib/motion";
import { MarkdownIcon } from "@/components/icons/MarkdownIcon";
import { useAppStore, isCodeTab, type Tab } from "@/stores/app-store";
import { getCodeView, setPendingReveal } from "@/lib/code-view-registry";
import { markdownPreviewStatus, toggleMarkdownPreview } from "@/lib/markdown-preview";
import { displayShortcut } from "@/lib/keybindings";
import { usePlatform } from "@/hooks/usePlatform";
import {
  Bold, Italic, Underline, Strikethrough, Code, Highlighter,
  Heading1, Heading2, Heading3, List, ListOrdered, Quote,
  Settings, AlignCenter, Eye, Maximize, PanelLeft,
  FileText, Search, Replace, Minus, Download, Keyboard, LayoutTemplate, Layers,
  Bug, Printer, Table2, Pilcrow, MessageSquareQuote, FolderOpen, Hash, Clipboard, BookOpen,
  PlayCircle, Sparkles, Compass, CheckSquare, ImageIcon, Link, Square, AudioLines, BookA, Link2, ArrowLeftRight,
  Sigma, Workflow,
} from "lucide-react";
import { turnInto as turnIntoBlock } from "@/lib/turn-into";
import { CALLOUT_TYPES } from "./extensions/Callout";
import { toast } from "sonner";
import type { Editor } from "@tiptap/react";
import { writeClipboardText, writeFile, writeBinaryFile, pickSavePath } from "@/lib/tauri";
import { composeMarkdownFile, htmlToMarkdown } from "@/lib/markdown";
import { positionOfLine } from "@/lib/doc-stats";
import { pastePlainText } from "@/lib/format-actions";
import { liveTabText } from "@/lib/tab-text";
import { askForImage, insertImageWhenReady, pickImageFile } from "./image-insert-actions";
import { exportHtml, exportDocx, exportOdt } from "@/lib/export";
import { printCurrentDocument } from "@/lib/print";
import { openSettingsWindow } from "@/lib/settings-window";
import {
  buildCardDocumentFromHtmlByParagraphs,
  othersOfFrontmatter,
  serializeCardDocument,
  tabWithCards,
} from "@/components/card-mode/useCardDocument";
import { buildCrashReport, formatCrashReportForClipboard } from "@/lib/crash-reporter";
import { tabLabel } from "@/lib/path-utils";

interface Command {
  id: string;
  label: string;
  shortcut?: string;
  icon: React.ReactNode;
  category: string;
  keywords?: string[];
  /** When true, the command cannot run without a mounted editor instance. */
  requiresEditor?: boolean;
  action: (editor: Editor | null, payload?: Record<string, unknown>) => void;
}

type PaletteMode = "dialog" | "slash";

interface SlashAnchor {
  top: number;
  left: number;
}

// Temporarily disabled: keep presenter implementation in codebase, but hide
// user entry points from the command palette.
const CARD_PRESENTATION_ENABLED = false;

/** Module-level command definitions — built once, never reconstructed.
 *
 * Commands flagged `requiresEditor: true` are filtered out when the palette is
 * opened without a mounted TipTap editor (e.g. on the Start Screen), except
 * those flagged `inCode: true` while a code tab is active: its view, which is
 * not a TipTap editor, answers the request. Other
 * commands work globally against the store. */
const COMMANDS_DEF = [
  // Formatting
  { id: "bold", labelKey: "toolbar.bold", shortcut: "Ctrl+B", icon: <Bold size={14} aria-hidden="true" />, categoryKey: "command.category.format", requiresEditor: true, action: (e: Editor) => e.chain().focus().toggleBold().run() },
  { id: "italic", labelKey: "toolbar.italic", shortcut: "Ctrl+I", icon: <Italic size={14} aria-hidden="true" />, categoryKey: "command.category.format", requiresEditor: true, action: (e: Editor) => e.chain().focus().toggleItalic().run() },
  { id: "underline", labelKey: "toolbar.underline", shortcut: "Ctrl+U", icon: <Underline size={14} aria-hidden="true" />, categoryKey: "command.category.format", requiresEditor: true, action: (e: Editor) => e.chain().focus().toggleUnderline().run() },
  { id: "strike", labelKey: "toolbar.strikethrough", shortcut: "Ctrl+Shift+S", icon: <Strikethrough size={14} aria-hidden="true" />, categoryKey: "command.category.format", requiresEditor: true, action: (e: Editor) => e.chain().focus().toggleStrike().run() },
  { id: "code", labelKey: "toolbar.code", shortcut: "Ctrl+E", icon: <Code size={14} aria-hidden="true" />, categoryKey: "command.category.format", requiresEditor: true, action: (e: Editor) => e.chain().focus().toggleCode().run() },
  { id: "highlight", labelKey: "toolbar.highlight", shortcut: "Ctrl+Shift+H", icon: <Highlighter size={14} aria-hidden="true" />, categoryKey: "command.category.format", requiresEditor: true, action: (e: Editor) => e.chain().focus().toggleHighlight().run() },

  // Headings — routed through turnInto so they preserve "convert" semantics
  // (clearNodes + setNode) instead of toggling, matching the bubble toolbar
  // and block handle.
  { id: "h1", labelKey: "toolbar.h1", shortcut: "Ctrl+Alt+1", icon: <Heading1 size={14} aria-hidden="true" />, categoryKey: "command.category.heading", keywords: ["turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "heading", level: 1 }); } },
  { id: "h2", labelKey: "toolbar.h2", shortcut: "Ctrl+Alt+2", icon: <Heading2 size={14} aria-hidden="true" />, categoryKey: "command.category.heading", keywords: ["turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "heading", level: 2 }); } },
  { id: "h3", labelKey: "toolbar.h3", shortcut: "Ctrl+Alt+3", icon: <Heading3 size={14} aria-hidden="true" />, categoryKey: "command.category.heading", keywords: ["turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "heading", level: 3 }); } },

  // Blocks
  { id: "paragraph", labelKey: "toolbar.paragraph", icon: <Pilcrow size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["normal", "body", "text", "turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "paragraph" }); } },
  { id: "bullet-list", labelKey: "toolbar.bulletList", icon: <List size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "bulletList" }); } },
  { id: "ordered-list", labelKey: "toolbar.orderedList", icon: <ListOrdered size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "orderedList" }); } },
  { id: "task-list", labelKey: "toolbar.taskList", icon: <CheckSquare size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["todo", "checkbox", "turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "taskList" }); } },
  { id: "blockquote", labelKey: "toolbar.blockquote", icon: <Quote size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "blockquote" }); } },
  { id: "callout", labelKey: "toolbar.callout", icon: <MessageSquareQuote size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["note", "info"], requiresEditor: true, action: (e: Editor) => e.chain().focus().toggleCallout({ type: "info" }).run() },
  // One per type: on a callout they change its type, elsewhere they create one of that type.
  ...CALLOUT_TYPES.map((type) => ({ id: `callout-${type}`, labelKey: `command.callout.${type}`, icon: <MessageSquareQuote size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["callout", "riquadro", "box", type], requiresEditor: true, action: (e: Editor) => e.chain().focus().setCalloutType(type).run() })),
  { id: "hr", labelKey: "toolbar.horizontalRule", icon: <Minus size={14} aria-hidden="true" />, categoryKey: "command.category.block", requiresEditor: true, action: (e: Editor) => e.chain().focus().setHorizontalRule().run() },
  { id: "code-block", labelKey: "toolbar.codeBlock", icon: <Code size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["turn into", "trasforma"], requiresEditor: true, action: (e: Editor) => { e.commands.focus(); turnIntoBlock(e, { kind: "codeBlock" }); } },
  // The Insert menu's formula and diagram, for where there is no menu bar (the website's demo) and for the keyboard.
  { id: "math-block", labelKey: "command.mathBlock", shortcut: "Ctrl+Shift+M", icon: <Sigma size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["latex", "math", "formula", "equazione", "equation"], requiresEditor: true, action: (e: Editor) => e.chain().focus().setMathBlock().run() },
  { id: "mermaid-diagram", labelKey: "command.mermaidDiagram", icon: <Workflow size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["mermaid", "diagramma", "diagram", "flowchart", "schema"], requiresEditor: true, action: (e: Editor) => e.chain().focus().setMermaidDiagram().run() },
  { id: "insert-table", labelKey: "toolbar.table", icon: <Table2 size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["tabella", "table", "columns", "rows", "grid"], requiresEditor: true, action: (e: Editor, payload?: Record<string, unknown>) => {
    const rowsRaw = payload?.rows;
    const colsRaw = payload?.cols;
    const rows = typeof rowsRaw === "number" ? rowsRaw : 2;
    const cols = typeof colsRaw === "number" ? colsRaw : 2;
    e.chain().focus().insertTable({ rows, cols, withHeaderRow: true }).run();
    requestAnimationFrame(() => {
      const tables = e.view.dom.querySelectorAll("div.tableWrapper table, table.lettera-table");
      const last = tables[tables.length - 1] as HTMLTableElement | undefined;
      const firstCell = last?.querySelector("td,th") as HTMLElement | null;
      if (!firstCell) return;
      const r = firstCell.getBoundingClientRect();
      const pos = e.view.posAtCoords({ left: r.left + 8, top: r.top + r.height / 2 })?.pos;
      if (pos) e.chain().focus().setTextSelection(pos).run();
    });
  } },
  { id: "insert-image-file", labelKey: "command.insertImageFile", icon: <ImageIcon size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["immagine", "image", "foto", "picture", "photo", "file"], requiresEditor: true, action: (e: Editor) => {
    void insertImageWhenReady(e, pickImageFile(e));
  } },
  { id: "insert-image-url", labelKey: "command.insertImageUrl", icon: <Link size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["immagine", "image", "url", "link", "web"], requiresEditor: true, action: (e: Editor) => {
    void insertImageWhenReady(e, askForImage(e, "url"));
  } },
  { id: "insert-image-placeholder", labelKey: "command.insertImagePlaceholder", icon: <Square size={14} aria-hidden="true" />, categoryKey: "command.category.block", keywords: ["immagine", "image", "segnaposto", "placeholder"], requiresEditor: true, action: (e: Editor) => {
    void insertImageWhenReady(e, askForImage(e, "placeholder"));
  } },

  // Writing modes
  { id: "typewriter", labelKey: "command.toggleTypewriter", icon: <AlignCenter size={14} aria-hidden="true" />, categoryKey: "command.category.view", action: () => useAppStore.getState().toggleTypewriterMode() },
  { id: "focus", labelKey: "command.toggleFocus", icon: <Eye size={14} aria-hidden="true" />, categoryKey: "command.category.view", action: () => useAppStore.getState().toggleFocusMode() },
  { id: "distraction-free", labelKey: "command.toggleDistractionFree", icon: <Maximize size={14} aria-hidden="true" />, categoryKey: "command.category.view", action: () => useAppStore.getState().toggleDistractionFree() },
  { id: "dialogue-focus", labelKey: "command.toggleDialogueFocus", icon: <MessageSquareQuote size={14} aria-hidden="true" />, categoryKey: "command.category.view", keywords: ["dialogo", "dialogue", "quotes", "virgolette"], action: () => useAppStore.getState().toggleDialogueFocus() },
  { id: "sidebar", labelKey: "command.toggleSidebar", icon: <PanelLeft size={14} aria-hidden="true" />, categoryKey: "command.category.view", action: () => useAppStore.getState().toggleSidebar() },
  // Listed only in the split view.
  { id: "swap-panes", labelKey: "keybindings.action.view.swapPanes", shortcut: "Ctrl+Alt+S", icon: <ArrowLeftRight size={14} aria-hidden="true" />, categoryKey: "command.category.view", keywords: ["scambia", "swap", "riquadri", "panes", "sinistra", "destra", "anteprima", "preview"], splitOnly: true, action: () => useAppStore.getState().swapPanes() },
  // Listed only when the active tab can enter the Markdown preview; needs no TipTap editor.
  { id: "markdown-preview", labelKey: "keybindings.action.view.markdownPreview", shortcut: "Ctrl+Alt+P", icon: <MarkdownIcon size={14} aria-hidden="true" />, categoryKey: "command.category.view", keywords: ["markdown", "anteprima", "preview", "sorgente", "source"], markdownPreviewOnly: true, action: () => void toggleMarkdownPreview() },
  // Listed only while a Markdown preview pair is active; flips the setting that links the two panes.
  { id: "markdown-preview-scroll-sync", labelKey: "markdownPreview.scrollSync", icon: <Link2 size={14} aria-hidden="true" />, categoryKey: "command.category.view", keywords: ["scroll", "scorrimento", "sincronizza", "sync", "anteprima", "preview"], previewPairOnly: true, action: () => {
    const store = useAppStore.getState();
    store.setMarkdownPreviewScrollSync(!store.settings.markdownPreviewScrollSync);
  } },
  { id: "card-mode", labelKey: "cardMode.toggle", icon: <LayoutTemplate size={14} aria-hidden="true" />, categoryKey: "command.category.view", requiresEditor: true, action: () => {
    const store = useAppStore.getState();
    const tab = store.tabs.find((t) => t.id === store.activeTabId);
    if (!tab) return;
    const content = liveTabText(tab);
    if (!content || content.startsWith("__IMAGE__")) return;
    store.toggleCardMode();
  }},
  ...(CARD_PRESENTATION_ENABLED
    ? [{
        id: "card.presenter",
        labelKey: "cardMode.present",
        icon: <PlayCircle size={14} aria-hidden="true" />,
        categoryKey: "command.category.view",
        keywords: ["presenter", "present", "slideshow", "presentazione", "presenta"],
        action: () => {
          import("i18next").then(({ default: i18n }) => {
            const store = useAppStore.getState();
            const tab = store.tabs.find((t) => t.id === store.activeTabId);
            if (!tab?.isCardMode) {
              toast.message(i18n.t("cardMode.presenter.openFirst", "Open Card Mode first."));
              return;
            }
            store.setPresenterMode(true);
          });
        },
      }]
    : []),
  { id: "card-mode-smart", labelKey: "cardMode.toggleSmart", icon: <Layers size={14} aria-hidden="true" />, categoryKey: "command.category.view", keywords: ["paragraph", "split", "paragrafi", "schede"], requiresEditor: true, action: () => {
    const store = useAppStore.getState();
    const { tabs, activeTabId } = store;
    const tab = tabs.find((t) => t.id === activeTabId);
    if (!tab || tab.isCardMode) return;

    const html = liveTabText(tab);
    if (!html || html.startsWith("__IMAGE__")) return;

    const others = othersOfFrontmatter(tab.frontmatter);
    if (!others) {
      void Promise.all([import("sonner"), import("i18next")]).then(([{ toast }, { default: i18n }]) => toast.error(i18n.t("cardMode.brokenFrontmatter")));
      return;
    }

    const doc = buildCardDocumentFromHtmlByParagraphs(html);
    const raw = serializeCardDocument({ ...doc, others });
    store.setActiveCardSettings(doc.settings);
    useAppStore.setState((s) => ({
      tabs: s.tabs.map((t) =>
        t.id === activeTabId ? { ...t, ...tabWithCards(t, html, raw) } : t
      ),
    }));
  }},

  // File actions
  { id: "new-file", labelKey: "command.newDocument", shortcut: "Ctrl+N", icon: <FileText size={14} aria-hidden="true" />, categoryKey: "command.category.file", action: () => useAppStore.getState().newFile() },
  { id: "open-file", labelKey: "command.openFile", shortcut: "Ctrl+O", icon: <FolderOpen size={14} aria-hidden="true" />, categoryKey: "command.category.file", keywords: ["open", "import", "apri", "file"], action: () => {
    import("@/lib/import").then(({ handleOpenOrImportFlow }) => {
      import("i18next").then(({ default: i18n }) => handleOpenOrImportFlow(i18n.t.bind(i18n)));
    });
  }},
  { id: "open-folder", labelKey: "command.openFolder", icon: <FolderOpen size={14} aria-hidden="true" />, categoryKey: "command.category.file", keywords: ["folder", "directory", "cartella", "progetto"], action: () => {
    import("@tauri-apps/plugin-dialog").then(({ open }) =>
      open({ directory: true }).then((selected) => {
        if (selected) {
          useAppStore.getState().setCurrentFolder(selected as string);
          import("@/lib/tauri").then(({ readDirectory }) =>
            readDirectory(selected as string).then((tree) =>
              useAppStore.getState().setFileTree(tree)
            )
          );
          // Auto-detect Binder project
          import("@/lib/binder").then(({ loadProjectManifest }) =>
            loadProjectManifest(selected as string).then((manifest) => {
              if (manifest) {
                useAppStore.getState().openProject(selected as string, manifest);
              }
            })
          ).catch(() => {});
        }
      })
    ).catch(() => {});
  }},
  { id: "ambient-playback", labelKey: "ambient.togglePlayback", icon: <AudioLines size={14} aria-hidden="true" />, categoryKey: "command.category.app", keywords: ["ambient", "suoni", "sounds", "mixer", "pioggia", "rain", "play", "pausa", "pause"], action: () => useAppStore.getState().toggleAmbientPlaying() },
  { id: "settings", labelKey: "command.openSettings", icon: <Settings size={14} aria-hidden="true" />, categoryKey: "command.category.app", action: () => { void openSettingsWindow(); } },
  { id: "compile-project", labelKey: "command.compileProject", icon: <BookOpen size={14} aria-hidden="true" />, categoryKey: "command.category.file", keywords: ["compile", "compila", "manuscript", "manoscritto", "binder", "progetto"], action: () => {
    const store = useAppStore.getState();
    if (store.activeProjectDir) {
      store.setCompileDialogOpen(true);
    }
  }},
  { id: "create-project", labelKey: "command.createProject", icon: <BookOpen size={14} aria-hidden="true" />, categoryKey: "command.category.file", keywords: ["project", "binder", "progetto", "crea", "create", "manifest", "manoscritto"], action: () => {
    import("@/lib/project-actions").then(({ createProjectInCurrentFolder }) =>
      createProjectInCurrentFolder()
    ).catch(() => {});
  }},
  { id: "shortcuts", labelKey: "command.keyboardShortcuts", shortcut: "Ctrl+/", icon: <Keyboard size={14} aria-hidden="true" />, categoryKey: "command.category.app", action: () => useAppStore.getState().setShortcutsOpen(true) },
  { id: "help.whats-new", labelKey: "help.whatsNew", icon: <Sparkles size={14} aria-hidden="true" />, categoryKey: "command.category.app", keywords: ["release", "notes", "update", "novità", "changelog"], action: () => useAppStore.getState().setWhatsNewOpen(true) },
  { id: "help.welcome", labelKey: "help.welcome", icon: <Compass size={14} aria-hidden="true" />, categoryKey: "command.category.app", keywords: ["welcome", "intro", "benvenuto", "guida", "setup", "tour", "onboarding"], action: () => useAppStore.getState().setWelcomeSeen(false) },
  { id: "crash-report", labelKey: "command.copyCrashReport", icon: <Bug size={14} aria-hidden="true" />, categoryKey: "command.category.app", action: () => {
    buildCrashReport().then((report) => {
      const text = formatCrashReportForClipboard(report);
      void writeClipboardText(text);
    });
  }},
  { id: "go-to-line", labelKey: "command.goToLine", shortcut: "Ctrl+G", icon: <Hash size={14} aria-hidden="true" />, categoryKey: "command.category.edit", requiresEditor: true, inCode: true, action: () => useAppStore.getState().requestGoToLine() },
  { id: "thesaurus", labelKey: "command.thesaurus", shortcut: "Ctrl+Shift+T", icon: <BookA size={14} aria-hidden="true" />, categoryKey: "command.category.edit", keywords: ["sinonimi", "synonyms", "thesaurus", "dizionario", "parola", "word"], requiresEditor: true, action: () => useAppStore.getState().requestThesaurus() },
  { id: "paste-plain-text", labelKey: "command.pastePlainText", shortcut: "Ctrl+Shift+V", icon: <Clipboard size={14} aria-hidden="true" />, categoryKey: "command.category.edit", requiresEditor: true, action: (e: Editor) => {
    void pastePlainText(e);
  }},
  { id: "copy-as-html", labelKey: "command.copyAsHtml", icon: <Code size={14} aria-hidden="true" />, categoryKey: "command.category.edit", requiresEditor: true, action: (e: Editor) => {
    void writeClipboardText(e.getHTML());
  }},
  { id: "find", labelKey: "command.find", shortcut: "Ctrl+F", icon: <Search size={14} aria-hidden="true" />, categoryKey: "command.category.edit", requiresEditor: true, inCode: true, action: () => useAppStore.getState().requestFind(false) },
  { id: "replace", labelKey: "command.findReplace", shortcut: "Ctrl+H", icon: <Replace size={14} aria-hidden="true" />, categoryKey: "command.category.edit", requiresEditor: true, inCode: true, action: () => useAppStore.getState().requestFind(true) },

  // Export
  { id: "export-md", labelKey: "command.exportMarkdown", icon: <Download size={14} aria-hidden="true" />, categoryKey: "command.category.export", requiresEditor: true, action: (editor: Editor) => {
    const { documentTitle: title, tabs, activeTabId } = useAppStore.getState();
    const frontmatter = tabs.find((t) => t.id === activeTabId)?.frontmatter;
    const md = composeMarkdownFile(htmlToMarkdown(editor.getHTML()), frontmatter);
    pickSavePath({ filters: [{ name: "Markdown", extensions: ["md"] }], defaultPath: `${title}.md` })
      .then((path) => (path ? writeFile(path, md) : undefined))
      .catch(reportFailedExport);
  }},
  { id: "export-html", labelKey: "command.exportHTML", icon: <Download size={14} aria-hidden="true" />, categoryKey: "command.category.export", requiresEditor: true, action: (editor: Editor) => {
    void exportHtmlDocument(editor);
  }},
  { id: "export-pdf", labelKey: "command.exportPDF", icon: <Download size={14} aria-hidden="true" />, categoryKey: "command.category.export", requiresEditor: true, action: (editor: Editor) => void printCurrentDocument(editor) },
  { id: "print", labelKey: "command.print", shortcut: "Ctrl+P", icon: <Printer size={14} aria-hidden="true" />, categoryKey: "command.category.export", keywords: ["print", "stampa", "stampante", "printer"], requiresEditor: true, action: (editor: Editor) => void printCurrentDocument(editor) },
  { id: "export-docx", labelKey: "command.exportWord", icon: <Download size={14} aria-hidden="true" />, categoryKey: "command.category.export", requiresEditor: true, action: (editor: Editor) => {
    void exportOfficeDocument(editor, "docx");
  }},
  { id: "export-odt", labelKey: "command.exportODT", icon: <Download size={14} aria-hidden="true" />, categoryKey: "command.category.export", requiresEditor: true, action: (editor: Editor) => {
    void exportOfficeDocument(editor, "odt");
  }},
] as const;

async function exportHtmlDocument(editor: Editor) {
  const title = useAppStore.getState().documentTitle;
  try {
    const html = await exportHtml(editor, title);
    const path = await pickSavePath({ filters: [{ name: "HTML", extensions: ["html"] }], defaultPath: `${title}.html` });
    if (path) await writeFile(path, html);
  } catch (err) {
    await reportFailedExport(err);
  }
}

async function reportFailedExport(err: unknown) {
  console.error("Export failed:", err);
  const { default: i18n } = await import("i18next");
  toast.error(i18n.t("export.failed"), { description: err instanceof Error ? err.message : String(err) });
}

async function exportOfficeDocument(editor: Editor, format: "docx" | "odt") {
  const { documentTitle: title, settings } = useAppStore.getState();
  try {
    const build = format === "odt" ? exportOdt : exportDocx;
    const buffer = await build(editor, title, settings.exportDocxStyle);
    const path = await pickSavePath({
      filters:
        format === "odt"
          ? [{ name: "OpenDocument Text", extensions: ["odt"] }]
          : [{ name: "Word Document", extensions: ["docx"] }],
      defaultPath: `${title}.${format}`,
    });
    if (path) await writeBinaryFile(path, buffer);
  } catch (err) {
    await reportFailedExport(err);
  }
}

function fuzzyMatch(text: string, query: string): boolean {
  const lower = text.toLowerCase();
  const q = query.toLowerCase();
  let qi = 0;
  for (let i = 0; i < lower.length && qi < q.length; i++) {
    if (lower[i] === q[qi]) qi++;
  }
  return qi === q.length;
}

/** 0: the label contains the query, 1: a keyword does, 2: only a scattered match. */
function matchRank(cmd: { label: string; keywords?: string[] }, query: string): number {
  const q = query.trim().toLowerCase();
  if (cmd.label.toLowerCase().includes(q)) return 0;
  if ((cmd.keywords ?? []).some((kw) => kw.toLowerCase().includes(q))) return 1;
  return 2;
}

function strictMatch(text: string, query: string): boolean {
  const lower = text.toLowerCase();
  const q = query.toLowerCase().trim();
  if (!q) return true;
  return lower.includes(q);
}

interface CommandPaletteProps {
  visible: boolean;
  onClose: () => void;
  editor: Editor | null;
  mode?: PaletteMode;
  slashAnchor?: SlashAnchor | null;
  initialQuery?: string;
}

const NO_TABS: Tab[] = [];

export function CommandPalette({
  visible,
  onClose,
  editor,
  mode = "dialog",
  slashAnchor = null,
  initialQuery = "",
}: CommandPaletteProps) {
  const { t } = useTranslation();
  const platform = usePlatform();
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [showTablePicker, setShowTablePicker] = useState(false);
  const [tableRows, setTableRows] = useState(2);
  const [tableCols, setTableCols] = useState(2);
  const [tableGridRows, setTableGridRows] = useState(3);
  const [tableGridCols, setTableGridCols] = useState(3);
  const [draggingTable, setDraggingTable] = useState(false);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const previousFocusRef = useRef<HTMLElement | null>(null);
  const restoreFocusRef = useRef(false);
  const listId = useId();

  // Both palettes stay mounted while hidden; reading the tabs only when open
  // keeps them from rebuilding the command list on every keystroke.
  const tabs = useAppStore((s) => (visible ? s.tabs : NO_TABS));
  const recentFiles = useAppStore((s) => s.settings.recentFiles);
  const previewStatus = useAppStore((s) => (visible ? markdownPreviewStatus(s) : "none"));
  const canPreviewMarkdown = previewStatus !== "none";
  const hasPreviewPair = previewStatus === "active";
  const isSplit = useAppStore((s) => visible && s.splitMode !== "none");
  const isCode = useAppStore((s) => {
    const pane = s.panes[s.activePaneIndex];
    return visible && isCodeTab(pane.tabs.find((tab) => tab.id === pane.activeTabId));
  });

  const isGoToLine = query.startsWith(":");

  const COMMANDS: Command[] = useMemo(() => {
    const baseCommands = COMMANDS_DEF.filter(
      (def) =>
        (!("markdownPreviewOnly" in def) || canPreviewMarkdown) &&
        (!("previewPairOnly" in def) || hasPreviewPair) &&
        (!("splitOnly" in def) || isSplit),
    ).map((def) => ({
      id: def.id,
      label: t(def.labelKey),
      shortcut: "shortcut" in def ? def.shortcut : undefined,
      icon: def.icon,
      category: t(def.categoryKey),
      keywords: "keywords" in def ? [...(def.keywords ?? [])] : [],
      requiresEditor: "requiresEditor" in def && !(isCode && "inCode" in def),
      action: def.action as (editor: Editor | null, payload?: Record<string, unknown>) => void,
    }));

    // Add files to commands for Quick Switcher
    const fileCommands: Command[] = [
      ...tabs.map(tab => ({
        id: `open-tab-${tab.id}`,
        label: tabLabel(tab, t("editor.untitled")),
        icon: <FileText size={14} className="text-primary" aria-hidden="true" />,
        category: t("start.recent"),
        keywords: [tab.path, "tab", "open"],
        action: () => useAppStore.getState().switchTab(tab.id)
      })),
      ...recentFiles.filter(rf => !tabs.find(tab => tab.path === rf.path)).map(rf => ({
        id: `recent-file-${rf.path}`,
        label: rf.name,
        icon: <FileText size={14} aria-hidden="true" />,
        category: t("start.recent"),
        keywords: [rf.path, "recent"],
        action: () => useAppStore.getState().openFile(rf.path)
      }))
    ];

    const all = [...baseCommands, ...fileCommands];
    // Without an editor (e.g. Start Screen), hide commands that need one.
    return editor ? all : all.filter((c) => !c.requiresEditor);
  }, [t, tabs, recentFiles, editor, canPreviewMarkdown, hasPreviewPair, isSplit, isCode]);

  const filtered = useMemo(() => {
    if (!query.trim()) return COMMANDS;
    const search = query.toLowerCase();
    const useStrictSlashMatch = mode === "slash";
    return COMMANDS.filter(
      (cmd) => {
        if (useStrictSlashMatch) {
          return (
            strictMatch(cmd.label, search) ||
            strictMatch(cmd.category, search) ||
            (cmd.keywords ?? []).some((kw) => strictMatch(kw, search))
          );
        }
        return (
          fuzzyMatch(cmd.label, search) ||
          fuzzyMatch(cmd.category, search) ||
          (cmd.keywords ?? []).some((kw) => fuzzyMatch(kw, search))
        );
      }
    // Letters scattered through a label ("s…i…n…o…n" in "modalità
    // concentrazione") match too, but after the commands that contain the
    // text as typed. The sort is stable: the order of COMMANDS stays within each rank.
    ).sort((a, b) => matchRank(a, search) - matchRank(b, search));
  }, [query, COMMANDS, mode]);

  // Reset on open
  useEffect(() => {
    if (visible) {
      if (!panelRef.current?.contains(document.activeElement)) {
        previousFocusRef.current = document.activeElement as HTMLElement | null;
      }
      // eslint-disable-next-line react-hooks/set-state-in-effect -- resets the palette each time it opens
      setQuery(initialQuery);
      setSelectedIndex(0);
      setShowTablePicker(false);
      setTableRows(2);
      setTableCols(2);
      setTableGridRows(3);
      setTableGridCols(3);
      setTimeout(() => inputRef.current?.focus(), 50);
    }
  }, [visible, initialQuery]);

  useEffect(() => {
    const onMouseUp = () => setDraggingTable(false);
    window.addEventListener("mouseup", onMouseUp);
    return () => window.removeEventListener("mouseup", onMouseUp);
  }, []);

  const closePalette = useCallback(() => {
    setShowTablePicker(false);
    onClose();
    restoreFocusRef.current = true;
  }, [onClose]);

  useEffect(() => {
    if (!visible || mode !== "slash") return;
    const onPointerDown = (event: MouseEvent) => {
      const target = event.target as Node | null;
      if (target && panelRef.current && !panelRef.current.contains(target)) {
        closePalette();
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    return () => window.removeEventListener("mousedown", onPointerDown);
  }, [visible, mode, closePalette]);

  // ":<number>" jumps to that line, counted the way the status bar counts
  // them. Anything that is not a line number leaves the palette open. A code
  // tab has no TipTap editor: its own view counts the lines and moves there.
  const goToLine = useCallback(() => {
    const line = Number(query.slice(1).trim());
    if (!Number.isInteger(line) || line < 1) return;
    const { panes, activePaneIndex } = useAppStore.getState();
    const pane = panes[activePaneIndex];
    const tab = pane.tabs.find((t) => t.id === pane.activeTabId);
    if (tab && isCodeTab(tab)) {
      // The view may still be loading: it then takes the line once mounted.
      const view = getCodeView(activePaneIndex);
      if (view?.tabId === tab.id) view.handle.revealLine(line);
      else setPendingReveal(tab.path, line);
      closePalette();
      return;
    }
    if (!editor) return;
    const pos = positionOfLine(editor.state.doc, line);
    editor.chain().focus().setTextSelection(pos).scrollIntoView().run();
    closePalette();
  }, [editor, query, closePalette]);

  const executeCommand = useCallback((cmd: Command, payload?: Record<string, unknown>) => {
    if (isGoToLine) {
      goToLine();
      return;
    }
    if (mode === "slash" && cmd.id === "insert-table" && !payload) {
      setShowTablePicker(true);
      return;
    }
    closePalette();
    // Commands flagged requiresEditor are filtered out when `editor` is null,
    // so any remaining command is safe to invoke even if the action signature
    // expects an Editor (the implementation never dereferences in that case).
    if (!cmd.requiresEditor || editor) {
      cmd.action(editor, payload);
    }
  }, [editor, mode, closePalette, isGoToLine, goToLine]);

  const selectedCommand = filtered[selectedIndex] ?? null;
  const TABLE_GRID_MAX = 10;

  const handleKeyDown = useCallback((e: React.KeyboardEvent) => {
    switch (e.key) {
      case "ArrowDown":
        e.preventDefault();
        setSelectedIndex((i) => Math.min(i + 1, filtered.length - 1));
        break;
      case "ArrowUp":
        e.preventDefault();
        setSelectedIndex((i) => Math.max(i - 1, 0));
        break;
      case "Enter":
        e.preventDefault();
        // In ":" mode the list shows no commands, so there is nothing to pick.
        if (isGoToLine) {
          goToLine();
          return;
        }
        if (showTablePicker && filtered[selectedIndex]?.id === "insert-table") {
          executeCommand(filtered[selectedIndex], { rows: tableRows, cols: tableCols });
          return;
        }
        if (filtered[selectedIndex]) executeCommand(filtered[selectedIndex]);
        break;
      case "Escape":
        e.preventDefault();
        closePalette();
        break;
    }
  }, [filtered, selectedIndex, executeCommand, closePalette, showTablePicker, tableRows, tableCols, isGoToLine, goToLine]);

  // Scroll selected item into view
  useEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const item = list.children[selectedIndex] as HTMLElement;
    if (item) item.scrollIntoView({ block: "nearest" });
  }, [selectedIndex]);

  const handlePanelKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape" && e.target !== inputRef.current) {
      e.preventDefault();
      closePalette();
      return;
    }
    // A dialog keeps Tab inside itself; the slash menu is a popup and does not.
    if (e.key !== "Tab" || mode === "slash") return;
    const focusable = Array.from(
      e.currentTarget.querySelectorAll<HTMLElement>("input, button, [tabindex]:not([tabindex='-1'])"),
    ).filter((el) => !el.hasAttribute("disabled"));
    if (focusable.length === 0) return;
    const first = focusable[0]!;
    const last = focusable[focusable.length - 1]!;
    if (e.shiftKey && document.activeElement === first) {
      e.preventDefault();
      last.focus();
    } else if (!e.shiftKey && document.activeElement === last) {
      e.preventDefault();
      first.focus();
    }
  };

  const isSlashMode = mode === "slash";
  const shouldShowTablePicker =
    showTablePicker ||
    (!!selectedCommand && selectedCommand.id === "insert-table" && query.trim().length > 0);

  const panelStyle = isSlashMode && slashAnchor
    ? (() => {
        const PALETTE_H = 320;
        const PALETTE_W = 380;
        const MARGIN = 16;
        const vw = window.innerWidth;
        const vh = window.innerHeight;
        const fitsBelow = slashAnchor.top + PALETTE_H + MARGIN <= vh;
        const top = fitsBelow
          ? slashAnchor.top
          : Math.max(MARGIN, slashAnchor.top - PALETTE_H - 24);
        const left = Math.min(Math.max(slashAnchor.left, MARGIN), vw - PALETTE_W - MARGIN);
        return { top: `${top}px`, left: `${left}px` };
      })()
    : undefined;

  return (
    <AnimatePresence
      // Once the palette is gone, give the focus back to where it was, unless
      // the command that just ran has already put it somewhere else.
      onExitComplete={() => {
        if (!restoreFocusRef.current) return;
        restoreFocusRef.current = false;
        const previous = previousFocusRef.current;
        // The palette's own field is still in the DOM at this moment: look one frame later.
        requestAnimationFrame(() => {
          const active = document.activeElement;
          if (previous?.isConnected && (!active || active === document.body)) {
            previous.focus({ preventScroll: true });
          }
        });
      }}
    >
      {visible && (
        <motion.div
          initial={{ opacity: 0 }}
          animate={{ opacity: 1 }}
          exit={{ opacity: 0 }}
          transition={{ duration: 0.1 }}
          className={isSlashMode ? "fixed inset-0 z-(--z-dialog-raised) pointer-events-none" : "fixed inset-0 z-(--z-dialog-raised) flex items-start justify-center pt-[20vh]"}
        >
          {!isSlashMode && (
            <div aria-hidden="true" className="absolute inset-0 bg-black/20 backdrop-blur-sm" onClick={closePalette} />
          )}

          {/* Palette */}
          <motion.div
            ref={panelRef}
            role="dialog"
            aria-modal={isSlashMode ? undefined : true}
            aria-label={t("command.title")}
            onKeyDown={handlePanelKeyDown}
            initial={{ opacity: 0, y: -8, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -8, scale: 0.98 }}
            transition={{ type: "spring", stiffness: 500, damping: 35 }}
            className={`relative z-10 ${isSlashMode ? "pointer-events-auto w-[380px]" : "w-full max-w-[440px]"} bg-background border border-border rounded-xl shadow-2xl overflow-hidden`}
            style={panelStyle}
          >
            {/* Search input */}
            <div className="flex items-center gap-2 px-4 py-3 border-b border-border">
              <Search size={14} className="text-muted-foreground shrink-0" aria-hidden="true" />
              <input
                ref={inputRef}
                type="text"
                role="combobox"
                aria-expanded="true"
                aria-controls={listId}
                aria-autocomplete="list"
                aria-activedescendant={!isGoToLine && filtered[selectedIndex] ? `${listId}-${selectedIndex}` : undefined}
                aria-label={t("command.title")}
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setSelectedIndex(0);
                }}
                onKeyDown={handleKeyDown}
                placeholder={t("command.placeholder")}
                className="flex-1 bg-transparent text-sm text-foreground outline-hidden placeholder:text-muted-foreground"
              />
              <kbd className="text-caption text-muted-foreground bg-foreground/5 px-1.5 py-0.5 rounded-sm border border-border">
                {t("command.esc")}
              </kbd>
            </div>

            {/* Results */}
            <div role="status" className="sr-only">
              {isGoToLine ? `${t("command.goToLine")} ${query.slice(1)}` : filtered.length === 0 ? t("command.empty") : t("command.resultsCount", { count: filtered.length })}
            </div>
            <div ref={listRef} id={listId} role="listbox" aria-label={t("command.title")} className="max-h-[260px] overflow-y-auto py-1">
              {isGoToLine ? (
                <div role="presentation" className="px-4 py-6 text-center text-xs text-primary">
                  {t("command.goToLine")} {query.slice(1)}
                </div>
              ) : filtered.length === 0 ? (
                <div className="px-4 py-6 text-center text-xs text-muted-foreground">
                  {t("command.empty")}
                </div>
              ) : (
                filtered.map((cmd, i) => (
                  // eslint-disable-next-line jsx-a11y/click-events-have-key-events -- options are chosen from the combobox input with arrows and Enter
                  <div
                    key={cmd.id}
                    id={`${listId}-${i}`}
                    role="option"
                    aria-selected={i === selectedIndex}
                    onClick={() => executeCommand(cmd)}
                    onMouseMove={() => {
                      if (i !== selectedIndex) setSelectedIndex(i);
                    }}
                    className={`w-full flex items-center gap-3 px-4 py-2 text-left cursor-pointer transition-colors ${
                      i === selectedIndex
                        ? "bg-primary/10 text-primary"
                        : "text-muted-foreground hover:bg-foreground/5"
                    }`}
                  >
                    <span aria-hidden="true" className="shrink-0">{cmd.icon}</span>
                    <span className="flex-1 text-xs">{cmd.label}</span>
                    <span className="text-caption text-muted-foreground">{cmd.category}</span>
                    {cmd.shortcut && (
                      <kbd className="text-caption text-muted-foreground bg-foreground/5 px-1.5 py-0.5 rounded-sm border border-border">
                        {displayShortcut(cmd.shortcut, platform)}
                      </kbd>
                    )}
                  </div>
                ))
              )}
            </div>
            {shouldShowTablePicker && selectedCommand?.id === "insert-table" && (
              <div className="border-t border-border px-3 py-2">
                <div className="text-caption text-muted-foreground mb-2">
                  {t("command.table.size", { rows: tableRows, cols: tableCols })}
                </div>
                {/* The same choice as the grid, for the keyboard: the grid only answers to the mouse. */}
                <div className="mb-2 flex items-center gap-3 text-caption text-muted-foreground">
                  {([
                    ["command.table.rows", tableRows, setTableRows],
                    ["command.table.cols", tableCols, setTableCols],
                  ] as const).map(([labelKey, value, setValue]) => (
                    <label key={labelKey} className="flex items-center gap-1.5">
                      {t(labelKey)}
                      <input
                        type="number"
                        min={1}
                        max={TABLE_GRID_MAX}
                        value={value}
                        onChange={(e) => setValue(Math.min(TABLE_GRID_MAX, Math.max(1, Number(e.target.value) || 1)))}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" && selectedCommand) {
                            e.preventDefault();
                            executeCommand(selectedCommand, { rows: tableRows, cols: tableCols });
                          }
                        }}
                        className="w-12 h-6 px-1 text-caption rounded-sm border border-control bg-secondary text-foreground outline-hidden focus:border-primary"
                      />
                    </label>
                  ))}
                </div>
                <div
                  aria-hidden="true"
                  className="grid gap-1 w-max"
                  style={{ gridTemplateColumns: `repeat(${tableGridCols}, 1fr)` }}
                  onMouseLeave={() => setDraggingTable(false)}
                >
                  {Array.from({ length: tableGridRows * tableGridCols }).map((_, idx) => {
                    const row = Math.floor(idx / tableGridCols) + 1;
                    const col = (idx % tableGridCols) + 1;
                    const active = row <= tableRows && col <= tableCols;
                    return (
                      <button
                        key={`table-cell-${row}-${col}`}
                        type="button"
                        tabIndex={-1}
                        className={`h-4 w-4 rounded-sm border transition-colors ${
                          active
                            ? "border-primary bg-primary/35"
                            : "border-border bg-background hover:bg-foreground/10"
                        }`}
                        onMouseDown={(e) => {
                          e.preventDefault();
                          setDraggingTable(true);
                          setTableRows(row);
                          setTableCols(col);
                        }}
                        onMouseEnter={() => {
                          if (draggingTable) {
                            setTableRows(row);
                            setTableCols(col);
                            if (row === tableGridRows && tableGridRows < TABLE_GRID_MAX) {
                              setTableGridRows(Math.min(TABLE_GRID_MAX, tableGridRows + 1));
                            }
                            if (col === tableGridCols && tableGridCols < TABLE_GRID_MAX) {
                              setTableGridCols(Math.min(TABLE_GRID_MAX, tableGridCols + 1));
                            }
                          }
                        }}
                        onMouseMove={() => {
                          if (!draggingTable) {
                            setTableRows(row);
                            setTableCols(col);
                          }
                        }}
                        onClick={() => executeCommand(selectedCommand, { rows: row, cols: col })}
                      />
                    );
                  })}
                </div>
              </div>
            )}
          </motion.div>
        </motion.div>
      )}
    </AnimatePresence>
  );
}
