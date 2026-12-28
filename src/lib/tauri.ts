import type { DocumentSource } from "@/lib/markdown-rust";
import { invoke } from "@tauri-apps/api/core";
import type { SaveDialogOptions } from "@tauri-apps/plugin-dialog";
import type { FileEntry, AppSettings } from "@/stores/app-store";
import type { CompileConfig } from "@/lib/binder";


const _registeredScopes = new Set<string>();

/**
 * Registers a directory path as trusted in the Rust backend's TRUSTED_SCOPES.
 * Must be called before any filesystem operation on paths within that directory.
 * This is the security gate: only paths the user explicitly chose get registered.
 */
export async function registerTrustedScope(path: string): Promise<void> {
  if (_registeredScopes.has(path)) return;
  await invoke<void>("register_trusted_scope", { path });
  _registeredScopes.add(path);
}

/**
 * Reads a directory tree. Automatically registers the path as trusted first,
 * since the user explicitly chose this folder (via dialog or recent list).
 */
export async function readDirectory(path: string): Promise<FileEntry[]> {
  await registerTrustedScope(path);
  return invoke<FileEntry[]>("read_directory", { path });
}

/**
 * Opens the save dialog and trusts the one file picked, so the write that
 * follows passes the backend's scope check even outside every opened folder.
 * Every export goes through here. Returns null if the dialog was cancelled.
 */
export async function pickSavePath(options: SaveDialogOptions): Promise<string | null> {
  const { save } = await import("@tauri-apps/plugin-dialog");
  const path = await save(options);
  if (!path) return null;
  await registerTrustedScope(path);
  return path;
}

export async function loadSettings(): Promise<AppSettings> {
  return invoke<AppSettings>("load_settings");
}

export async function saveSettings(settings: AppSettings): Promise<void> {
  return invoke<void>("save_settings", { settings });
}

export function isTauriDesktop(): boolean {
  return typeof window !== "undefined" && ("__TAURI_INTERNALS__" in window || "__TAURI__" in window);
}

/**
 * Opens an http(s) or mailto address in the system's browser or mail app.
 * A plain `target="_blank"` link does nothing inside the webview, which has
 * no handler for new windows.
 */
export async function openExternalUrl(url: string): Promise<void> {
  return invoke<void>("open_external_url", { url });
}

export async function readClipboardText(): Promise<string> {
  if (isTauriDesktop()) {
    return invoke<string>("read_clipboard_text");
  }
  return navigator.clipboard.readText();
}

export async function writeClipboardText(text: string): Promise<void> {
  if (isTauriDesktop()) {
    return invoke<void>("write_clipboard_text", { text });
  }
  return navigator.clipboard.writeText(text);
}

/** Sorted font family names from the OS (Tauri / font-kit). */
export async function listSystemFontFamilies(): Promise<string[]> {
  return invoke<string[]>("list_system_font_families");
}

export async function readFile(path: string): Promise<string> {
  return invoke<string>("read_file", { path });
}

export type TextEncodingName = "utf-8" | "utf-16le" | "utf-16be" | "windows-1252";

/** How a text file was encoded on disk, so a save can write it back the same way. */
export interface TextFileEncoding {
  encoding: TextEncodingName;
  bom: boolean;
}

/**
 * Reads a source/plain-text file verbatim (no line-ending or BOM normalisation)
 * and reports its encoding. Rejects with "BINARY_FILE" or "FILE_TOO_LARGE".
 */
export async function readTextFile(path: string): Promise<{ text: string } & TextFileEncoding> {
  return invoke<{ text: string } & TextFileEncoding>("read_text_file", { path });
}

/** Writes `text` in the given encoding. Rejects with "UNMAPPABLE_CHARACTER" rather than lose a character. */
export async function writeTextFile(path: string, text: string, enc: TextFileEncoding): Promise<void> {
  return invoke<void>("write_text_file", { path, text, encoding: enc.encoding, bom: enc.bom });
}

export async function writeFile(path: string, content: string): Promise<void> {
  return invoke<void>("write_file", { path, content });
}

export async function createFile(path: string): Promise<void> {
  return invoke<void>("create_file", { path });
}

export async function readImageBase64(path: string): Promise<string> {
  return invoke<string>("read_image_base64", { path });
}

export async function getFileSize(path: string): Promise<number> {
  return invoke<number>("get_file_size", { path });
}

/** Last-modified time in ms since epoch. Returns null when unavailable (dev mode, missing file). */
export async function getFileMtime(path: string): Promise<number | null> {
  try {
    return await invoke<number>("get_file_mtime", { path });
  } catch {
    return null;
  }
}

export async function writeBinaryFile(path: string, data: Uint8Array): Promise<void> {
  // The bytes go as they are: a JSON list of numbers is several times as long, and is built while the user types.
  return invoke<void>("write_binary_file", data, { headers: { path: encodeURIComponent(path) } });
}

export async function createDirectory(path: string): Promise<void> {
  return invoke<void>("create_directory", { path });
}

/** Downloads a remote image (http/https only) into destDir. Returns the generated file name. */
export async function downloadImage(url: string, destDir: string): Promise<{ fileName: string; mime: string }> {
  return invoke<{ fileName: string; mime: string }>("download_image", { url, destDir });
}

/** Copies a local image file into destDir under fileName. */
export async function copyImageFile(srcPath: string, destDir: string, fileName: string): Promise<void> {
  return invoke<void>("copy_image_file", { srcPath, destDir, fileName });
}

/**
 * Renames or moves a path.
 *
 * Every rename in the app comes through here, which is why the synced
 * document is moved to its new key from here too: one door, so a file renamed
 * from the sidebar, the tab bar or the titlebar all reach the network the
 * same way. A name that another file has already is refused, with an error
 * that says so to the user.
 *
 * `propagate: false` is for a rename that came *from* another device.
 */
export async function renamePath(
  oldPath: string,
  newPath: string,
  options?: { propagate?: boolean },
): Promise<void> {
  await savesDone(oldPath);
  try {
    await invoke<void>("rename_path", { oldPath, newPath });
  } catch (err) {
    if (String(err) !== "FILE_EXISTS") throw err;
    const { default: i18n } = await import("@/i18n");
    throw new Error(i18n.t("fileMenu.nameTaken"));
  }
  if (options?.propagate === false) return;
  const { pushRenamedFile } = await import("@/lib/vault-sync-bridge");
  void pushRenamedFile(oldPath, newPath);
}

/** What `deletePath` rejects with where there is no trash: nothing was deleted. */
export const NO_TRASH = "NO_TRASH";

/**
 * Moves the path to the OS trash (recoverable by the user).
 *
 * `propagate: false` is for a deletion that came *from* another device: the
 * document is already gone, and telling the swarm again would be an echo.
 */
export async function deletePath(
  path: string,
  options?: { propagate?: boolean },
): Promise<void> {
  await savesDone(path);
  await invoke<void>("delete_path", { path, permanently: false });
  if (options?.propagate === false) return;
  const { pushDeletedFile } = await import("@/lib/vault-sync-bridge");
  void pushDeletedFile(path);
}

/** Permanently removes the path. Reserved for internal cleanup (backup retention, temp files). */
export async function deletePathPermanently(path: string): Promise<void> {
  return invoke<void>("delete_path", { path, permanently: true });
}

export async function revealPath(path: string): Promise<void> {
  return invoke<void>("reveal_path", { path });
}

export async function fileExists(path: string): Promise<boolean> {
  return invoke<boolean>("file_exists", { path });
}

/** Returns the app config directory path (same dir that stores settings). */
/** One file in the vault, keyed by its path relative to the vault root. */
export interface VaultFileEntry {
  key: string;
  size: number;
  modifiedAt: number;
}

/**
 * Every file in the vault, walked to the bottom and keyed by relative path.
 * Hidden entries, `.lettera/` included, are left out. A folder that cannot be
 * read is an error, unless `skipUnreadable`: without it the sync would take
 * its files for deleted ones.
 */
export async function listVaultFiles(root: string, skipUnreadable = false): Promise<VaultFileEntry[]> {
  await registerTrustedScope(root);
  return invoke<VaultFileEntry[]>("list_vault_files", { root, skipUnreadable });
}

/** Copies a file, creating the destination directory if needed. Returns the size of the copy. */
export async function copyFile(source: string, destination: string): Promise<number> {
  return invoke<number>("copy_file", { source, destination });
}

/** What `restoreFile` rejects with when the backup has not all the file. */
export const DAMAGED_COPY = "DAMAGED_COPY";

/**
 * Puts a file back from a backup, byte for byte. `size` is the one in the
 * manifest: up to 0.2.90 a copy could be emptied, and that one is refused.
 */
export async function restoreFile(source: string, destination: string, size?: number): Promise<void> {
  return invoke<void>("restore_file", { source, destination, size });
}

/**
 * Hard-link a file, falling back to a copy. Returns true when the link was
 * actually made, which is what keeps an unchanged file from costing a
 * second copy in every snapshot.
 */
export async function hardLinkFile(source: string, destination: string, size?: number): Promise<boolean> {
  return invoke<boolean>("hard_link_file", { source, destination, size });
}

export async function getConfigDir(): Promise<string> {
  return invoke<string>("get_config_dir");
}

/**
 * Writes a code tab's text exactly as it is, in the encoding it was read in.
 * Sync and version history work on UTF-8 strings, so they only hear about the
 * save when that is what reached the disk: pushing a Windows-1252 file as
 * UTF-8 would rewrite it in another encoding on the other devices.
 */
export function saveCodeFile(
  path: string,
  text: string,
  enc: TextFileEncoding | undefined,
  known?: number | null,
): Promise<void> {
  return saveInOrder(path, async () => {
    await checkUnchanged(path, known);
    const encoding = enc ?? { encoding: "utf-8", bom: false };
    await writeTextFile(path, text, encoding);
    await noteWritten(path);
    if (encoding.encoding === "utf-8" && !encoding.bom) {
      const { noteDocumentSaved } = await import("@/lib/document-saved");
      await noteDocumentSaved(path, text);
    }
  });
}

/** The code a failed write rejects with ("READ_ONLY_FILE", …), or its message. */
function saveErrorCode(err: unknown): string {
  return err instanceof Error ? err.message : String(err);
}

/** The user did not want to write over what someone else wrote: they know. */
const KEPT_FOR_NOW = "KEPT_FOR_NOW";

/** True when a write failed because the file is read-only (or locked). */
export function isReadOnlyError(err: unknown): boolean {
  return saveErrorCode(err) === "READ_ONLY_FILE";
}

/**
 * Tells the user that saving `path` failed, and why when the backend says so:
 * a read-only file, or (for a code tab) a character its encoding cannot store.
 * The message is keyed by file, so an auto-save that keeps failing replaces
 * it instead of stacking a new one each time.
 */
export async function reportSaveError(err: unknown, path: string, enc?: TextFileEncoding): Promise<void> {
  if (saveErrorCode(err) === KEPT_FOR_NOW) return;
  console.error("Save failed:", err);
  const [{ toast }, { default: i18n }, { getFileName }] = await Promise.all([
    import("sonner"),
    import("i18next"),
    import("@/lib/path-utils"),
  ]);
  const code = saveErrorCode(err);
  const name = getFileName(path);
  const message =
    code === "READ_ONLY_FILE"
      ? i18n.t("save.readOnly", { name })
      : code === "UNMAPPABLE_CHARACTER"
        ? i18n.t("code.unmappableCharacter", { name, encoding: enc?.encoding ?? "utf-8" })
        : i18n.t("save.failed", { name });
  toast.error(message, { id: `save-error:${path}` });
}

/** "Save as" for a code tab: same extension, same encoding, still a code tab. */
async function saveCodeTabAs(tab: import("@/stores/app-store").Tab): Promise<boolean> {
  const [{ useAppStore, mirrorActivePane }, { save: saveDialog }, i18nMod, paths, { liveTabText }, { codeLanguageForPath }] = await Promise.all([
    import("@/stores/app-store"),
    import("@tauri-apps/plugin-dialog"),
    import("i18next"),
    import("@/lib/path-utils"),
    import("@/lib/tab-text"),
    import("@/lib/code-languages"),
  ]);
  // An untitled document is Markdown (its preview is built from the editor): it is saved as .md.
  // A script that lost its file has the name of that file as its title.
  const isScript = tab.codeLanguage !== undefined && tab.codeLanguage !== "markdown";
  const name = tab.path !== paths.NEW_FILE ? paths.getFileName(tab.path) : isScript ? tab.title : `${tab.title || "Untitled"}.md`;
  const ext = paths.getExtension(name);
  const path = await saveDialog({
    filters: [
      ...(ext ? [{ name: `*.${ext}`, extensions: [ext] }] : []),
      { name: i18nMod.default.t("dialog.allFiles"), extensions: ["*"] },
    ],
    defaultPath: name,
  });
  if (!path) return false;

  const text = liveTabText(tab);
  let { textEncoding } = tab;
  try {
    await registerTrustedScope(paths.getFolderPath(path));
    try {
      await saveCodeFile(path, text, textEncoding);
    } catch (err) {
      // The old encoding cannot store a character: a new file can be UTF-8, and nothing is lost.
      if (saveErrorCode(err) !== "UNMAPPABLE_CHARACTER") throw err;
      textEncoding = { encoding: "utf-8", bom: false };
      await saveCodeFile(path, text, textEncoding);
    }
  } catch (err) {
    await reportSaveError(err, path, tab.textEncoding);
    return false;
  }
  const title = paths.stripExtension(paths.getFileName(path));
  const content = liveTabText(tab);
  useAppStore.getState().savedAs(tab.id, {
    path, title, content, textEncoding, isUnsaved: content !== text, codeLanguage: codeLanguageForPath(path),
  });
  // The preview of this code tab now renders the file it was saved as: images resolve from its path.
  useAppStore.setState((s) => {
    const panes = s.panes.map((pane) => ({
      ...pane,
      tabs: pane.tabs.map((t) => (t.previewSourceId === tab.id ? { ...t, path, title } : t)),
    })) as typeof s.panes;
    return mirrorActivePane(panes, s.activePaneIndex);
  });
  void useAppStore.getState().refreshTabMtime(path);
  return true;
}

/**
 * Saves the current editor content to disk as markdown.
 * Shared by auto-save, close guard, and manual save (Ctrl+S).
 * Returns true if the file holds the whole document, false otherwise.
 */
export async function saveCurrentDocument(): Promise<boolean> {
  // Dynamic imports to avoid circular dependency with app-store
  const { useAppStore } = await import("@/stores/app-store");
  const { NEW_FILE } = await import("@/lib/path-utils");

  const { editor, tabs, activeTabId } = useAppStore.getState();
  const tab = tabs.find((t) => t.id === activeTabId);
  if (!tab || tab.path === NEW_FILE || !tab.isUnsaved) return false;
  const isCode = tab.kind === "code";
  // Card Mode tabs manage their own save pipeline
  if (!isCode && (!editor || tab.isCardMode)) return false;

  try {
    return await saveTab(tab);
  } catch (err) {
    await reportSaveError(err, tab.path, isCode ? tab.textEncoding : undefined);
    return false;
  }
}

/**
 * Asks where to save the active document, or the one of tab `tabId`, and writes
 * it there; the tab then points at the new file. Returns true if it was saved.
 */
export async function saveDocumentAs(tabId?: string): Promise<boolean> {
  const [{ useAppStore }, { save: saveDialog }, { getSaveDialogFilters }, i18nMod, paths, { findTab, liveTabDocument, liveTabText }] = await Promise.all([
    import("@/stores/app-store"),
    import("@tauri-apps/plugin-dialog"),
    import("@/lib/document-formats"),
    import("i18next"),
    import("@/lib/path-utils"),
    import("@/lib/tab-text"),
  ]);
  const state = useAppStore.getState();
  const tab = tabId ? findTab(tabId) : state.tabs.find((t) => t.id === state.activeTabId);
  if (tab?.kind === "code") return saveCodeTabAs(tab);
  // The text of a given tab is in the store, also when its view is not there yet.
  if (!tab || (!tabId && !state.editor)) return false;

  const path = await saveDialog({
    filters: getSaveDialogFilters(i18nMod.default.t.bind(i18nMod.default)),
    defaultPath: `${(tabId ? tab.title : state.documentTitle) || "Untitled"}.md`,
  });
  if (!path) return false;

  try {
    const source = liveTabDocument(tab);
    await registerTrustedScope(paths.getFolderPath(path));
    await saveDocument(path, source, tab.frontmatter);
    const content = liveTabText(tab);
    const title = paths.stripExtension(paths.getFileName(path));
    useAppStore.getState().savedAs(tab.id, { path, title, content, isUnsaved: content !== source.html, twinKey: undefined });
    void useAppStore.getState().refreshTabMtime(path);
    return true;
  } catch (err) {
    await reportSaveError(err, path);
    return false;
  }
}

/**
 * Save (⌘S) for the active document: a file that has a path is written in
 * place; an untitled document asks where to save it first, as Save As does.
 */
export async function saveOrSaveAs(): Promise<boolean> {
  const [{ useAppStore }, { NEW_FILE }] = await Promise.all([
    import("@/stores/app-store"),
    import("@/lib/path-utils"),
  ]);
  const { currentFile } = useAppStore.getState();
  if (currentFile && currentFile !== NEW_FILE) return saveCurrentDocument();
  return saveDocumentAs();
}

const MAX_SAVE_ROUNDS = 5;

/** A tab `saveAllDocuments` could not write, and why. */
export interface SaveFailure {
  path: string;
  error: unknown;
  /** The code tab's encoding, which the error message may name. */
  encoding?: TextFileEncoding;
}

/**
 * Saves all unsaved tabs that have a file path (not NEW_FILE), and returns
 * the ones that could not be written, once per file. Used by the close guard
 * and the update, which must not go on as if those were saved.
 */
export async function saveAllDocuments(): Promise<SaveFailure[]> {
  const [{ useAppStore }, { NEW_FILE }, { liveTabText }, { dateToWriteOver }] = await Promise.all([
    import("@/stores/app-store"),
    import("@/lib/path-utils"),
    import("@/lib/tab-text"),
    import("@/lib/conflict"),
  ]);
  const saved = new Set<string>();
  const failures: SaveFailure[] = [];
  // Card Mode tabs manage their own save pipeline.
  const left = () => {
    const { panes, activePaneIndex } = useAppStore.getState();
    // Of a document open in both panes, the copy being written in is the one ahead.
    return [panes[activePaneIndex], panes[activePaneIndex === 0 ? 1 : 0]]
      .flatMap((pane) => pane.tabs)
      .filter((t) => t.isUnsaved && t.path !== NEW_FILE && !t.isCardMode)
      .filter((t) => !saved.has(t.path) && !failures.some((f) => f.path === t.path))
      .filter((t) => t.kind === "code" || liveTabText(t));
  };
  // A tab in which the user goes on typing while its file is written is saved
  // again: the window closes after this. Not forever, though.
  for (let round = 0; round < MAX_SAVE_ROUNDS; round++) {
    const tabs = left();
    if (tabs.length === 0) break;
    for (const tab of tabs) {
      if (saved.has(tab.path) || failures.some((f) => f.path === tab.path)) continue;
      try {
        const known = await dateToWriteOver(tab);
        if (known === undefined) throw new Error(KEPT_FOR_NOW);
        if (await saveTab(tab, known)) saved.add(tab.path);
      } catch (err) {
        console.error(`Save failed for ${tab.path}:`, err);
        failures.push({ path: tab.path, error: err, encoding: tab.kind === "code" ? tab.textEncoding : undefined });
      }
    }
  }
  return failures;
}

// ── File previews (sidebar card view) ─────────────────────

export async function getFilePreviews(paths: string[]): Promise<Record<string, string>> {
  return invoke<Record<string, string>>("get_file_previews", { paths });
}

// ── Generic JSON file I/O ─────────────────────────────────

/** The last save of each file that is still under way. */
const savesUnderWay = new Map<string, Promise<void>>();

/**
 * Runs a save of `path` after the one still under way: converting and writing
 * happen on other threads, and an older text must not land over a newer one.
 * A change that comes from another device takes its turn here too, and the
 * other windows wait for both.
 */
export function saveInOrder(path: string, save: () => Promise<void>): Promise<void> {
  const before = savesUnderWay.get(path);
  const run = async () => {
    if (navigator.locks) await navigator.locks.request(`lettera-file:${path}`, save);
    else await save();
  };
  const saving = before ? before.then(run, run) : run();
  savesUnderWay.set(path, saving);
  const done = () => {
    if (savesUnderWay.get(path) === saving) savesUnderWay.delete(path);
  };
  saving.then(done, done);
  return saving;
}

/** Someone else wrote the file while its save was waiting. */
class ChangedMeanwhile extends Error {}

/** `known` is the date of the file that the save goes over, if it was looked at. */
async function checkUnchanged(path: string, known: number | null | undefined): Promise<void> {
  if (known != null && (await getFileMtime(path)) !== known) throw new ChangedMeanwhile(path);
}

/** The tabs learn the date of the file before anybody else can write it. */
async function noteWritten(path: string): Promise<void> {
  const { useAppStore } = await import("@/stores/app-store");
  await useAppStore.getState().refreshTabMtime(path);
}

/**
 * Waits for the saves of `path`, or of what is in that folder: one that ended
 * after the file was moved or deleted would bring it back.
 */
async function savesDone(path: string): Promise<void> {
  const underWay = () =>
    [...savesUnderWay].filter(([p]) => p === path || p.startsWith(`${path}/`) || p.startsWith(`${path}\\`));
  for (let saves = underWay(); saves.length > 0; saves = underWay()) {
    await Promise.allSettled(saves.map(([, saving]) => saving));
  }
}

/**
 * Writes a document to `path` as Markdown, putting back the frontmatter set
 * aside when it was opened, and reports it through `noteDocumentSaved` (vault
 * sync and version history) with exactly the text that reached the disk. Every
 * document save goes through here, so none can drop the frontmatter or skip
 * sync. Config files, backups and exports go through `atomicWriteFile`
 * instead: they are not documents of the vault.
 */
export function saveDocument(
  path: string,
  source: DocumentSource,
  frontmatter?: string,
  known?: number | null,
): Promise<void> {
  return saveInOrder(path, async () => {
    const [{ documentToMarkdownFile }, { noteDocumentSaved }] = await Promise.all([
      import("@/lib/markdown-rust"),
      import("@/lib/document-saved"),
    ]);
    const content = await documentToMarkdownFile(source, frontmatter);
    await checkUnchanged(path, known);
    await atomicWriteFile(path, content);
    await noteWritten(path);
    await noteDocumentSaved(path, content);
  });
}

/**
 * Writes a text as it is, and records it. False, and nothing is written, if the
 * file is not any more the one that the user knows (see `dateToWriteOver`).
 */
export async function saveText(path: string, text: string, known: number | null): Promise<boolean> {
  try {
    await saveInOrder(path, async () => {
      await checkUnchanged(path, known);
      await atomicWriteFile(path, text);
      await noteWritten(path);
      const { noteDocumentSaved } = await import("@/lib/document-saved");
      await noteDocumentSaved(path, text);
    });
    return true;
  } catch (err) {
    if (err instanceof ChangedMeanwhile) return false;
    throw err;
  }
}

/**
 * Writes a tab to its file and records it. Returns whether the file holds the
 * whole tab: not if the user went on typing, or renamed the file meanwhile.
 * Nothing is written over a file that someone else has changed, unless the user
 * says so. `known` is what `dateToWriteOver` answered, for who has asked already.
 */
export async function saveTab(
  tab: import("@/stores/app-store").Tab,
  known?: number | null,
): Promise<boolean> {
  const { liveTabDocument, liveTabText, markTabSaved } = await import("@/lib/tab-text");
  const { path } = tab;
  if (known === undefined) {
    const { dateToWriteOver } = await import("@/lib/conflict");
    known = await dateToWriteOver(tab);
    if (known === undefined) return false;
  }
  let text: string;
  try {
    if (tab.kind === "code") {
      text = liveTabText(tab);
      await saveCodeFile(path, text, tab.textEncoding, known);
    } else {
      const source = liveTabDocument(tab);
      text = source.html;
      await saveDocument(path, source, tab.frontmatter, known);
    }
  } catch (err) {
    if (err instanceof ChangedMeanwhile) return false;
    await noteSaveFailed(tab.id, true);
    throw err;
  }
  await noteSaveFailed(tab.id, false);
  return markTabSaved(tab.id, text, path);
}

async function noteSaveFailed(tabId: string, saveFailed: boolean): Promise<void> {
  const [{ useAppStore }, { findTab }] = await Promise.all([import("@/stores/app-store"), import("@/lib/tab-text")]);
  const tab = findTab(tabId);
  if (tab && (tab.saveFailed ?? false) !== saveFailed) useAppStore.getState().updateTab(tabId, { saveFailed });
}

export async function atomicWriteFile(path: string, content: string): Promise<void> {
  return invoke<void>("atomic_write_file", { path, content });
}

/**
 * Reads a JSON file and parses it. Returns `null` if the file doesn't exist
 * or is malformed (caller should fall back to defaults).
 */
export async function loadJsonFile<T>(path: string): Promise<T | null> {
  try {
    const raw = await readFile(path);
    return JSON.parse(raw) as T;
  } catch {
    return null;
  }
}

/**
 * Serializes data as pretty JSON and writes atomically (write .tmp → rename).
 */
export async function saveJsonFile<T>(path: string, data: T): Promise<void> {
  const json = JSON.stringify(data, null, 2);
  await atomicWriteFile(path, json);
}

export async function compileProjectToPdf(
  { documents, stylesheet }: { documents: { id: string; title: string; html: string; markdown: string }[]; stylesheet: string },
  config: CompileConfig,
): Promise<string> {
  return invoke<string>("compile_project_to_pdf", { documents, config, stylesheet });
}

/** Whether the manuscript PDF can be made: it is printed by Google Chrome. */
export async function pdfEngineAvailable(): Promise<boolean> {
  return invoke<boolean>("pdf_engine_available");
}

