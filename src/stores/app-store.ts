import { create } from "zustand";
import { subscribeWithSelector } from "zustand/middleware";
import type { ThemeMode } from "@/hooks/useTheme";
import type { Editor } from "@tiptap/react";
import { readFile, registerTrustedScope, type TextFileEncoding } from "@/lib/tauri";
import type { CodeLanguageId } from "@/lib/code-languages";
import { resolveOpenKind, loadCodeTabFields, codeOpenErrorMessage } from "@/lib/code-file-open";
import { toLocalFileUrl } from "@/lib/local-file-url";
import { markdownToRichTab } from "@/lib/markdown";
import type { KeybindingsMap, ActionId } from "@/lib/keybindings";
import { withoutOverride } from "@/lib/keybindings";
import type { SnippetsList } from "@/lib/snippets";
import type { WritingStats } from "@/lib/writing-stats";
import type { ChannelId } from "@/lib/ambient-sounds";
import { TYPING_SOUNDS, type SoundType } from "@/lib/audio";
import {
  MAX_SAVED_MIXES,
  applySavedMix,
  createSavedMix,
  defaultAmbientMix,
  migrateLegacyAmbientSound,
  normalizeAmbientMix,
  normalizeSavedMixes,
  validateMixName,
  type AmbientChannelState,
  type AmbientMix,
  type MixNameError,
  type SavedAmbientMix,
} from "@/lib/ambient-mix";
import { machineLocalSettings, type ConfigLocation } from "@/lib/config-location";
import type { ImportExtension } from "@/lib/document-formats";
import type { OfficeFormat } from "@/lib/export-office";
import { NEW_FILE, UNTITLED, getFileName, getFolderPath, getPathSeparator, stripExtension } from "@/lib/path-utils";
import { isBlankHtml } from "@/lib/html-content";
import { isInsideVault, normalizeVaultPath } from "@/lib/vault";
import { isImageFile } from "@/lib/file-icons";
import type { CardSettings, CardPreset } from "@/components/card-mode/types";
import type { SettingsTabId } from "@/components/settings/settings-sections";
import i18n from "@/i18n";
import { DEFAULT_COMPILE_CONFIG } from "@/lib/binder";
import { flushEditorContent } from "@/lib/editor-content-flush";
import { holdsActiveTab } from "@/lib/shown-tab";

let _lastNewFileMs = 0;

export interface FileEntry {
  name: string;
  path: string;
  isDirectory: boolean;
  children?: FileEntry[];
  modifiedAt?: number;
  /** In bytes; a folder has none. */
  size?: number;
}

export interface RecentFile {
  name: string;
  path: string;
  folderPath: string;
  lastOpened: string; // ISO date
}

/** Bundled + system default; use `os:Family Name` for OS-installed fonts (from Tauri). */
export type FontFamily =
  | "Literata"
  | "Inter"
  | "JetBrains Mono"
  | "Special Elite"
  | "system"
  | `os:${string}`;
export type LineHeight = "compact" | "normal" | "airy";
export type SpacingScale = "compact" | "normal" | "airy";
export type EditorWidth = "narrow" | "normal" | "wide" | "full";
export type ParagraphIndent = "none" | "first-line";
export type AccentColor = "blue" | "purple" | "green" | "teal" | "orange" | "rose";
export type PdfMargins = "narrow" | "normal" | "wide";
export type ExportPdfLineSpacing = "single" | "onePointFive" | "double";
export type DocxStyle = "classic" | "modern";
export type FocusModeScope = "sentence" | "paragraph" | "line";
export type SpellcheckLanguage = "disabled" | "en" | "it" | "fr" | "es" | "de" | "pt";
export type UpdateChannel = "stable" | "beta" | "dev";

export interface AppSettings {
  themeMode: ThemeMode;
  skipStartScreen: boolean;
  recentFiles: RecentFile[];
  pinnedFiles: string[];
  fontSize: number; // editor font size in px (default 18)
  /**
   * Editor zoom multiplier applied on top of `fontSize` (and the rest of
   * the editor content. Clamped to [0.75, 1.5]. Keyboard shortcuts move in
   * 0.1 steps, while the settings slider allows finer 0.05 increments.
   * Scoped to the `.ProseMirror` surface — does NOT scale the surrounding UI.
   */
  editorZoom: number;
  spellcheck: boolean;
  fontFamily: FontFamily;
  lineHeight: LineHeight;
  headingSpacing: SpacingScale;
  paragraphSpacing: SpacingScale;
  listSpacing: SpacingScale;
  listItemSpacing: SpacingScale;
  editorWidth: EditorWidth;
  paragraphIndent: ParagraphIndent;
  accentColor: AccentColor;
  smartTypography: boolean;
  autoCloseBrackets: boolean;
  /** Thesaurus: put the chosen synonym in the form of the word it replaces ("cantavamo" → "canticchiavamo"). */
  thesaurusAdaptForm: boolean;
  dailyWordGoal: number; // 0 = disabled
  autoSaveInterval: number; // debounce ms: 0 = off, 1000/2000/5000/15000/30000/60000
  /** Restore open tabs, split layout and workspace folder on launch (default true). */
  restoreSession: boolean;
  backupFolder: string; // empty = disabled
  /** Keep a version history for vault documents, in `.lettera/history/`. */
  versionHistory: boolean;
  backupInterval: number; // ms: 300000 (5min) / 3600000 (1hr) / 86400000 (daily)
  /** Home folder Lettera treats as the vault. Empty = no vault configured. */
  vaultFolder: string;
  /**
   * Where the configuration lives: `app` in Lettera's own folder, `vault`
   * inside the vault's `.lettera/`. Machine-local, so it never arrives from
   * another device.
   */
  configLocation: ConfigLocation;
  syncFolder: string; // empty = disabled; path to cloud folder with Lettera config
  /** `true` once the user dismissed the sync-folder suggestion on the Start Screen. */
  syncPromptDismissed: boolean;
  /**
   * `true` once the one-off import from the legacy cloud `syncFolder` has run.
   * The cloud config sync was retired when the vault was introduced.
   */
  syncFolderMigrated: boolean;
  language: string; // "it" | "en" | any ISO 639-1 code

  // Export defaults (PDF/DOCX)
  exportPdfMargins: PdfMargins;
  exportPdfFontSizePt: number; // 10-14
  exportPdfLineSpacing: ExportPdfLineSpacing;
  exportDocxStyle: DocxStyle;

  // Pomodoro settings
  pomodoroWorkDuration: number; // in minutes
  pomodoroShortBreakDuration: number; // in minutes
  pomodoroLongBreakDuration: number; // in minutes
  pomodoroSessionsUntilLongBreak: number;

  // Audio Experience
  typingSound: SoundType;
  /** Every mixer channel, on or off: see ambient-mix.ts. */
  ambientMix: AmbientMix;
  /** Play/pause for the whole mix; pausing keeps the mix. */
  ambientPlaying: boolean;
  ambientMixes: SavedAmbientMix[];
  typingVolume: number; // 0-1
  ambientVolume: number; // 0-1

  // Typewriter settings
  typewriterPosition: number;       // 0.0–1.0, default 0.5
  typewriterScrollOnClick: boolean; // default false
  focusModeOpacity: number; // 0.0–1.0, default 0.25
  focusModeScope: FocusModeScope; // default "paragraph"
  spellcheckLanguage: SpellcheckLanguage; // default "en"

  // Sidebar
  sidebarWidth: number; // px, default 260
  sidebarFileView: "tree" | "card";

  // Diagrams
  mermaidSplitView: boolean; // show code + preview side by side (default false)
  markdownPreviewScrollSync: boolean; // preview follows the Markdown source while scrolling (default true)

  // Distraction-free background
  distractionFreeBackground: DistractionFreeBackground;
  distractionFreeFontSize: number;  // 14–36, default 20
  distractionFreeWidth: number;     // 500–1200, default 720

  // Theme scheduler (auto dark mode between darkFrom → darkTo). HH:MM strings.
  themeSchedule: ThemeSchedule;

  // Max entries to retain in recentFiles (1–20, default 5)
  recentFilesLimit: number;

  // Updates / What's New
  updateChannel: UpdateChannel; // default "stable"
  /**
   * Version string of the most recent "What's New" dialog the user has seen.
   * `null` on a fresh install — in that case we silently record the current
   * version without auto-opening the dialog. An update whose versions carry
   * no release-notes entry is recorded silently too.
   */
  lastSeenVersion: string | null;

  /**
   * `true` once the user has completed or skipped the Welcome window.
   *
   * Default `false`, and settings files written before the Welcome window
   * existed simply lack the key — so it opens once on the first launch
   * after the upgrade, for existing installs as well as fresh ones. It
   * intentionally does NOT reuse the retired `onboardingSeen` flag, which
   * upgrading users already carry set to `true` from the old tour. The
   * in-app "Show the welcome window again" action flips it back to `false`.
   */
  welcomeSeen: boolean;

  /**
   * Hidden, only in settings.json: `{ "docx": false }` imports that format with
   * the TypeScript reader instead of the Rust one. It goes away with the
   * TypeScript importers.
   */
  rustImport?: Partial<Record<ImportExtension, boolean>>;
  /** Hidden like `rustImport`, for the DOCX and ODT writers. */
  rustExport?: Partial<Record<OfficeFormat, boolean>>;
  /** Hidden like `rustImport`: `{ "read": false }` opens Markdown with the TypeScript reader, `write` saves it. */
  rustMarkdown?: { read?: boolean; write?: boolean };
}

export interface ThemeSchedule {
  enabled: boolean;
  /** Time of day (HH:MM, 24h) when dark mode starts. */
  darkFrom: string;
  /** Time of day (HH:MM, 24h) when dark mode ends. */
  darkTo: string;
}

export type DistractionFreeBackground =
  | "default"
  | "warm-paper"
  | "cool-night"
  | "deep-ocean"
  | "forest-mist"
  | "sunset-glow"
  | "pure-dark";

// ── Multi-tab types ──────────────────────────────────────
/** Tabs awaiting an unsaved-changes answer, so a second request is ignored. */
const pendingCloseConfirms = new Set<string>();

/**
 * A never-saved tab with nothing in it — closing it cannot lose anything, so
 * asking for confirmation is pure friction.
 *
 * A tab backed by a file on disk never qualifies, even when emptied: deleting
 * the text of a saved file is a real edit the user may well want to keep, and
 * discarding it silently would throw that intent away. For the active tab the
 * live editor is the source of truth, since `tab.content` is only refreshed when
 * the typing pauses.
 */
export function isDiscardableDraft(tab: Tab, editor: Editor | null, isActive: boolean): boolean {
  if (tab.path !== NEW_FILE) return false;
  if (tab.frontmatter?.trim()) return false;
  if (tab.isCardMode) return false;
  if (isActive && editor) return editor.isEmpty;
  return isBlankHtml(tab.content);
}

export interface Tab {
  id: string;
  path: string;        // file path or NEW_FILE sentinel
  content: string;     // HTML content for TipTap, raw markdown for Card Mode, exact file text for code tabs
  title: string;       // display title (filename without extension)
  isUnsaved: boolean;
  /** The last write of its file failed (a disk that is not there, say): what is unsaved has a copy among the drafts. */
  saveFailed?: boolean;
  isCardMode?: boolean; // true if file has cardMode: true in frontmatter
  /**
   * The document that the cards were made of, while they are shown, and the cards as they were made:
   * who leaves them as they are finds it again, without the lines between a card and the next.
   */
  beforeCards?: Pick<Tab, "content" | "frontmatter" | "isUnsaved"> & { cards: string };
  frontmatter?: string; // raw YAML frontmatter block (--- ... ---), stripped before parsing and re-prepended on save
  /**
   * The document as ProseMirror JSON, kept after the first parse for a fast
   * re-open, with the HTML it was parsed from. It is not refreshed while the
   * user types: it stands for this tab only while `html` equals `content`.
   */
  parsedDoc?: { html: string; json: Record<string, unknown> };
  /**
   * Last-modified time (ms epoch) of the file as last seen by Lettera —
   * set on open and after each save. Another mtime on disk means the file
   * was changed outside the editor (external change detection).
   */
  lastKnownMtime?: number;
  /** "code": file shown verbatim in the code view. "preview": read-only rendering of a Markdown code tab. */
  kind?: "code" | "preview";
  /** Only on preview tabs: id of the code tab whose text is rendered. */
  previewSourceId?: string;
  codeLanguage?: CodeLanguageId;
  /** Encoding the file was read in; a code tab is written back in the same one. */
  textEncoding?: TextFileEncoding;
  /** Bumped when a code tab is reloaded from disk, so a live code view replaces its text. */
  diskVersion?: number;
  /**
   * Shared by an unsaved tab and its copy in the other pane: with no path to
   * match them, this is what makes them one document (see `sharesFileWith`).
   */
  twinKey?: string;
}

export function isCodeTab(tab: Pick<Tab, "kind"> | null | undefined): boolean {
  return tab?.kind === "code";
}

export function isPreviewTab(tab: Pick<Tab, "kind"> | null | undefined): boolean {
  return tab?.kind === "preview";
}

export interface PaneState {
  tabs: Tab[];
  activeTabId: string | null;
}

/** The first tab, in pane 0 and then pane 1, that `predicate` accepts, and the pane holding it. */
export function findTabInPanes(
  state: { panes: [PaneState, PaneState] },
  predicate: (t: Tab) => boolean,
): { tab: Tab; pane: 0 | 1 } | null {
  for (const pane of [0, 1] as const) {
    const tab = state.panes[pane].tabs.find(predicate);
    if (tab) return { tab, pane };
  }
  return null;
}

/**
 * For a document about to open in a pane that does not have it: when the other
 * pane holds it with edits not saved yet, opens a copy of that tab and returns
 * true. Reading the file would bring back the old text, in both panes.
 */
function copyEditedTwin(path: string): boolean {
  const store = useAppStore.getState();
  const edited = findTabInPanes(store, (t) => t.path === path && t.isUnsaved && t.kind === undefined && !t.isCardMode);
  if (!edited) return false;
  flushEditorContent();
  store.openTwinInOtherPane(edited.tab.id, edited.pane);
  return true;
}

/**
 * When the file was last changed, to ask before reading it: a change that arrives during the
 * conversion is then newer than what the tab knows, and is noticed instead of being overwritten.
 */
async function mtimeBeforeReading(path: string): Promise<number | undefined> {
  const { getFileMtime } = await import("@/lib/tauri");
  return (await getFileMtime(path)) ?? undefined;
}

export type SplitMode = "none" | "horizontal" | "vertical";

function safeSetLocalStorage(key: string, value: string): void {
  try {
    if (typeof window !== "undefined" && typeof localStorage !== "undefined" && typeof localStorage.setItem === "function") {
      localStorage.setItem(key, value);
    }
  } catch {
    // Ignore error
  }
}

let nextTabId = 1;
export function generateTabId(): string {
  return `tab-${nextTabId++}`;
}

// ── Store interface ──────────────────────────────────────
interface AppState {
  // Settings
  settings: AppSettings;
  setThemeMode: (mode: ThemeMode) => void;
  setSkipStartScreen: (skip: boolean) => void;
  setFontSize: (size: number) => void;
  setEditorZoom: (zoom: number) => void;
  resetEditorZoom: () => void;
  setSpellcheck: (enabled: boolean) => void;
  setFontFamily: (family: FontFamily) => void;
  setLineHeight: (height: LineHeight) => void;
  setHeadingSpacing: (scale: SpacingScale) => void;
  setParagraphSpacing: (scale: SpacingScale) => void;
  setListSpacing: (scale: SpacingScale) => void;
  setListItemSpacing: (scale: SpacingScale) => void;
  setEditorWidth: (width: EditorWidth) => void;
  setParagraphIndent: (indent: ParagraphIndent) => void;
  setAccentColor: (color: AccentColor) => void;
  setSmartTypography: (enabled: boolean) => void;
  setAutoCloseBrackets: (enabled: boolean) => void;
  setThesaurusAdaptForm: (enabled: boolean) => void;
  setMermaidSplitView: (enabled: boolean) => void;
  setMarkdownPreviewScrollSync: (enabled: boolean) => void;
  setDailyWordGoal: (goal: number) => void;
  setAutoSaveInterval: (ms: number) => void;
  setRestoreSession: (enabled: boolean) => void;
  setBackupFolder: (path: string) => void;
  setVersionHistory: (enabled: boolean) => void;
  setBackupInterval: (ms: number) => void;
  setVaultFolder: (path: string) => void;
  setConfigLocation: (location: ConfigLocation) => void;
  setSyncFolder: (path: string) => void;
  setSyncPromptDismissed: (dismissed: boolean) => void;
  setSyncFolderMigrated: (migrated: boolean) => void;
  setLanguage: (lang: string) => void;
  setExportPdfMargins: (margins: PdfMargins) => void;
  setExportPdfFontSizePt: (fontSizePt: number) => void;
  setExportPdfLineSpacing: (lineSpacing: ExportPdfLineSpacing) => void;
  setExportDocxStyle: (style: DocxStyle) => void;

  // Audio settings setters
  setTypingSound: (sound: AppSettings["typingSound"]) => void;
  setAmbientChannel: (id: ChannelId, patch: Partial<AmbientChannelState>) => void;
  setAmbientPlaying: (playing: boolean) => void;
  toggleAmbientPlaying: () => void;
  /** Saves the channels that are on under `name`; returns why it could not, or null. */
  saveAmbientMix: (name: string) => MixNameError | "limit" | "nothingOn" | null;
  /** Recalls a saved mix and starts playing it. */
  applyAmbientMix: (id: string) => void;
  renameAmbientMix: (id: string, name: string) => MixNameError | null;
  /** Removes a saved mix and returns it with its position, for undo. */
  deleteAmbientMix: (id: string) => { mix: SavedAmbientMix; index: number } | null;
  restoreAmbientMix: (mix: SavedAmbientMix, index: number) => void;
  setTypingVolume: (volume: number) => void;
  setAmbientVolume: (volume: number) => void;

  // Pomodoro settings setters
  setPomodoroWorkDuration: (duration: number) => void;
  setPomodoroShortBreakDuration: (duration: number) => void;
  setPomodoroLongBreakDuration: (duration: number) => void;
  setPomodoroSessionsUntilLongBreak: (sessions: number) => void;
  setDistractionFreeBackground: (bg: DistractionFreeBackground) => void;
  setDistractionFreeFontSize: (size: number) => void;
  setDistractionFreeWidth: (width: number) => void;
  setThemeSchedule: (schedule: Partial<ThemeSchedule>) => void;
  setRecentFilesLimit: (limit: number) => void;
  setUpdateChannel: (channel: UpdateChannel) => void;
  setLastSeenVersion: (version: string | null) => void;
  setWelcomeSeen: (seen: boolean) => void;
  togglePinnedFile: (path: string) => void;

  addRecentFile: (file: RecentFile) => void;
  loadSettings: (settings: Partial<AppSettings>) => void;
  syncSettings: (settings: Partial<AppSettings>) => void;

  /** Reset all settings to their defaults, preserving recent and pinned files and the vault. */
  resetSettings: () => void;
  /** Deep-merge an imported settings payload over the defaults. */
  importSettings: (incoming: Partial<AppSettings>) => void;

  // Sidebar
  sidebarOpen: boolean;
  toggleSidebar: () => void;
  setSidebarOpen: (open: boolean) => void;
  setSidebarWidth: (width: number) => void;
  setSidebarFileView: (view: "tree" | "card") => void;
  sidebarActiveTab: "files" | "outline" | "stats" | "card" | "search" | "tableSettings" | "versions";
  setSidebarActiveTab: (
    tab: "files" | "outline" | "stats" | "card" | "search" | "tableSettings" | "versions",
  ) => void;

  // True while the editor selection is inside a table; drives the
  // conditional "tableSettings" sidebar tab (Sidebar.tsx).
  isCursorInTable: boolean;
  setIsCursorInTable: (value: boolean) => void;

  // Workspace full-text search (transient; not persisted)
  workspaceSearchQuery: string;
  setWorkspaceSearchQuery: (query: string) => void;
  workspaceSearchOptions: {
    caseSensitive: boolean;
    wholeWord: boolean;
    regex: boolean;
  };
  setWorkspaceSearchOptions: (
    options: Partial<{
      caseSensitive: boolean;
      wholeWord: boolean;
      regex: boolean;
    }>,
  ) => void;

  // File system
  currentFolder: string | null;
  setCurrentFolder: (path: string | null) => void;
  fileTree: FileEntry[];
  setFileTree: (tree: FileEntry[]) => void;
  reorderFileTree: (parentPath: string | null, fromIndex: number, toIndex: number) => void;

  // Community languages (loaded from the sync folder's locales/ dir)
  communityLanguages: import("../lib/community-locales").CommunityLanguage[];
  setCommunityLanguages: (langs: import("../lib/community-locales").CommunityLanguage[]) => void;

  // Binder Project
  activeProjectDir: string | null;
  projectManifest: import("../lib/binder").BinderManifest | null;
  openProject: (dir: string, manifest: import("../lib/binder").BinderManifest) => Promise<void>;
  updateVariable: (key: string, value: string) => void;
  deleteVariable: (key: string) => void;

  // ── Tabs (backward-compat: proxied from panes[activePaneIndex]) ──
  tabs: Tab[];
  activeTabId: string | null;
  switchTab: (tabId: string) => void;
  /** Closes the tab, and every preview tab rendering it. */
  closeTab: (tabId: string) => void;
  safeCloseTab: (tabId: string) => Promise<void>;
  closeOtherTabs: (tabId: string) => void;
  reorderTabs: (fromIndex: number, toIndex: number) => void;

  // ── Split View ────────────────────────────────────────
  splitMode: SplitMode;
  panes: [PaneState, PaneState];
  activePaneIndex: 0 | 1;
  splitRatio: number;
  editorsByPane: [Editor | null, Editor | null];
  toggleSplit: () => void;
  closeSplit: () => void;
  toggleSplitOrientation: () => void;
  /** Puts each pane's tabs in the other pane: left and right (or top and bottom) trade places. */
  swapPanes: () => void;
  setActivePaneIndex: (index: 0 | 1) => void;
  setSplitRatio: (ratio: number) => void;
  setEditorForPane: (paneIndex: 0 | 1, editor: Editor | null) => void;
  /**
   * Patches the tab the pane shows now. After an `await` that may be another
   * one: what follows a tab through time uses `updateTab`.
   */
  updateActiveTabInPane: (
    paneIndex: 0 | 1,
    patch: Partial<Tab>,
    options?: { syncMatchingPath?: boolean },
  ) => void;
  /**
   * Patches one tab, found by id in either pane, and with `syncMatchingPath`
   * its twins too. A tab that has been closed is simply skipped.
   */
  updateTab: (tabId: string, patch: Partial<Tab>, options?: { syncMatchingPath?: boolean }) => void;
  /**
   * `tabId` was saved under another name, `patch.path`: an untitled document takes it in both
   * panes, a saved one leaves its twin on the old file. Whoever had the new path open sees
   * the file that was written over it; unsaved edits become an untitled document, because no
   * file has them any more.
   */
  savedAs: (tabId: string, patch: Partial<Tab> & { path: string }) => void;
  /**
   * Writes the editor's HTML into one tab, found by id in either pane (it may
   * no longer be the active one when a deferred write lands), and into every
   * tab of the same kind open on the same file. A tab that has been closed is
   * simply skipped.
   */
  updateTabContent: (tabId: string, content: string) => void;
  openFileInPane: (path: string, paneIndex: 0 | 1) => Promise<void>;
  moveTabToOtherPane: (tabId: string) => void;
  /**
   * Shows `tabId` of pane `from` in the other pane too, as the same document:
   * switches to its twin there if there is one, otherwise adds a linked copy.
   * Returns whether the twin was already open.
   */
  openTwinInOtherPane: (tabId: string, from: 0 | 1) => boolean;
  getPaneTabs: (paneIndex: 0 | 1) => Tab[];
  getPaneActiveTabId: (paneIndex: 0 | 1) => string | null;
  switchTabInPane: (tabId: string, paneIndex: 0 | 1) => void;
  closeTabInPane: (tabId: string, paneIndex: 0 | 1) => void;
  reorderTabsInPane: (fromIndex: number, toIndex: number, paneIndex: 0 | 1) => void;
  renameTabPath: (oldPath: string, newPath: string) => void;
  /**
   * `path`, a file or a folder, went to the trash: its tabs close. The ones
   * with unsaved changes go on as untitled documents, because no file has them,
   * and the next autosave would make the file again. Cards write their file by
   * themselves: without one they would have nowhere to go, so they stay.
   */
  closeDeletedTabs: (path: string) => void;
  /** Takes a file, or what was in a folder, that is no more there out of the recent and the pinned ones. */
  forgetFiles: (path: string) => void;

  // Derived from active tab (backward-compatible)
  currentFile: string | null;
  setCurrentFile: (path: string | null) => void;
  fileContent: string | null;
  setFileContent: (content: string | null) => void;
  isUnsaved: boolean;
  setUnsaved: (unsaved: boolean) => void;

  // Editor reference
  editor: Editor | null;
  setEditor: (editor: Editor | null) => void;

  // File operations
  openFile: (path: string) => Promise<void>;
  /** Opens a blank sheet. */
  newFile: () => void;
  /** Opens an untitled document with this text already in it: a template, an import, a backup. */
  newDocument: (content: string, title?: string, parsedDoc?: Tab["parsedDoc"]) => void;
  /**
   * Re-reads a file from disk and replaces the content of every tab bound to
   * that path (both panes). Used when an external change is detected.
   * Skips image and card-mode tabs. Returns whether it replaced the text: a
   * document without unsaved edits that gets some while the file is being read
   * keeps them, still behind the disk, so the next check asks what to do.
   */
  reloadTabFromDisk: (path: string) => Promise<boolean>;
  /** Stats the file and records its mtime on every tab bound to that path. */
  refreshTabMtime: (path: string) => Promise<void>;

  /**
   * `true` while the previous session is being restored at startup —
   * the main area shows nothing instead of flashing the Start Screen.
   */
  sessionRestoring: boolean;
  setSessionRestoring: (restoring: boolean) => void;

  // Document title (derived from active tab)
  documentTitle: string;

  // Settings dialog (in-window fallback when the native window can't open)
  settingsOpen: boolean;
  setSettingsOpen: (open: boolean) => void;
  settingsInitialTab: SettingsTabId | null;
  setSettingsInitialTab: (tab: SettingsTabId | null) => void;

  // What's New dialog (transient; not persisted)
  whatsNewOpen: boolean;
  setWhatsNewOpen: (open: boolean) => void;

  // Pending update banner (transient; not persisted)
  pendingUpdate: { version: string } | null;
  setPendingUpdate: (update: { version: string } | null) => void;

  // Window info
  windowLabel: string;

  // Keyboard shortcuts panel
  shortcutsOpen: boolean;
  setShortcutsOpen: (open: boolean) => void;

  // Keybindings (custom keyboard shortcuts — separate from settings)
  keybindings: KeybindingsMap;
  setKeybindings: (keybindings: KeybindingsMap) => void;
  updateKeybinding: (actionId: ActionId, combo: string) => void;
  resetKeybinding: (actionId: ActionId) => void;
  resetAllKeybindings: () => void;

  // Snippets (text expansion — separate from settings)
  snippets: SnippetsList;
  setSnippets: (snippets: SnippetsList) => void;
  addSnippet: (snippet: SnippetsList[number]) => void;
  updateSnippet: (id: string, patch: Partial<SnippetsList[number]>) => void;
  removeSnippet: (id: string) => void;

  // Writing statistics (persisted to writing-stats.json)
  writingStats: WritingStats;
  setWritingStats: (stats: WritingStats) => void;
  updateWritingStats: (updater: (stats: WritingStats) => WritingStats) => void;

  // Save state indicator
  saveState: "idle" | "saving" | "saved";
  setSaveState: (state: "idle" | "saving" | "saved") => void;

  // Import state indicator
  importState: "idle" | "importing";
  setImportState: (state: "idle" | "importing") => void;

  // Typewriter settings setters
  setTypewriterPosition: (position: number) => void;
  setTypewriterScrollOnClick: (enabled: boolean) => void;
  setFocusModeOpacity: (opacity: number) => void;
  setFocusModeScope: (scope: FocusModeScope) => void;
  setSpellcheckLanguage: (lang: SpellcheckLanguage) => void;

  // Writing modes
  typewriterMode: boolean;
  toggleTypewriterMode: () => void;
  focusMode: boolean;
  toggleFocusMode: () => void;
  dialogueFocus: boolean;
  toggleDialogueFocus: () => void;
  distractionFree: boolean;
  toggleDistractionFree: () => void;
  setWritingMode: (mode: "normal" | "focus" | "dialogue" | "distraction") => void;

  // Card Mode
  activeCardSettings: CardSettings | null;
  setActiveCardSettings: (settings: CardSettings | null) => void;
  presenterMode: boolean;
  setPresenterMode: (value: boolean) => void;
  /** Toggle card mode for the active tab. Pass the live editor for fresh HTML. */
  toggleCardMode: () => void;
  cardPresets: CardPreset[];
  setCardPresets: (presets: CardPreset[]) => void;
  addCardPreset: (preset: CardPreset) => void;
  removeCardPreset: (id: string) => void;
  updateCardPreset: (id: string, preset: Partial<CardPreset>) => void;

  // Compile Dialog
  compileDialogOpen: boolean;
  setCompileDialogOpen: (open: boolean) => void;

  // Image Insert Dialog (slash-command driven: insert from URL / placeholder)
  imageInsertDialogMode: "url" | "placeholder" | null;
  setImageInsertDialogMode: (mode: "url" | "placeholder" | null) => void;

  // Transient UI requests (nonce-based) — consumed by TipTapEditor
  findRequest: { nonce: number; showReplace: boolean } | null;
  goToLineRequest: { nonce: number } | null;
  thesaurusRequest: { nonce: number } | null;
  requestFind: (showReplace?: boolean) => void;
  requestGoToLine: () => void;
  requestThesaurus: () => void;

  // Command palette (global; mounted at App level)
  commandPaletteVisible: boolean;
  setCommandPaletteVisible: (visible: boolean) => void;
  commandPaletteInitialQuery: string;
  setCommandPaletteInitialQuery: (query: string) => void;

  // Outline scroll-spy
  activeHeadingId: string | null;
  setActiveHeadingId: (id: string | null) => void;
}

const DEFAULT_SETTINGS: AppSettings = {
  themeMode: "auto",
  skipStartScreen: false,
  recentFiles: [],
  pinnedFiles: [],
  fontSize: 18,
  editorZoom: 1,
  spellcheck: true,
  fontFamily: "Literata",
  lineHeight: "normal",
  headingSpacing: "normal",
  paragraphSpacing: "normal",
  listSpacing: "normal",
  listItemSpacing: "normal",
  editorWidth: "normal",
  paragraphIndent: "none",
  accentColor: "blue",
  smartTypography: true,
  autoCloseBrackets: false,
  thesaurusAdaptForm: true,
  dailyWordGoal: 0,
  autoSaveInterval: 2000,
  restoreSession: true,
  backupFolder: "",
  versionHistory: true,
  backupInterval: 300000,
  vaultFolder: "",
  configLocation: "app",
  syncFolder: "",
  syncPromptDismissed: false,
  syncFolderMigrated: false,
  language: "it",

  exportPdfMargins: "normal",
  exportPdfFontSizePt: 11,
  exportPdfLineSpacing: "onePointFive",
  exportDocxStyle: "classic",

  pomodoroWorkDuration: 25,
  pomodoroShortBreakDuration: 5,
  pomodoroLongBreakDuration: 15,
  pomodoroSessionsUntilLongBreak: 4,

  typingSound: "none",
  ambientMix: defaultAmbientMix(),
  ambientPlaying: false,
  ambientMixes: [],
  typingVolume: 0.5,
  ambientVolume: 0.3,

  typewriterPosition: 0.5,
  typewriterScrollOnClick: false,
  focusModeOpacity: 0.25,
  focusModeScope: "paragraph",
  spellcheckLanguage: "en",
  sidebarWidth: 260,
  sidebarFileView: "tree" as const,
  mermaidSplitView: false,
  markdownPreviewScrollSync: true,
  distractionFreeBackground: "default",
  distractionFreeFontSize: 20,
  distractionFreeWidth: 720,

  themeSchedule: {
    enabled: false,
    darkFrom: "20:00",
    darkTo: "07:00",
  },
  recentFilesLimit: 5,

  updateChannel: "stable",
  lastSeenVersion: null,

  welcomeSeen: false,
};

// ── Helper: update active tab fields ─────────────────────
function updateActiveTab(
  state: { tabs: Tab[]; activeTabId: string | null; panes: [PaneState, PaneState]; activePaneIndex: 0 | 1 },
  patch: Partial<Tab>,
) {
  const pi = state.activePaneIndex;
  const pane = state.panes[pi];
  const updatedTabs = pane.tabs.map((t) =>
    t.id === pane.activeTabId ? { ...t, ...patch } : t
  );
  const newPanes = [...state.panes] as [PaneState, PaneState];
  newPanes[pi] = { ...newPanes[pi], tabs: updatedTabs };
  return {
    tabs: updatedTabs,
    panes: newPanes,
  };
}

/**
 * Whether `tab` is a twin of `source`: the same file and the same kind. A code
 * or card tab and its rich-text or preview twin keep their own text. Unsaved tabs all
 * share the NEW_FILE path, so two of them are twins only through `twinKey`.
 */
export function sharesFileWith(tab: Tab, source: Tab): boolean {
  const sameKind = (tab.kind ?? null) === (source.kind ?? null) && (tab.isCardMode ?? false) === (source.isCardMode ?? false);
  return sameKind && isSameDocument(tab, source);
}

/**
 * Whether two tabs, of any kind, show the same document: the same file, or,
 * for untitled documents (which all share the NEW_FILE path), the same twinKey.
 */
export function isSameDocument(tab: Tab, other: Tab): boolean {
  if (tab.path !== other.path) return false;
  if (other.path !== NEW_FILE) return true;
  return other.twinKey !== undefined && tab.twinKey === other.twinKey;
}

/** The compatibility fields, which mirror the active tab of the active pane. */
export function mirrorActivePane(panes: [PaneState, PaneState], activePaneIndex: 0 | 1): Partial<AppState> {
  const pane = panes[activePaneIndex];
  const active = pane.tabs.find((t) => t.id === pane.activeTabId);
  return {
    panes,
    activePaneIndex,
    tabs: pane.tabs,
    activeTabId: pane.activeTabId,
    currentFile: active?.path ?? null,
    fileContent: active?.content ?? null,
    isUnsaved: active?.isUnsaved ?? false,
    documentTitle: active?.title ?? "Lettera",
  };
}

/**
 * The rich-text tab a code tab becomes when its preview ends, as leaving the
 * preview mode makes it. Unsaved text stays unsaved, so the rich tab saves it.
 */
export function richTabFromCode(code: Tab): Tab {
  return {
    id: generateTabId(),
    path: code.path,
    title: code.title,
    isUnsaved: code.isUnsaved,
    lastKnownMtime: code.lastKnownMtime,
    twinKey: code.twinKey,
    ...markdownToRichTab(code.content, code.path),
  };
}

/**
 * `after`, once the previews that `before` had and `after` lost are gone: the
 * code tab each one rendered goes back to rich text. A saved file with unsaved
 * edits stays code: its text would be rewritten through HTML, and closing
 * cannot save it (leaving the preview from the toolbar does). An untitled
 * document never had a file. `replaced` maps the old id of each changed tab to
 * its new id; with nothing to change, `after` comes back as it is.
 */
function endRemovedPreviews(
  before: [PaneState, PaneState],
  after: [PaneState, PaneState],
): { panes: [PaneState, PaneState]; replaced: Map<string, string> } {
  const left = new Set(after.flatMap((pane) => pane.tabs.map((t) => t.id)));
  const sourceIds = new Set<string>();
  for (const pane of before) {
    for (const t of pane.tabs) {
      if (isPreviewTab(t) && t.previewSourceId && !left.has(t.id)) sourceIds.add(t.previewSourceId);
    }
  }
  const replaced = new Map<string, string>();
  const rich = new Map<string, Tab>();
  for (const pane of after) {
    for (const tab of pane.tabs) {
      if (!sourceIds.has(tab.id) || !isCodeTab(tab) || (tab.isUnsaved && tab.path !== NEW_FILE)) continue;
      const next = richTabFromCode(tab);
      rich.set(tab.id, next);
      replaced.set(tab.id, next.id);
    }
  }
  if (rich.size === 0) return { panes: after, replaced };

  const swap = (pane: PaneState): PaneState => ({
    tabs: pane.tabs.map((t) => rich.get(t.id) ?? t),
    activeTabId: (pane.activeTabId && replaced.get(pane.activeTabId)) ?? pane.activeTabId,
  });
  return { panes: [swap(after[0]), swap(after[1])], replaced };
}

/**
 * Removes one tab from whichever pane holds it, and closes the split when that
 * leaves a pane empty. closeTab runs it for the tab and then for its previews.
 */
function closeOneTab(
  tabId: string,
  get: () => AppState,
  set: (partial: Partial<AppState>) => void,
): void {
  const state = get();

  // Find which pane index (0 or 1) contains the tab
  let pi: 0 | 1 = state.activePaneIndex;
  let idx = state.panes[pi].tabs.findIndex((t) => t.id === tabId);
  if (idx === -1) {
    const otherPi = pi === 0 ? 1 : 0;
    const otherIdx = state.panes[otherPi].tabs.findIndex((t) => t.id === tabId);
    if (otherIdx !== -1) {
      pi = otherPi;
      idx = otherIdx;
    } else {
      return; // Not found anywhere
    }
  }

  const pane = state.panes[pi];
  const newTabs = pane.tabs.filter((t) => t.id !== tabId);
  const newPanes = [...state.panes] as [PaneState, PaneState];

  if (newTabs.length === 0) {
    newPanes[pi] = { tabs: [], activeTabId: null };

    // If split pane mode is active, close the split and keep the other pane
    if (state.splitMode !== "none") {
      const remainingPi: 0 | 1 = pi === 0 ? 1 : 0;
      const remainingPane = state.panes[remainingPi];
      set({
        splitMode: "none",
        ...mirrorActivePane([remainingPane, { tabs: [], activeTabId: null }], 0),
      });
      return;
    }

    set(mirrorActivePane(newPanes, state.activePaneIndex));
    return;
  }

  if (pane.activeTabId === tabId) {
    const newIdx = Math.min(idx, newTabs.length - 1);
    const newActive = newTabs[newIdx]!;
    newPanes[pi] = { tabs: newTabs, activeTabId: newActive.id };
  } else {
    newPanes[pi] = { tabs: newTabs, activeTabId: pane.activeTabId };
  }
  set(pi === state.activePaneIndex ? mirrorActivePane(newPanes, pi) : { panes: newPanes });
}

/** `tab` as an untitled document: no file has what is in it any more. */
function withoutFile(tab: Tab, twinKey: string): Tab {
  // A script keeps its whole name: what it is called says what it is.
  const isScript = tab.kind === "code" && tab.codeLanguage !== "markdown" && tab.path !== NEW_FILE;
  const title = isScript ? getFileName(tab.path) : tab.title;
  return { ...tab, path: NEW_FILE, title, twinKey, lastKnownMtime: undefined };
}

function getMovedTabPath(path: string, oldPath: string, newPath: string): string {
  if (path === oldPath) return newPath;
  if (oldPath === NEW_FILE) return path;

  const sep = getPathSeparator(oldPath);
  const oldPrefix = `${oldPath}${sep}`;
  if (!path.startsWith(oldPrefix)) return path;

  const newPrefix = newPath.endsWith("/") || newPath.endsWith("\\") ? newPath : `${newPath}${sep}`;
  return `${newPrefix}${path.slice(oldPrefix.length)}`;
}

/**
 * The synthesized typing sounds ("typewriter", "mechanical", "click") were
 * replaced by recorded packs, and the Topre pack was dropped later. A settings
 * file written before that still names one of them, which would otherwise
 * leave the user with a sound that no longer exists — silence, and no button
 * selected in Settings. Topre, a tactile switch, becomes the other tactile one.
 */
function migrateTypingSound(settings: Partial<AppSettings>): Partial<AppSettings> {
  const sound = settings.typingSound as string | undefined;
  if (sound === undefined || sound === "none" || (TYPING_SOUNDS as readonly string[]).includes(sound)) {
    return settings;
  }
  return { ...settings, typingSound: sound === "topre" ? "cherry-mx-brown" : "cherrymx" };
}

/**
 * Brings the ambient settings to the mixer: a file from before the mixer has
 * a single `ambientSound`, which becomes its channel (see
 * `migrateLegacyAmbientSound`); a file with a mix gets it normalized. The old
 * field is dropped either way, so it is never written back.
 */
function migrateSoundSettings(settings: Partial<AppSettings>): Partial<AppSettings> {
  const { ambientSound: legacy, ...rest } = migrateTypingSound(settings) as Partial<AppSettings> & {
    ambientSound?: unknown;
  };
  const out: Partial<AppSettings> = { ...rest };
  if ("ambientMix" in rest) {
    out.ambientMix = normalizeAmbientMix(rest.ambientMix);
  } else if (legacy !== undefined) {
    const { mix, playing } = migrateLegacyAmbientSound(legacy);
    out.ambientMix = mix;
    out.ambientPlaying = playing;
  }
  if ("ambientPlaying" in rest) out.ambientPlaying = rest.ambientPlaying === true;
  if ("ambientMixes" in rest) out.ambientMixes = normalizeSavedMixes(rest.ambientMixes);
  return out;
}

/** Settings read from a file, which may be of any earlier version. */
function migrateSettingsFile(settings: Partial<AppSettings>): Partial<AppSettings> {
  // Drop the retired onboarding-tour flag instead of carrying it into every
  // future save. It must never be confused with `welcomeSeen`: upgrading
  // users have it set to `true` and still get the Welcome window once.
  const { onboardingSeen: _retired, ...rest } = settings as Partial<AppSettings> & {
    onboardingSeen?: boolean;
  };
  void _retired;
  return migrateSoundSettings(rest);
}

/** What a reset or an import leaves alone: the user's recent and pinned files, and where things are on this machine. */
function notPreferences(settings: AppSettings) {
  return {
    recentFiles: settings.recentFiles,
    pinnedFiles: settings.pinnedFiles,
    ...machineLocalSettings(settings),
  };
}

export const useAppStore = create<AppState>()(subscribeWithSelector((set, get) => ({
  // Settings
  settings: DEFAULT_SETTINGS,
  setThemeMode: (mode) =>
    set((state) => ({
      settings: { ...state.settings, themeMode: mode },
    })),
  setSkipStartScreen: (skip) => {
    safeSetLocalStorage("lettera_skip_start_screen", String(skip));
    set((state) => ({
      settings: { ...state.settings, skipStartScreen: skip },
    }));
  },
  setFontSize: (size) =>
    set((state) => ({
      settings: { ...state.settings, fontSize: Math.max(12, Math.min(28, size)) },
    })),
  setEditorZoom: (zoom) =>
    set((state) => {
      // Clamp to [0.75, 1.5] and snap to 0.05 increments to keep the settings
      // slider and keyboard shortcuts stable without floating-point drift.
      const clamped = Math.max(0.75, Math.min(1.5, zoom));
      const snapped = Math.round(clamped * 20) / 20;
      return { settings: { ...state.settings, editorZoom: snapped } };
    }),
  resetEditorZoom: () =>
    set((state) => ({ settings: { ...state.settings, editorZoom: 1 } })),
  setSpellcheck: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, spellcheck: enabled },
    })),
  setFontFamily: (family) =>
    set((state) => ({
      settings: { ...state.settings, fontFamily: family },
    })),
  setLineHeight: (height) =>
    set((state) => ({
      settings: { ...state.settings, lineHeight: height },
    })),
  setHeadingSpacing: (scale) =>
    set((state) => ({
      settings: { ...state.settings, headingSpacing: scale },
    })),
  setParagraphSpacing: (scale) =>
    set((state) => ({
      settings: { ...state.settings, paragraphSpacing: scale },
    })),
  setListSpacing: (scale) =>
    set((state) => ({
      settings: { ...state.settings, listSpacing: scale },
    })),
  setListItemSpacing: (scale) =>
    set((state) => ({
      settings: { ...state.settings, listItemSpacing: scale },
    })),
  setEditorWidth: (width) =>
    set((state) => ({
      settings: { ...state.settings, editorWidth: width },
    })),
  setParagraphIndent: (indent) =>
    set((state) => ({
      settings: { ...state.settings, paragraphIndent: indent },
    })),
  setAccentColor: (color) =>
    set((state) => ({
      settings: { ...state.settings, accentColor: color },
    })),
  setSmartTypography: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, smartTypography: enabled },
    })),
  setAutoCloseBrackets: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, autoCloseBrackets: enabled },
    })),
  setThesaurusAdaptForm: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, thesaurusAdaptForm: enabled },
    })),
  setMermaidSplitView: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, mermaidSplitView: enabled },
    })),
  setMarkdownPreviewScrollSync: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, markdownPreviewScrollSync: enabled },
    })),
  setDailyWordGoal: (goal) =>
    set((state) => ({
      settings: { ...state.settings, dailyWordGoal: goal },
    })),
  setAutoSaveInterval: (ms) =>
    set((state) => ({
      settings: { ...state.settings, autoSaveInterval: ms },
    })),
  setRestoreSession: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, restoreSession: enabled },
    })),
  setBackupFolder: (path) =>
    set((state) => ({
      settings: { ...state.settings, backupFolder: path },
    })),
  setBackupInterval: (ms) =>
    set((state) => ({
      settings: { ...state.settings, backupInterval: ms },
    })),
  setVersionHistory: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, versionHistory: enabled },
    })),
  setVaultFolder: (path) =>
    set((state) => ({
      settings: { ...state.settings, vaultFolder: path },
    })),
  setConfigLocation: (location) =>
    set((state) => ({
      settings: { ...state.settings, configLocation: location },
    })),
  setSyncFolder: (path) =>
    set((state) => ({
      settings: { ...state.settings, syncFolder: path },
    })),
  setSyncPromptDismissed: (dismissed) =>
    set((state) => ({
      settings: { ...state.settings, syncPromptDismissed: dismissed },
    })),
  setSyncFolderMigrated: (migrated) =>
    set((state) => ({
      settings: { ...state.settings, syncFolderMigrated: migrated },
    })),
  setLanguage: (lang) => {
    set((state) => ({
      settings: { ...state.settings, language: lang },
    }));
    i18n.changeLanguage(lang);
  },
  setExportPdfMargins: (margins) =>
    set((state) => ({
      settings: { ...state.settings, exportPdfMargins: margins },
    })),
  setExportPdfFontSizePt: (fontSizePt) =>
    set((state) => ({
      settings: {
        ...state.settings,
        exportPdfFontSizePt: Math.max(10, Math.min(14, fontSizePt)),
      },
    })),
  setExportPdfLineSpacing: (lineSpacing) =>
    set((state) => ({
      settings: { ...state.settings, exportPdfLineSpacing: lineSpacing },
    })),
  setExportDocxStyle: (style) =>
    set((state) => ({
      settings: { ...state.settings, exportDocxStyle: style },
    })),

  setPomodoroWorkDuration: (duration) =>
    set((state) => ({ settings: { ...state.settings, pomodoroWorkDuration: duration } })),
  setPomodoroShortBreakDuration: (duration) =>
    set((state) => ({ settings: { ...state.settings, pomodoroShortBreakDuration: duration } })),
  setPomodoroLongBreakDuration: (duration) =>
    set((state) => ({ settings: { ...state.settings, pomodoroLongBreakDuration: duration } })),
  setPomodoroSessionsUntilLongBreak: (sessions) =>
    set((state) => ({ settings: { ...state.settings, pomodoroSessionsUntilLongBreak: sessions } })),

  togglePinnedFile: (path) =>
    set((state) => {
      const isPinned = state.settings.pinnedFiles.includes(path);
      const nextPinned = isPinned
        ? state.settings.pinnedFiles.filter((p) => p !== path)
        : [...state.settings.pinnedFiles, path];
      return { settings: { ...state.settings, pinnedFiles: nextPinned } };
    }),

  setTypingSound: (sound: AppSettings["typingSound"]) =>
    set((state) => ({ settings: { ...state.settings, typingSound: sound } })),
  setAmbientChannel: (id, patch) =>
    set((state) => ({
      settings: {
        ...state.settings,
        ambientMix: { ...state.settings.ambientMix, [id]: { ...state.settings.ambientMix[id], ...patch } },
      },
    })),
  setAmbientPlaying: (playing) =>
    set((state) => ({ settings: { ...state.settings, ambientPlaying: playing } })),
  toggleAmbientPlaying: () =>
    set((state) => ({ settings: { ...state.settings, ambientPlaying: !state.settings.ambientPlaying } })),
  saveAmbientMix: (name) => {
    const { ambientMix, ambientMixes } = get().settings;
    if (ambientMixes.length >= MAX_SAVED_MIXES) return "limit";
    if (!Object.values(ambientMix).some((c) => c.on)) return "nothingOn";
    const error = validateMixName(name, ambientMixes);
    if (error) return error;
    const mix = createSavedMix(name, ambientMix);
    set((state) => ({ settings: { ...state.settings, ambientMixes: [...state.settings.ambientMixes, mix] } }));
    return null;
  },
  applyAmbientMix: (id) =>
    set((state) => {
      const saved = state.settings.ambientMixes.find((m) => m.id === id);
      if (!saved) return {};
      return {
        settings: {
          ...state.settings,
          ambientMix: applySavedMix(state.settings.ambientMix, saved),
          ambientPlaying: true,
        },
      };
    }),
  renameAmbientMix: (id, name) => {
    const { ambientMixes } = get().settings;
    const error = validateMixName(name, ambientMixes, id);
    if (error) return error;
    set((state) => ({
      settings: {
        ...state.settings,
        ambientMixes: state.settings.ambientMixes.map((m) => (m.id === id ? { ...m, name: name.trim() } : m)),
      },
    }));
    return null;
  },
  deleteAmbientMix: (id) => {
    const { ambientMixes } = get().settings;
    const index = ambientMixes.findIndex((m) => m.id === id);
    if (index < 0) return null;
    const mix = ambientMixes[index]!;
    set((state) => ({
      settings: { ...state.settings, ambientMixes: state.settings.ambientMixes.filter((m) => m.id !== id) },
    }));
    return { mix, index };
  },
  restoreAmbientMix: (mix, index) =>
    set((state) => {
      const list = state.settings.ambientMixes.filter((m) => m.id !== mix.id);
      if (list.length >= MAX_SAVED_MIXES) return {};
      list.splice(Math.min(index, list.length), 0, mix);
      return { settings: { ...state.settings, ambientMixes: list } };
    }),
  setTypingVolume: (volume: number) =>
    set((state) => ({ settings: { ...state.settings, typingVolume: volume } })),
  setAmbientVolume: (volume: number) =>
    set((state) => ({ settings: { ...state.settings, ambientVolume: volume } })),

  setDistractionFreeBackground: (bg: DistractionFreeBackground) =>
    set((state) => ({ settings: { ...state.settings, distractionFreeBackground: bg } })),

  setDistractionFreeFontSize: (size: number) =>
    set((state) => ({
      settings: {
        ...state.settings,
        distractionFreeFontSize: Math.max(14, Math.min(36, size)),
      },
    })),
  setDistractionFreeWidth: (width: number) =>
    set((state) => ({
      settings: {
        ...state.settings,
        distractionFreeWidth: Math.max(500, Math.min(1200, width)),
      },
    })),
  setThemeSchedule: (patch) =>
    set((state) => ({
      settings: {
        ...state.settings,
        themeSchedule: { ...state.settings.themeSchedule, ...patch },
      },
    })),
  setRecentFilesLimit: (limit) =>
    set((state) => {
      const clamped = Math.max(1, Math.min(20, Math.round(limit)));
      return {
        settings: {
          ...state.settings,
          recentFilesLimit: clamped,
          recentFiles: state.settings.recentFiles.slice(0, clamped),
        },
      };
    }),
  setUpdateChannel: (channel) =>
    set((state) => ({
      settings: { ...state.settings, updateChannel: channel },
    })),
  setLastSeenVersion: (version) =>
    set((state) => ({
      settings: { ...state.settings, lastSeenVersion: version },
    })),
  setWelcomeSeen: (seen) =>
    set((state) => ({
      settings: { ...state.settings, welcomeSeen: seen },
    })),

  addRecentFile: (file) =>
    set((state) => {
      const filtered = state.settings.recentFiles.filter(
        (f) => f.path !== file.path
      );
      const limit = state.settings.recentFilesLimit ?? 5;
      return {
        settings: {
          ...state.settings,
          recentFiles: [file, ...filtered].slice(0, limit),
        },
      };
    }),
  loadSettings: (settings) => {
    if (settings.skipStartScreen !== undefined) {
      safeSetLocalStorage("lettera_skip_start_screen", String(settings.skipStartScreen));
    }
    const migrated = migrateSettingsFile(settings);
    set((state) => ({
      settings: { ...state.settings, ...migrated },
    }));
  },
  syncSettings: (settings) => {
    if (settings.skipStartScreen !== undefined) {
      safeSetLocalStorage("lettera_skip_start_screen", String(settings.skipStartScreen));
    }
    const migrated = migrateSoundSettings(settings);
    set((state) => ({
      settings: { ...state.settings, ...migrated },
    }));
  },

  resetSettings: () =>
    set((state) => ({
      settings: {
        ...DEFAULT_SETTINGS,
        ...notPreferences(state.settings),
      },
    })),
  importSettings: (incoming) =>
    set((state) => {
      // A file from before the mixer, or with a sound that is gone, is
      // brought up to date like the ones read at startup.
      const safe = migrateSettingsFile(incoming);
      const merged: AppSettings = {
        ...DEFAULT_SETTINGS,
        ...safe,
        // An export from another computer names a vault that is not here, and
        // one from before the vault would bring back the retired cloud folder,
        // whose import would then count the writing stats twice.
        ...notPreferences(state.settings),
        // deep-merge nested objects
        themeSchedule: {
          ...DEFAULT_SETTINGS.themeSchedule,
          ...(safe.themeSchedule ?? {}),
        },
      };
      return { settings: merged };
    }),

  // Sidebar
  sidebarOpen: false,
  toggleSidebar: () => set((state) => ({ sidebarOpen: !state.sidebarOpen })),
  setSidebarOpen: (open) => set({ sidebarOpen: open }),
  setSidebarWidth: (width) =>
    set((state) => ({
      settings: {
        ...state.settings,
        sidebarWidth: Math.max(160, Math.min(600, width)),
      },
    })),
  setSidebarFileView: (view) =>
    set((state) => ({
      settings: { ...state.settings, sidebarFileView: view },
    })),
  sidebarActiveTab: "files",
  setSidebarActiveTab: (tab) => set({ sidebarActiveTab: tab }),

  workspaceSearchQuery: "",
  setWorkspaceSearchQuery: (query) => set({ workspaceSearchQuery: query }),
  workspaceSearchOptions: {
    caseSensitive: false,
    wholeWord: false,
    regex: false,
  },
  setWorkspaceSearchOptions: (options) =>
    set((s) => ({
      workspaceSearchOptions: { ...s.workspaceSearchOptions, ...options },
    })),

  // File system
  currentFolder: null,
  // A folder outside the open project closes it: the sidebar no longer shows its chapters.
  setCurrentFolder: (path) =>
    set((state) =>
      state.activeProjectDir &&
      !(path && (normalizeVaultPath(path) === normalizeVaultPath(state.activeProjectDir) || isInsideVault(state.activeProjectDir, path, false)))
        ? { currentFolder: path, activeProjectDir: null, projectManifest: null }
        : { currentFolder: path },
    ),
  fileTree: [],
  setFileTree: (tree) => set({ fileTree: tree }),

  // Community languages
  communityLanguages: [],
  setCommunityLanguages: (langs) => set({ communityLanguages: langs }),

  // Binder Project
  activeProjectDir: null,
  projectManifest: null,
  openProject: async (dir, manifest) => {
    set({ activeProjectDir: dir, projectManifest: manifest });
  },
  updateVariable: (key, value) => {
    set((state) => {
      if (!state.projectManifest) return {};
      const compileConfig = state.projectManifest.compileConfig ?? { ...DEFAULT_COMPILE_CONFIG };
      const variables = { ...compileConfig.variables, [key]: value };
      const newManifest = {
        ...state.projectManifest,
        compileConfig: {
          ...compileConfig,
          variables,
        },
      };

      if (state.activeProjectDir) {
        import("@/lib/binder").then(({ saveProjectManifest }) => {
          saveProjectManifest(state.activeProjectDir!, newManifest).catch((err) =>
            console.error("Failed to auto-save manifest variables:", err)
          );
        });
      }

      return { projectManifest: newManifest };
    });
  },
  deleteVariable: (key) => {
    set((state) => {
      if (!state.projectManifest || !state.projectManifest.compileConfig) return {};
      const compileConfig = state.projectManifest.compileConfig;
      const variables = { ...compileConfig.variables };
      delete variables[key];
      const newManifest = {
        ...state.projectManifest,
        compileConfig: {
          ...compileConfig,
          variables,
        },
      };

      if (state.activeProjectDir) {
        import("@/lib/binder").then(({ saveProjectManifest }) => {
          saveProjectManifest(state.activeProjectDir!, newManifest).catch((err) =>
            console.error("Failed to auto-save manifest variables:", err)
          );
        });
      }

      return { projectManifest: newManifest };
    });
  },
  reorderFileTree: (parentPath, fromIndex, toIndex) => {
    set((state) => {
      if (parentPath === null) {
        // Reorder root-level entries
        const newTree = [...state.fileTree];
        const [moved] = newTree.splice(fromIndex, 1);
        if (!moved) return state;
        newTree.splice(toIndex, 0, moved);
        return { fileTree: newTree };
      }
      // Reorder within a subdirectory
      const reorderIn = (entries: FileEntry[]): FileEntry[] =>
        entries.map((entry) => {
          if (entry.path === parentPath && entry.children) {
            const newChildren = [...entry.children];
            const [moved] = newChildren.splice(fromIndex, 1);
            if (!moved) return entry;
            newChildren.splice(toIndex, 0, moved);
            return { ...entry, children: newChildren };
          }
          if (entry.isDirectory && entry.children) {
            return { ...entry, children: reorderIn(entry.children) };
          }
          return entry;
        });
      return { fileTree: reorderIn(state.fileTree) };
    });
  },

  // ── Tabs (backward-compat: operate on active pane) ──────
  tabs: [],
  activeTabId: null,

  switchTab: (tabId) => {
    const state = get();
    const pi = state.activePaneIndex;
    const tab = state.panes[pi].tabs.find((t) => t.id === tabId);
    if (!tab) return;
    const newPanes = [...state.panes] as [PaneState, PaneState];
    newPanes[pi] = { ...newPanes[pi], activeTabId: tabId };
    set({
      panes: newPanes,
      tabs: newPanes[pi].tabs,
      activeTabId: tabId,
      currentFile: tab.path,
      fileContent: tab.content,
      isUnsaved: tab.isUnsaved,
      documentTitle: tab.title,
    });
  },

  closeTab: (tabId) => {
    flushEditorContent();
    // Preview tabs render this tab, so they close with it, in either pane.
    const before = get().panes;
    const previewIds = before.flatMap((pane) => pane.tabs).filter((t) => t.previewSourceId === tabId).map((t) => t.id);
    closeOneTab(tabId, get, set);
    for (const previewId of previewIds) closeOneTab(previewId, get, set);

    // A closed preview leaves its source behind: that goes back to rich text.
    const state = get();
    const { panes } = endRemovedPreviews(before, state.panes);
    if (panes !== state.panes) set(mirrorActivePane(panes, state.activePaneIndex));
  },

  safeCloseTab: async (tabId) => {
    const state = get();
    let tab: Tab | undefined;
    let inPane = -1;
    for (let i = 0; i < state.panes.length; i++) {
      const found = state.panes[i]!.tabs.find((t) => t.id === tabId);
      if (found) {
        tab = found;
        inPane = i;
        break;
      }
    }
    if (!tab) return;

    const isActive = state.panes[inPane]?.activeTabId === tabId;
    if (tab.isUnsaved && !isDiscardableDraft(tab, state.editor, isActive)) {
      // Cmd+W reaches the store from both the native menu and the editor's own
      // keymap, so without this guard one keystroke stacks two identical
      // dialogs and answering the first leaves the second on screen.
      if (pendingCloseConfirms.has(tabId)) return;
      pendingCloseConfirms.add(tabId);
      try {
        const { ask } = await import("@tauri-apps/plugin-dialog");
        const discard = await ask(
          i18n.t("tabs.unsavedClosePrompt", "This tab has unsaved changes. Close anyway?"),
          {
            title: "Lettera",
            kind: "warning",
            okLabel: i18n.t("tabs.discard", "Discard"),
            cancelLabel: i18n.t("common.cancel", "Cancel"),
          },
        );
        if (!discard) return;
      } catch {
        // Dev mode without Tauri — close anyway
      } finally {
        pendingCloseConfirms.delete(tabId);
      }
    }
    get().closeTab(tabId);
  },

  closeOtherTabs: (tabId) => {
    flushEditorContent();
    const state = get();
    let pi = state.activePaneIndex;
    let found = state.panes[pi].tabs.find((t) => t.id === tabId);
    if (!found) {
      const otherPi = pi === 0 ? 1 : 0;
      found = state.panes[otherPi].tabs.find((t) => t.id === tabId);
      if (!found) return;
      pi = otherPi;
    }
    // A kept preview keeps its source: with the source in the other pane, each pane keeps
    // only its half of the pair; in the same pane the source stays and the preview goes.
    const preview = found;
    const source = isPreviewTab(preview) ? findTabInPanes(state, (t) => t.id === preview.previewSourceId) : null;
    let newPanes = [...state.panes] as [PaneState, PaneState];
    if (source && source.pane !== pi) {
      const keep = new Set([source.tab.id, preview.id]);
      newPanes = state.panes.map((pane) => {
        const tabs = pane.tabs.filter((t) => keep.has(t.id));
        return { tabs, activeTabId: tabs[0]?.id ?? null };
      }) as [PaneState, PaneState];
    } else {
      const tab = source ? source.tab : preview;
      newPanes[pi] = { tabs: [tab], activeTabId: tab.id };
    }
    const { panes } = endRemovedPreviews(state.panes, newPanes);
    set(mirrorActivePane(panes, state.activePaneIndex));
  },

  reorderTabs: (fromIndex, toIndex) => {
    set((state) => {
      const pi = state.activePaneIndex;
      const pane = state.panes[pi];
      const newTabs = [...pane.tabs];
      const [moved] = newTabs.splice(fromIndex, 1);
      if (!moved) return state;
      newTabs.splice(toIndex, 0, moved);
      const newPanes = [...state.panes] as [PaneState, PaneState];
      newPanes[pi] = { ...newPanes[pi], tabs: newTabs };
      return { panes: newPanes, tabs: pi === state.activePaneIndex ? newTabs : state.tabs };
    });
  },

  // ── Split View ────────────────────────────────────────
  splitMode: "none" as SplitMode,
  panes: [
    { tabs: [], activeTabId: null },
    { tabs: [], activeTabId: null },
  ] as [PaneState, PaneState],
  activePaneIndex: 0 as 0 | 1,
  splitRatio: 0.5,
  editorsByPane: [null, null] as [Editor | null, Editor | null],

  toggleSplit: () => {
    flushEditorContent();
    const state = get();
    if (state.splitMode !== "none") {
      // Close split — merge pane 1 into pane 0
      get().closeSplit();
      return;
    }
    // Open split — duplicate active tab into pane 1
    set({ splitMode: "horizontal", panes: [state.panes[0], { tabs: [], activeTabId: null }] });
    if (state.panes[0].activeTabId) get().openTwinInOtherPane(state.panes[0].activeTabId, 0);
  },

  closeSplit: () => {
    flushEditorContent();
    const state = get();
    // Preview tabs exist only beside their code tab, so they go with the split;
    // their code tabs go back to rich text where they can (see endRemovedPreviews).
    const allTabs = [...state.panes[0].tabs, ...state.panes[1].tabs];
    const withoutPreviews = (pane: PaneState): PaneState =>
      pane.tabs.some(isPreviewTab) ? { ...pane, tabs: pane.tabs.filter((t) => !isPreviewTab(t)) } : pane;
    const { panes, replaced } = endRemovedPreviews(state.panes, [withoutPreviews(state.panes[0]), withoutPreviews(state.panes[1])]);
    const pane0Tabs = panes[0].tabs;
    // Merge pane 1 tabs into pane 0, avoiding duplicates of a document. Reuse the
    // existing pane 0 tabs array when there's nothing new to merge (the
    // common case — pane 1 usually just duplicates pane 0's active tab) so
    // every component subscribed to `tabs`/`panes[0].tabs` (sidebar, tab bar,
    // the other pane's same-file sync, autosave) doesn't re-render on a
    // reference change that carries no actual data change.
    // A tab with unsaved edits that no tab of pane 0 has is not a duplicate.
    const uniquePane1Tabs = panes[1].tabs.filter(
      (t) => !pane0Tabs.some((p0) => isSameDocument(t, p0) && (!t.isUnsaved || (p0.isUnsaved && sharesFileWith(t, p0)))),
    );
    const mergedTabs = uniquePane1Tabs.length > 0
      ? [...pane0Tabs, ...uniquePane1Tabs]
      : pane0Tabs;
    // The active tab stays active. When it was a preview, its source takes its place.
    const pane0Active = state.panes[0].activeTabId;
    const activePreview = allTabs.find((t) => t.id === pane0Active && isPreviewTab(t));
    const activeSourceId = activePreview ? activePreview.previewSourceId : pane0Active;
    const wantedId = (activeSourceId && (replaced.get(activeSourceId) ?? activeSourceId)) || null;
    const activeId = mergedTabs.some((t) => t.id === wantedId) ? wantedId : (mergedTabs[0]?.id ?? null);
    const activeTab = mergedTabs.find((t) => t.id === activeId);
    set({
      splitMode: "none",
      panes: [{ tabs: mergedTabs, activeTabId: activeId }, { tabs: [], activeTabId: null }],
      activePaneIndex: 0,
      tabs: mergedTabs,
      activeTabId: activeId,
      currentFile: activeTab?.path ?? null,
      fileContent: activeTab?.content ?? null,
      isUnsaved: activeTab?.isUnsaved ?? false,
      documentTitle: activeTab?.title ?? "Lettera",
    });
  },

  toggleSplitOrientation: () => {
    const state = get();
    if (state.splitMode === "none") return;
    set({ splitMode: state.splitMode === "horizontal" ? "vertical" : "horizontal" });
  },

  swapPanes: () => {
    if (get().splitMode === "none") return;
    flushEditorContent();
    const state = get();
    // The editors stay where they are mounted; the focus follows its tab.
    const activePaneIndex = state.activePaneIndex === 0 ? 1 : 0;
    set({
      ...mirrorActivePane([state.panes[1], state.panes[0]], activePaneIndex),
      editor: state.editorsByPane[activePaneIndex],
      splitRatio: 1 - state.splitRatio,
    });
  },

  setActivePaneIndex: (index) => {
    const state = get();
    const pane = state.panes[index];
    const activeTab = pane.tabs.find((t) => t.id === pane.activeTabId);
    set({
      activePaneIndex: index,
      editor: state.editorsByPane[index],
      tabs: pane.tabs,
      activeTabId: pane.activeTabId,
      currentFile: activeTab?.path ?? null,
      fileContent: activeTab?.content ?? null,
      isUnsaved: activeTab?.isUnsaved ?? false,
      documentTitle: activeTab?.title ?? "Lettera",
    });
  },

  setSplitRatio: (ratio) => set({ splitRatio: Math.max(0.2, Math.min(0.8, ratio)) }),

  setEditorForPane: (paneIndex, editor) => {
    set((state) => {
      const editorsByPane = [...state.editorsByPane] as [Editor | null, Editor | null];
      editorsByPane[paneIndex] = editor;
      return {
        editorsByPane,
        editor: paneIndex === state.activePaneIndex ? editor : state.editor,
      };
    });
  },

  updateActiveTabInPane: (paneIndex, patch, options) => {
    const { activeTabId } = get().panes[paneIndex];
    if (activeTabId) get().updateTab(activeTabId, patch, options);
  },

  updateTab: (tabId, patch, options) => {
    set((state) => {
      const source = findTabInPanes(state, (t) => t.id === tabId)?.tab;
      if (!source) return state;

      const syncTwins = options?.syncMatchingPath === true;
      const newPanes = state.panes.map((pane) => ({
        ...pane,
        tabs: pane.tabs.map((tab) =>
          tab.id === tabId || (syncTwins && sharesFileWith(tab, source)) ? { ...tab, ...patch } : tab,
        ),
      })) as [PaneState, PaneState];
      return mirrorActivePane(newPanes, state.activePaneIndex);
    });
  },

  savedAs: (tabId, patch) => {
    const { path } = patch;
    const source = findTabInPanes(get(), (t) => t.id === tabId)?.tab;
    if (!source) return;
    const isOther = (t: Tab) => t.path === path && source.path !== path;
    const others = new Set(get().panes.flatMap((pane) => pane.tabs.filter(isOther).map((t) => t.id)));
    get().updateTab(tabId, patch, { syncMatchingPath: source.path === NEW_FILE });
    if (others.size === 0) return;

    set((state) => {
      const saved = findTabInPanes(state, (t) => t.id === tabId)?.tab;
      if (!saved) return state;
      // Cards write their file by themselves: without one they would have nowhere to go.
      const edited = (t: Tab) => others.has(t.id) && t.isUnsaved;
      const detached = new Set(state.panes.flatMap((p) => p.tabs.filter((t) => edited(t) && !t.isCardMode).map((t) => t.id)));
      const twinKey = generateTabId();
      const newPanes = state.panes.map((pane) => {
        // One tab for a file in a pane.
        let shown = pane.tabs.find((t) => !others.has(t.id) && isSameDocument(t, saved))?.id;
        let { activeTabId } = pane;
        const tabs = pane.tabs.flatMap((t) => {
          if (detached.has(t.id) || (t.previewSourceId && detached.has(t.previewSourceId))) {
            return [withoutFile(t, twinKey)];
          }
          if (!others.has(t.id) || edited(t)) return [t];
          // A new id: the editor must not show the state it keeps for the old one.
          const copy = shown ? null : { ...saved, id: generateTabId() };
          shown ??= copy!.id;
          if (t.id === activeTabId) activeTabId = shown;
          return copy ? [copy] : [];
        });
        return { ...pane, tabs, activeTabId };
      }) as [PaneState, PaneState];
      return mirrorActivePane(newPanes, state.activePaneIndex);
    });
  },

  updateTabContent: (tabId, content) => {
    set((state) => {
      const source = state.panes.flatMap((pane) => pane.tabs).find((t) => t.id === tabId);
      if (!source) return state;

      const newPanes = state.panes.map((pane) => {
        if (!pane.tabs.some((t) => t.id === tabId || sharesFileWith(t, source))) return pane;
        return {
          ...pane,
          tabs: pane.tabs.map((tab) => (tab.id === tabId || sharesFileWith(tab, source) ? { ...tab, content } : tab)),
        };
      }) as [PaneState, PaneState];

      const activePane = newPanes[state.activePaneIndex];
      const activeTab = activePane.tabs.find((t) => t.id === activePane.activeTabId);
      return {
        panes: newPanes,
        tabs: activePane.tabs,
        fileContent: activeTab?.content ?? null,
      };
    });
  },

  openFileInPane: async (path, paneIndex) => {
    // Check if the file is already open in this pane, now and after the reads
    const openedMeanwhile = () => {
      const existing = get().panes[paneIndex].tabs.find((t) => t.path === path);
      if (existing) get().switchTabInPane(existing.id, paneIndex);
      return !!existing;
    };
    if (openedMeanwhile()) return;

    if (copyEditedTwin(path)) return;

    const name = getFileName(path);
    const folderPath = getFolderPath(path);
    const title = stripExtension(name);

    try {
      await registerTrustedScope(folderPath);

      let content: string;
      let tabFrontmatter: string | undefined;
      let parsedDoc: Tab["parsedDoc"];
      let mtime: number | undefined;
      if (isImageFile(name)) {
        content = `__IMAGE__:${toLocalFileUrl(path)}`;
      } else if ((await resolveOpenKind(path, get().activeProjectDir)) === "code") {
        let fields: Awaited<ReturnType<typeof loadCodeTabFields>>;
        mtime = await mtimeBeforeReading(path);
        try {
          fields = await loadCodeTabFields(path);
        } catch (err) {
          const { toast } = await import("sonner");
          toast.error(codeOpenErrorMessage(err));
          return;
        }
        if (openedMeanwhile()) return;
        const newTab: Tab = { id: generateTabId(), path, title, isUnsaved: false, lastKnownMtime: mtime, ...fields };
        const newPanes = [...get().panes] as [PaneState, PaneState];
        newPanes[paneIndex] = { tabs: [...newPanes[paneIndex].tabs, newTab], activeTabId: newTab.id };
        const update: Partial<AppState> = { panes: newPanes };
        if (paneIndex === get().activePaneIndex) {
          update.tabs = newPanes[paneIndex].tabs;
          update.activeTabId = newTab.id;
          update.currentFile = path;
          update.fileContent = newTab.content;
          update.documentTitle = title;
          update.isUnsaved = false;
        }
        set(update);
        return;
      } else {
        mtime = await mtimeBeforeReading(path);
        const raw = await readFile(path);
        const { isCardModeDocument } = await import("@/components/card-mode/useCardDocument");
        if (isCardModeDocument(raw)) {
          if (openedMeanwhile()) return;
          const newTab: Tab = { id: generateTabId(), path, content: raw, title, isUnsaved: false, isCardMode: true };
          const newPanes = [...get().panes] as [PaneState, PaneState];
          newPanes[paneIndex] = { tabs: [...newPanes[paneIndex].tabs, newTab], activeTabId: newTab.id };
          set({ panes: newPanes });
          if (paneIndex === get().activePaneIndex) {
            set({ tabs: newPanes[paneIndex].tabs, activeTabId: newTab.id, currentFile: path });
          }
          return;
        }
        const { documentFromFile } = await import("@/lib/markdown-rust");
        ({ content, frontmatter: tabFrontmatter, parsedDoc } = await documentFromFile(raw, path));
      }

      if (openedMeanwhile()) return;
      const newTab: Tab = { id: generateTabId(), path, content, parsedDoc, title, isUnsaved: false, lastKnownMtime: mtime, ...(tabFrontmatter ? { frontmatter: tabFrontmatter } : {}) };
      const newPanes = [...get().panes] as [PaneState, PaneState];
      newPanes[paneIndex] = { tabs: [...newPanes[paneIndex].tabs, newTab], activeTabId: newTab.id };
      const update: Partial<AppState> = { panes: newPanes };
      if (paneIndex === get().activePaneIndex) {
        update.tabs = newPanes[paneIndex].tabs;
        update.activeTabId = newTab.id;
        update.currentFile = path;
        update.fileContent = content;
        update.documentTitle = title;
        update.isUnsaved = false;
      }
      set(update);
    } catch (err) {
      console.error("Failed to open file in pane:", err);
    }
  },

  openTwinInOtherPane: (tabId, from) => {
    const state = get();
    const to = from === 0 ? 1 : 0;
    const tab = state.panes[from].tabs.find((t) => t.id === tabId);
    if (!tab) return false;
    const twin = state.panes[to].tabs.find((t) => sharesFileWith(t, tab));
    if (twin) {
      get().switchTabInPane(twin.id, to);
      return true;
    }
    // An unsaved tab has no path to pair it with its copy: a shared key does.
    const linked = tab.path === NEW_FILE && !tab.twinKey ? { ...tab, twinKey: generateTabId() } : tab;
    const copy = { ...linked, id: generateTabId() };
    const newPanes = [...state.panes] as [PaneState, PaneState];
    newPanes[from] = { ...state.panes[from], tabs: state.panes[from].tabs.map((t) => (t === tab ? linked : t)) };
    newPanes[to] = { tabs: [...state.panes[to].tabs, copy], activeTabId: copy.id };
    set(mirrorActivePane(newPanes, state.activePaneIndex));
    return false;
  },

  moveTabToOtherPane: (tabId) => {
    flushEditorContent();
    const state = get();
    if (state.splitMode === "none") return;
    const srcIdx = state.activePaneIndex;
    const dstIdx = srcIdx === 0 ? 1 : 0;
    const srcPane = state.panes[srcIdx];
    const tab = srcPane.tabs.find((t) => t.id === tabId);
    if (!tab) return;

    const newPanes = [...state.panes] as [PaneState, PaneState];
    // Remove from source
    const srcTabs = srcPane.tabs.filter((t) => t.id !== tabId);
    const srcActive = srcPane.activeTabId === tabId
      ? (srcTabs[Math.min(srcPane.tabs.findIndex((t) => t.id === tabId), srcTabs.length - 1)]?.id ?? null)
      : srcPane.activeTabId;
    newPanes[srcIdx] = { tabs: srcTabs, activeTabId: srcActive };
    // Add to destination
    newPanes[dstIdx] = { tabs: [...newPanes[dstIdx].tabs, tab], activeTabId: tab.id };
    const nextActivePaneIndex = srcTabs.length === 0 ? dstIdx : state.activePaneIndex;
    const activePane = newPanes[nextActivePaneIndex];
    const activeTab = activePane.tabs.find((t) => t.id === activePane.activeTabId);
    set({
      panes: newPanes,
      activePaneIndex: nextActivePaneIndex,
      tabs: activePane.tabs,
      activeTabId: activePane.activeTabId,
      currentFile: activeTab?.path ?? null,
      fileContent: activeTab?.content ?? null,
      isUnsaved: activeTab?.isUnsaved ?? false,
      documentTitle: activeTab?.title ?? "Lettera",
    });
  },

  getPaneTabs: (paneIndex) => get().panes[paneIndex].tabs,
  getPaneActiveTabId: (paneIndex) => get().panes[paneIndex].activeTabId,

  switchTabInPane: (tabId, paneIndex) => {
    const state = get();
    const pane = state.panes[paneIndex];
    const tab = pane.tabs.find((t) => t.id === tabId);
    if (!tab) return;
    const newPanes = [...state.panes] as [PaneState, PaneState];
    newPanes[paneIndex] = { ...newPanes[paneIndex], activeTabId: tabId };
    const update: Partial<AppState> = { panes: newPanes };
    if (paneIndex === state.activePaneIndex) {
      update.tabs = newPanes[paneIndex].tabs;
      update.activeTabId = tabId;
      update.currentFile = tab.path;
      update.fileContent = tab.content;
      update.isUnsaved = tab.isUnsaved;
      update.documentTitle = tab.title;
    }
    set(update);
  },

  closeTabInPane: (tabId, paneIndex) => {
    // Set active pane then delegate to closeTab
    const state = get();
    if (state.activePaneIndex !== paneIndex) {
      get().setActivePaneIndex(paneIndex as 0 | 1);
    }
    get().closeTab(tabId);
  },

  reorderTabsInPane: (fromIndex, toIndex, paneIndex) => {
    set((state) => {
      const pane = state.panes[paneIndex];
      const newTabs = [...pane.tabs];
      const [moved] = newTabs.splice(fromIndex, 1);
      if (!moved) return state;
      newTabs.splice(toIndex, 0, moved);
      const newPanes = [...state.panes] as [PaneState, PaneState];
      newPanes[paneIndex] = { ...newPanes[paneIndex], tabs: newTabs };
      return {
        panes: newPanes,
        ...(paneIndex === state.activePaneIndex ? { tabs: newTabs } : {}),
      };
    });
  },

  closeDeletedTabs: (path) => {
    flushEditorContent();
    const isGone = (tab: Tab) => tab.path !== NEW_FILE && getMovedTabPath(tab.path, path, "") !== tab.path;
    const gone = get().panes.flatMap((pane) => pane.tabs).filter(isGone);
    for (const tab of gone) if (!tab.isUnsaved && !tab.previewSourceId) get().closeTab(tab.id);

    // One document for each file, also in two panes.
    const twinKeys = new Map(gone.map((tab) => [tab.path, generateTabId()]));
    set((state) => {
      const panes = state.panes.map((pane) => ({
        ...pane,
        tabs: pane.tabs.map((tab) => (isGone(tab) && !tab.isCardMode ? withoutFile(tab, twinKeys.get(tab.path)!) : tab)),
      })) as [PaneState, PaneState];
      return mirrorActivePane(panes, state.activePaneIndex);
    });
    get().forgetFiles(path);
  },

  forgetFiles: (path) => {
    const isLeft = (file: string) => getMovedTabPath(file, path, "") === file;
    const { recentFiles, pinnedFiles } = get().settings;
    if (recentFiles.every((f) => isLeft(f.path)) && pinnedFiles.every(isLeft)) return;
    set((state) => ({
      settings: { ...state.settings, recentFiles: recentFiles.filter((f) => isLeft(f.path)), pinnedFiles: pinnedFiles.filter(isLeft) },
    }));
  },

  renameTabPath: (oldPath, newPath) => {
    if (!oldPath || !newPath || oldPath === NEW_FILE || oldPath === newPath) return;

    set((state) => {
      let hasChanges = false;
      const newPanes = state.panes.map((pane) => ({
        ...pane,
        tabs: pane.tabs.map((tab) => {
          const nextPath = getMovedTabPath(tab.path, oldPath, newPath);
          if (nextPath === tab.path) return tab;

          hasChanges = true;
          return {
            ...tab,
            path: nextPath,
            title: stripExtension(getFileName(nextPath)),
          };
        }),
      })) as [PaneState, PaneState];

      // The lists of files follow too: the old paths would not open any more.
      const { recentFiles, pinnedFiles } = state.settings;
      const isMoved = (path: string) => getMovedTabPath(path, oldPath, newPath) !== path;
      const settings =
        recentFiles.some((f) => isMoved(f.path)) || pinnedFiles.some(isMoved)
          ? {
              ...state.settings,
              recentFiles: recentFiles.map((f) => {
                if (!isMoved(f.path)) return f;
                const path = getMovedTabPath(f.path, oldPath, newPath);
                return { ...f, path, name: getFileName(path), folderPath: getFolderPath(path) };
              }),
              pinnedFiles: pinnedFiles.map((path) => getMovedTabPath(path, oldPath, newPath)),
            }
          : state.settings;

      if (!hasChanges) return settings === state.settings ? state : { settings };

      const activePane = newPanes[state.activePaneIndex];
      const activeTab = activePane.tabs.find((t) => t.id === activePane.activeTabId);
      return {
        settings,
        panes: newPanes,
        tabs: activePane.tabs,
        activeTabId: activePane.activeTabId,
        currentFile: activeTab?.path ?? null,
        fileContent: activeTab?.content ?? null,
        isUnsaved: activeTab?.isUnsaved ?? false,
        documentTitle: activeTab?.title ?? "Lettera",
      };
    });
  },

  // ── Derived from active tab (backward-compatible) ─────
  currentFile: null,
  setCurrentFile: (path) => {
    if (path === null) {
      set({ currentFile: null });
      return;
    }
    set((state) => ({
      currentFile: path,
      ...updateActiveTab(state, { path }),
    }));
  },

  fileContent: null,
  setFileContent: (content) =>
    set((state) => ({
      fileContent: content,
      ...updateActiveTab(state, { content: content ?? "" }),
    })),

  isUnsaved: false,
  setUnsaved: (unsaved) =>
    set((state) => ({
      isUnsaved: unsaved,
      ...updateActiveTab(state, { isUnsaved: unsaved }),
    })),

  // Editor reference
  editor: null,
  setEditor: (editor) => set({ editor }),

  isCursorInTable: false,
  setIsCursorInTable: (value) =>
    set((state) => (state.isCursorInTable === value ? state : { isCursorInTable: value })),

  // File operations — pane-aware
  openFile: async (path: string) => {
    // If a tab for this path already exists in the active pane, switch to it. Asked again after
    // the reads: a double click opens the same file twice.
    const openedMeanwhile = () => {
      const { panes, activePaneIndex } = get();
      const existing = panes[activePaneIndex].tabs.find((t) => t.path === path);
      if (existing) get().switchTab(existing.id);
      return !!existing;
    };
    if (openedMeanwhile()) return;

    if (copyEditedTwin(path)) return;

    const name = getFileName(path);
    const folderPath = getFolderPath(path);
    const title = stripExtension(name);

    try {
      // Register the file's parent directory as trusted before any fs access.
      // This is required by the Rust TRUSTED_SCOPES security system.
      await registerTrustedScope(folderPath);

      let content: string;
      let tabFrontmatter: string | undefined;
      let parsedDoc: Tab["parsedDoc"];
      let mtime: number | undefined;
      let codeFields: Awaited<ReturnType<typeof loadCodeTabFields>> | undefined;
      const openKind = isImageFile(name) ? null : await resolveOpenKind(path, get().activeProjectDir);

      if (isImageFile(name)) {
        // Image files: use localfile:// protocol directly to bypass slow Base64 IPC
        content = `__IMAGE__:${toLocalFileUrl(path)}`;
      } else if (openKind === "import") {
        // docx / odt / rtf: converted into a new, unsaved Markdown document
        const { openImportedFile } = await import("@/lib/import");
        await openImportedFile(path, i18n.t.bind(i18n));
        return;
      } else if (openKind === "code") {
        // Plain text and source code: kept verbatim for the code view
        mtime = await mtimeBeforeReading(path);
        try {
          codeFields = await loadCodeTabFields(path);
        } catch (err) {
          const { toast } = await import("sonner");
          toast.error(codeOpenErrorMessage(err));
          return;
        }
        content = codeFields.content;
      } else {
        // Text files: read as string
        mtime = await mtimeBeforeReading(path);
        const raw = await readFile(path);

        // Check for Card Mode frontmatter BEFORE converting to HTML
        const { isCardModeDocument } = await import("@/components/card-mode/useCardDocument");

        if (isCardModeDocument(raw)) {
          if (openedMeanwhile()) return;
          // Store raw markdown — CardModeView will parse it
          const newTab: Tab = {
            id: generateTabId(),
            path,
            content: raw,
            title: stripExtension(getFileName(path)),
            isUnsaved: false,
            isCardMode: true,
          };
          set((s) => {
            const pi2 = s.activePaneIndex;
            const newPanes = [...s.panes] as [PaneState, PaneState];
            newPanes[pi2] = { tabs: [...newPanes[pi2].tabs, newTab], activeTabId: newTab.id };
            return {
              panes: newPanes,
              tabs: newPanes[pi2].tabs,
              activeTabId: newTab.id,
              currentFile: path,
            };
          });
          get().addRecentFile({
            name: getFileName(path),
            path,
            folderPath: getFolderPath(path),
            lastOpened: new Date().toISOString(),
          });
          return;
        }

        // Detect escaped Markdown (e.g. Perplexity AI export) and offer repair
        const { detectEscapedMarkdown } = await import("@/lib/markdown-repair");
        if (detectEscapedMarkdown(raw)) {
          const { toast } = await import("sonner");
          const { repairMarkdown } = await import("@/lib/markdown-repair");
          const { writeFile, fileExists } = await import("@/lib/tauri");
          const { joinPath } = await import("@/lib/path-utils");
          toast.warning(i18n.t("repair.detected"), {
            description: i18n.t("repair.detectedDesc"),
            action: {
              label: i18n.t("repair.createClean"),
              onClick: async () => {
                try {
                  const repaired = repairMarkdown(raw);
                  const base = stripExtension(name);
                  // Never overwrite an earlier clean copy the user may have edited.
                  let cleanPath = joinPath(folderPath, `${base}_clean.md`);
                  let counter = 2;
                  while (await fileExists(cleanPath)) {
                    cleanPath = joinPath(folderPath, `${base}_clean ${counter++}.md`);
                  }
                  await writeFile(cleanPath, repaired);
                  await get().openFile(cleanPath);
                  toast.success(i18n.t("repair.created"));
                } catch {
                  toast.error(i18n.t("repair.failed"));
                }
              },
            },
            duration: 20000,
          });
        }

        const { documentFromFile } = await import("@/lib/markdown-rust");
        ({ content, frontmatter: tabFrontmatter, parsedDoc } = await documentFromFile(raw, path));
      }

      if (openedMeanwhile()) return;
      const newTab: Tab = {
        id: generateTabId(),
        path,
        content,
        parsedDoc,
        title,
        isUnsaved: false,
        lastKnownMtime: mtime,
        ...(tabFrontmatter ? { frontmatter: tabFrontmatter } : {}),
        ...codeFields,
      };

      set((state) => {
        const pi2 = state.activePaneIndex;
        const newPanes = [...state.panes] as [PaneState, PaneState];
        newPanes[pi2] = { tabs: [...newPanes[pi2].tabs, newTab], activeTabId: newTab.id };
        return {
          panes: newPanes,
          tabs: newPanes[pi2].tabs,
          activeTabId: newTab.id,
          currentFile: path,
          fileContent: content,
          documentTitle: title,
          isUnsaved: false,
        };
      });

      get().addRecentFile({
        name,
        path,
        folderPath,
        lastOpened: new Date().toISOString(),
      });

      // Auto-open project folder in sidebar when a file belongs to a Lettera project
      if (!get().currentFolder) {
        try {
          const { findProjectRoot } = await import("@/lib/binder");
          const { readDirectory } = await import("@/lib/tauri");
          const project = await findProjectRoot(folderPath);
          if (project) {
            const tree = await readDirectory(project.dir);
            set({ currentFolder: project.dir });
            get().setFileTree(tree);
            get().openProject(project.dir, project.manifest);
            get().setSidebarOpen(true);
          }
        } catch {
          // Not a project or detection failed — that's fine
        }
      }
    } catch (err) {
      console.error("Failed to open file:", err);
    }
  },

  reloadTabFromDisk: async (path) => {
    const state = get();
    const hasTab = state.panes.some((pane) =>
      pane.tabs.some((t) => t.path === path && !t.isCardMode && !t.content.startsWith("__IMAGE__")),
    );
    if (!hasTab) return false;
    const hasEdits = () =>
      get().panes.some((pane) => pane.tabs.some((t) => t.path === path && t.isUnsaved && !t.isCardMode));
    const wasEdited = hasEdits();

    if (state.panes.some((pane) => pane.tabs.some((t) => t.path === path && isCodeTab(t)))) {
      try {
        const mtime = await mtimeBeforeReading(path);
        const { content, textEncoding } = await loadCodeTabFields(path);
        if (!wasEdited && hasEdits()) return false;
        // The code view follows the store, so updating the tab is enough.
        set((s) => {
          const newPanes = s.panes.map((pane) => ({
            ...pane,
            tabs: pane.tabs.map((t) =>
              t.path === path && isCodeTab(t)
                ? { ...t, content, textEncoding, isUnsaved: false, lastKnownMtime: mtime ?? t.lastKnownMtime, diskVersion: (t.diskVersion ?? 0) + 1 }
                : t,
            ),
          })) as [PaneState, PaneState];
          const activePane = newPanes[s.activePaneIndex];
          const activeTab = activePane.tabs.find((t) => t.id === activePane.activeTabId);
          return {
            panes: newPanes,
            tabs: activePane.tabs,
            currentFile: activeTab?.path ?? null,
            fileContent: activeTab?.content ?? null,
            isUnsaved: activeTab?.isUnsaved ?? false,
          };
        });
      } catch (err) {
        console.error("Failed to reload file from disk:", err);
        return false;
      }
      return true;
    }

    try {
      const mtime = await mtimeBeforeReading(path);
      const raw = await readFile(path);
      const { documentFromFile } = await import("@/lib/markdown-rust");
      const { content, frontmatter: reloadFrontmatter, parsedDoc } = await documentFromFile(raw, path);
      if (!wasEdited && hasEdits()) return false;

      set((s) => {
        const newPanes = s.panes.map((pane) => ({
          ...pane,
          tabs: pane.tabs.map((t) =>
            t.path === path && !t.isCardMode
              ? { ...t, content, parsedDoc, isUnsaved: false, lastKnownMtime: mtime ?? t.lastKnownMtime, frontmatter: reloadFrontmatter ?? "" }
              : t,
          ),
        })) as [PaneState, PaneState];
        const activePane = newPanes[s.activePaneIndex];
        const activeTab = activePane.tabs.find((t) => t.id === activePane.activeTabId);
        return {
          panes: newPanes,
          tabs: activePane.tabs,
          currentFile: activeTab?.path ?? null,
          fileContent: activeTab?.content ?? null,
          isUnsaved: activeTab?.isUnsaved ?? false,
        };
      });

      // Push the fresh content into any live editor showing this file.
      // Without `emitUpdate: false` the editor's onUpdate would mark the tab
      // as edited and auto-save would rewrite the user's Markdown on disk.
      const after = get();
      after.panes.forEach((pane, idx) => {
        const activeTab = pane.tabs.find((t) => t.id === pane.activeTabId);
        const paneEditor = after.editorsByPane[idx as 0 | 1];
        if (!paneEditor || activeTab?.path !== path || activeTab.isCardMode) return;
        // A view still on the tab being left loads the fresh content when it swaps.
        if (holdsActiveTab(paneEditor, activeTab.id)) paneEditor.commands.setContent(parsedDoc?.json ?? content, { emitUpdate: false });
      });
      return true;
    } catch (err) {
      console.error("Failed to reload file from disk:", err);
      return false;
    }
  },

  refreshTabMtime: async (path) => {
    if (!path || path === NEW_FILE) return;
    try {
      const { getFileMtime } = await import("@/lib/tauri");
      const mtime = await getFileMtime(path);
      if (mtime === null) return;
      set((s) => {
        const newPanes = s.panes.map((pane) => ({
          ...pane,
          tabs: pane.tabs.map((t) => (t.path === path ? { ...t, lastKnownMtime: mtime } : t)),
        })) as [PaneState, PaneState];
        return { panes: newPanes, tabs: newPanes[s.activePaneIndex].tabs };
      });
    } catch {
      // Stat failures are non-fatal — detection simply stays disabled for this file.
    }
  },

  sessionRestoring: false,
  setSessionRestoring: (restoring) => set({ sessionRestoring: restoring }),

  newFile: () => {
    const now = Date.now();
    if (now - _lastNewFileMs < 200) return;
    _lastNewFileMs = now;
    get().newDocument("");
  },

  newDocument: (content, title = UNTITLED, parsedDoc) => {
    const newTab: Tab = {
      id: generateTabId(),
      path: NEW_FILE,
      content,
      title,
      isUnsaved: false,
      parsedDoc,
    };

    set((state) => {
      const pi = state.activePaneIndex;
      const newPanes = [...state.panes] as [PaneState, PaneState];
      newPanes[pi] = { tabs: [...newPanes[pi].tabs, newTab], activeTabId: newTab.id };
      return {
        panes: newPanes,
        tabs: newPanes[pi].tabs,
        activeTabId: newTab.id,
        currentFile: NEW_FILE,
        fileContent: content,
        documentTitle: title,
        isUnsaved: false,
      };
    });
  },

  // Document title (derived from active tab)
  documentTitle: "Lettera",
  // Settings dialog
  settingsOpen: false,
  setSettingsOpen: (open) => set({ settingsOpen: open }),
  settingsInitialTab: null,
  setSettingsInitialTab: (tab) => set({ settingsInitialTab: tab }),

  // What's New dialog
  whatsNewOpen: false,
  setWhatsNewOpen: (open) => set({ whatsNewOpen: open }),

  // Pending update banner
  pendingUpdate: null,
  setPendingUpdate: (update) => set({ pendingUpdate: update }),

  windowLabel: "main", // Default, will be updated in main.tsx

  // Keyboard shortcuts panel
  shortcutsOpen: false,
  setShortcutsOpen: (open) => set({ shortcutsOpen: open }),

  // Keybindings
  keybindings: {},
  setKeybindings: (keybindings) => set({ keybindings }),
  updateKeybinding: (actionId, combo) =>
    set((state) => ({
      keybindings: { ...state.keybindings, [actionId]: combo },
    })),
  resetKeybinding: (actionId) =>
    set((state) => ({ keybindings: withoutOverride(state.keybindings, actionId) })),
  resetAllKeybindings: () => set({ keybindings: {} }),

  // Snippets
  snippets: [],
  setSnippets: (snippets) => set({ snippets }),
  addSnippet: (snippet) =>
    set((state) => ({ snippets: [...state.snippets, snippet] })),
  updateSnippet: (id, patch) =>
    set((state) => ({
      snippets: state.snippets.map((s) => (s.id === id ? { ...s, ...patch } : s)),
    })),
  removeSnippet: (id) =>
    set((state) => ({
      snippets: state.snippets.filter((s) => s.id !== id),
    })),

  // Writing statistics
  writingStats: { daily: [], monthly: [], longestStreak: 0 },
  setWritingStats: (stats) => set({ writingStats: stats }),
  updateWritingStats: (updater) =>
    set((state) => {
      const next = updater(state.writingStats);
      if (next === state.writingStats) return state;
      return { writingStats: next };
    }),

  // Save state indicator
  saveState: "idle",
  setSaveState: (state) => set({ saveState: state }),

  // Import state
  importState: "idle",
  setImportState: (state) => set({ importState: state }),

  // Writing modes
  typewriterMode: false,
  toggleTypewriterMode: () => set((state) => ({ typewriterMode: !state.typewriterMode })),
  setTypewriterPosition: (position) =>
    set((state) => ({
      settings: {
        ...state.settings,
        typewriterPosition: Math.max(0, Math.min(1, position)),
      },
    })),
  setTypewriterScrollOnClick: (enabled) =>
    set((state) => ({
      settings: { ...state.settings, typewriterScrollOnClick: enabled },
    })),
  setFocusModeOpacity: (opacity) =>
    set((state) => ({
      settings: {
        ...state.settings,
        focusModeOpacity: Math.max(0, Math.min(1, opacity)),
      },
    })),
  setFocusModeScope: (scope) =>
    set((state) => ({
      settings: { ...state.settings, focusModeScope: scope },
    })),
  setSpellcheckLanguage: (lang) =>
    set((state) => ({
      settings: { ...state.settings, spellcheckLanguage: lang },
    })),
  focusMode: false,
  toggleFocusMode: () => set((state) => ({
    focusMode: !state.focusMode,
    dialogueFocus: false,
    distractionFree: false, // focus e distraction-free si escludono
  })),
  dialogueFocus: false,
  toggleDialogueFocus: () => set((state) => ({
    dialogueFocus: !state.dialogueFocus,
    focusMode: false,
    distractionFree: false,
  })),
  distractionFree: false,
  toggleDistractionFree: () => set((state) => {
    const next = !state.distractionFree;
    if (next) return { distractionFree: true, focusMode: false, dialogueFocus: false, sidebarOpen: false };
    return { distractionFree: false };
  }),
  setWritingMode: (mode) => set(() => {
    if (mode === "focus") return { focusMode: true, dialogueFocus: false, distractionFree: false };
    if (mode === "dialogue") return { focusMode: false, dialogueFocus: true, distractionFree: false };
    if (mode === "distraction") return { focusMode: false, dialogueFocus: false, distractionFree: true, sidebarOpen: false };
    return { focusMode: false, dialogueFocus: false, distractionFree: false };
  }),

  // Card Mode
  activeCardSettings: null,
  setActiveCardSettings: (settings) => set({ activeCardSettings: settings }),
  presenterMode: false,
  setPresenterMode: (value) => set({ presenterMode: value }),
  toggleCardMode: () => {
    const tabId = get().activeTabId;
    if (!tabId) return;

    // Lazy imports to avoid circular dependency
    void Promise.all([
      import("@/components/card-mode/useCardDocument"),
      import("@/components/card-mode/types"),
      import("@/lib/tab-text"),
    ]).then(([cards, { DEFAULT_CARD_SETTINGS }, { findTab, liveTabText }]) => {
      // Read now and by id: the user may have typed during the imports, or gone to another tab.
      flushEditorContent();
      const tab = findTab(tabId);
      if (!tab) return;

      if (tab.isCardMode) {
        const before = cards.documentBeforeCards(tab);
        if (before) {
          get().updateTab(tabId, before);
          if (get().activeTabId === tabId) set({ activeCardSettings: null });
          return;
        }
        const { slides, others } = cards.parseCardDocument(tab.content);
        const frontmatter = tab.frontmatter || cards.frontmatterOfOthers(others);
        get().updateTab(tabId, { content: cards.cardSlidesToHtml(slides), isCardMode: false, beforeCards: undefined, isUnsaved: true, ...(frontmatter ? { frontmatter } : {}) });
        if (get().activeTabId === tabId) set({ activeCardSettings: null });
        return;
      }

      const others = cards.othersOfFrontmatter(tab.frontmatter);
      if (!others) {
        void import("sonner").then(({ toast }) => toast.error(i18n.t("cardMode.brokenFrontmatter")));
        return;
      }

      // Use existing card settings or defaults
      const currentSettings = get().activeCardSettings ?? DEFAULT_CARD_SETTINGS;
      // Smart split by paragraphs based on card space (font size is never reduced)
      const doc = cards.buildCardDocumentFromHtmlByParagraphs(liveTabText(tab), currentSettings);
      get().updateTab(tabId, cards.tabWithCards(tab, liveTabText(tab), cards.serializeCardDocument({ ...doc, others })));
      if (get().activeTabId === tabId) set({ activeCardSettings: currentSettings });
    });
  },
  cardPresets: [],
  setCardPresets: (cardPresets) => set({ cardPresets }),
  addCardPreset: (preset) => set((s) => ({ cardPresets: [...s.cardPresets, preset] })),
  removeCardPreset: (id) => set((s) => ({ cardPresets: s.cardPresets.filter((p) => p.id !== id) })),
  updateCardPreset: (id, updates) => set((s) => ({
    cardPresets: s.cardPresets.map((p) => p.id === id ? { ...p, ...updates } : p),
  })),

  // Compile Dialog
  compileDialogOpen: false,
  setCompileDialogOpen: (open) => set({ compileDialogOpen: open }),

  // Image Insert Dialog
  imageInsertDialogMode: null,
  setImageInsertDialogMode: (mode) => set({ imageInsertDialogMode: mode }),

  // Transient UI requests
  findRequest: null,
  goToLineRequest: null,
  thesaurusRequest: null,
  requestFind: (showReplace = false) =>
    set({ findRequest: { nonce: Date.now() + Math.random(), showReplace } }),
  requestGoToLine: () =>
    set({ goToLineRequest: { nonce: Date.now() + Math.random() } }),
  requestThesaurus: () =>
    set({ thesaurusRequest: { nonce: Date.now() + Math.random() } }),

  commandPaletteVisible: false,
  setCommandPaletteVisible: (visible) => set({ commandPaletteVisible: visible }),
  commandPaletteInitialQuery: "",
  setCommandPaletteInitialQuery: (query) => set({ commandPaletteInitialQuery: query }),

  // Outline scroll-spy
  activeHeadingId: null,
  setActiveHeadingId: (id) => {
    if (useAppStore.getState().activeHeadingId === id) return;
    set({ activeHeadingId: id });
  },
})));

// ── Auto-sync: tabs → panes[activePaneIndex] ────────────
// When legacy code updates `tabs` directly (e.g., CardModeView), 
// this subscriber propagates the change to the active pane.
useAppStore.subscribe(
  (state) => state.tabs,
  (tabs, prevTabs) => {
    if (tabs === prevTabs) return;
    const state = useAppStore.getState();
    const pi = state.activePaneIndex;
    // Only sync if tabs differ from what the pane already has
    if (state.panes[pi].tabs !== tabs) {
      const newPanes = [...state.panes] as [PaneState, PaneState];
      newPanes[pi] = { ...newPanes[pi], tabs };
      // Also sync activeTabId if it was updated
      if (state.activeTabId !== newPanes[pi].activeTabId) {
        newPanes[pi] = { ...newPanes[pi], activeTabId: state.activeTabId };
      }
      useAppStore.setState({ panes: newPanes });
    }
  },
);
