/**
 * The scenes of the website's story, one per chapter of the page. Each one
 * starts from the state `resetFor` leaves and only uses what a person could
 * do: typing, clicking, the app's own commands.
 */
import i18n from "@/i18n";
import { resetSession } from "@/hooks/useSessionStats";
import { AMBIENT_CHANNEL_IDS, AMBIENT_CHANNELS } from "@/lib/ambient-sounds";
import { loadProjectManifest } from "@/lib/binder";
import { readDirectory } from "@/lib/tauri";
import { getTodayRecord, todayKey, upsertDailyRecord } from "@/lib/writing-stats";
import { useAppStore } from "@/stores/app-store";
import type { Scene, SceneName, Stage } from "./director";
import { invoke } from "./tauri-core";
import { TEXT } from "./scene-text";
import { DEMO_CHAPTERS, DEMO_DRAFTS, DEMO_PROJECT, DEMO_ROOT, seed } from "./seed";
import { find, findText, onStage, until } from "./wait";

/** A document of the scenes' own folder. */
const DRAFT = (name: string) => `${DEMO_DRAFTS}/${name}`;
/** The story's chapters, in order, and its notes, in the vault. */
const [monday, stop, marta, rain, ending] = DEMO_CHAPTERS as [string, string, string, string, string];
const NOTE = (path: string) => `${DEMO_ROOT}/${path}`;

/** The app's own label for `key`, in the language the demo speaks. */
const label = (key: string) => i18n.t(key);

/** The status bar's button labelled with `key`. */
const statusButton = (key: string) =>
  findText(`[aria-label='${label("statusBar.label")}'] button`, label(key), { exact: true });

const store = () => useAppStore.getState();
const editor = () => store().editor;

/** Document position of the first occurrence of `text`, and its end. */
function rangeOf(text: string): { from: number; to: number } {
  const ed = editor();
  let found: { from: number; to: number } | null = null;
  ed?.state.doc.descendants((node, pos) => {
    if (found || !node.isText) return;
    const i = node.text!.indexOf(text);
    if (i >= 0) found = { from: pos + i, to: pos + i + text.length };
  });
  if (!found) throw new Error(`Nella scena manca il testo «${text}»`);
  return found;
}

/**
 * Opens `path` with `markdown` as its content, or the vault's own text (a
 * chapter, a note or a scene's document): a scene always finds the document
 * as it was, whatever came before it.
 */
async function openDocument(path: string, markdown = seed.files[path]): Promise<void> {
  if (markdown !== undefined) await invoke("write_text_file", { path, text: markdown });
  await store().openFile(path);
  // The tab switches before the editor holds the text: wait for the text.
  // Only the first line, the way the editor begins: a title followed by a
  // paragraph never reads «Lunedì Il», and the wait would run to its end.
  const firstWords = markdown?.split("\n")[0]!.replace(/^[#>\s]+/, "").split(/\s+/).slice(0, 2).join(" ") ?? "";
  const isText = /\.(md|markdown|txt)$/.test(path);
  await until(() => store().currentFile === path && (!isText || Boolean(editor()?.getText().startsWith(firstWords))), 8000);
  // A freshly mounted editor parses a text once more, and that second parse
  // puts the cursor back at the start; it ends by caching the tab's document.
  if (isText && markdown) {
    await until(() => Boolean(store().tabs.find((t) => t.id === store().activeTabId)?.parsedDoc), 3000);
  }
  if (markdown === "") editor()?.commands.focus("start");
}

/** Every scene starts from here: one document, no panels, normal writing. */
export async function resetFor(name: SceneName, signal: AbortSignal): Promise<void> {
  onStage(signal);
  const s = store();
  s.setSettingsOpen(false);
  s.setCompileDialogOpen(false);
  s.setCommandPaletteVisible(false);
  if (s.splitMode !== "none") s.closeSplit();
  s.setWritingMode("normal");
  if (s.typewriterMode) s.toggleTypewriterMode();
  s.setSidebarOpen(false);
  s.setAmbientPlaying(false);
  // The mixer clicks switch channels on: they start off, or a replay would switch them off.
  for (const id of AMBIENT_CHANNEL_IDS) s.setAmbientChannel(id, { on: false });
  // The mix the scene saves: a replay saves it again, so its name must be free.
  for (const mix of s.settings.ambientMixes) if (mix.name === TEXT.mixName) s.deleteAmbientMix(mix.id);
  for (const tab of [...store().panes[0].tabs, ...store().panes[1].tabs]) store().closeTab(tab.id);
  await openDocument(...SCENE_DOCUMENTS[name]);
  // Opening a chapter of the project shows the project in the sidebar: the
  // window on the page is small, and only the scenes about the project want it.
  store().setSidebarOpen(false);
  // The day's words start where the scene wants them, not where the scenes
  // before it left them: otherwise the goal is long past by the first one.
  setWordsToday(name === "ogni-giorno" ? GOAL_WITHIN_REACH : 0);
  await PREPARE[name]?.();
}

/** Words written today before the daily-goal scene: its typing crosses the goal of 500. */
const GOAL_WITHIN_REACH = 493;

/** Sets today's words to `words`, with nothing typed in this session yet. */
function setWordsToday(words: number): void {
  resetSession();
  store().updateWritingStats((stats) =>
    upsertDailyRecord(
      stats,
      todayKey(),
      { words: words - (getTodayRecord(stats)?.wordsWritten ?? 0), seconds: 0, pomodoros: 0 },
      [],
    ),
  );
}

/**
 * What a scene finds already on screen when it starts, before the film rolls:
 * a sidebar that opened during the scene would slide in half drawn.
 */
const PREPARE: Partial<Record<SceneName, () => Promise<void>>> = {
  libro: async () => {
    await showProject("files");
    await sidebarSettled();
  },
  "ogni-giorno": async () => {
    store().setSidebarActiveTab("stats");
    store().setSidebarOpen(true);
    await sidebarSettled();
  },
  focus: async () => store().setFocusModeScope("sentence"),
};

/**
 * Waits until the sidebar has stopped sliding, with the status bar in place:
 * its width the same for a few frames. Reset closes it first, so it may be
 * turning back halfway.
 */
async function sidebarSettled(): Promise<void> {
  let last = -1;
  let still = 0;
  await until(() => {
    const bar = document.querySelector<HTMLElement>(`[aria-label='${label("sidebar.landmark")}']`);
    const width = bar?.getBoundingClientRect().width ?? 0;
    const statusBar = document.querySelector(`[aria-label='${label("statusBar.label")}']`);
    still = width > 200 && statusBar && Math.abs(width - last) < 0.5 ? still + 1 : 0;
    last = width;
    return still >= 6;
  });
}

const SCENE_DOCUMENTS: Record<SceneName, [string, string?]> = {
  apertura: [DRAFT(TEXT.letter), ""],
  forma: [DRAFT(TEXT.form), ""],
  blocchi: [DRAFT(TEXT.blocks)],
  formule: [DRAFT(TEXT.formulas), ""],
  diviso: [DRAFT(TEXT.split)],
  focus: [DRAFT(TEXT.focus)],
  tastiere: [DRAFT(TEXT.sounds)],
  atmosfera: [DRAFT(TEXT.sounds)],
  sinonimi: [DRAFT(TEXT.synonyms)],
  // Compile and the versions show a book: the story's own.
  libro: [stop],
  "ogni-giorno": [DRAFT(TEXT.everyDay)],
  "vetrina-scrivere": [DRAFT(TEXT.form), TEXT.formWritten],
  "vetrina-tabelle": [NOTE(TEXT.characters)],
  "vetrina-formule": [NOTE(TEXT.structure)],
  "vetrina-modalita": [monday],
  "vetrina-suoni": [rain],
  "vetrina-thesaurus": [marta],
  "vetrina-statistiche": [ending],
  "vetrina-progetti": [monday],
  "vetrina-compila": [stop],
  "vetrina-versioni": [stop],
  "vetrina-aspetto": [monday],
  "vetrina-palette": [monday],
  "vetrina-codice": [NOTE(TEXT.code)],
};

/** The mix of the scenes: each channel and its volume. */
const MIX = [
  { id: "rain", volume: 0.75 },
  { id: "fireplace", volume: 0.45 },
  { id: "cafe", volume: 0.2 },
] as const;

/** Opens the story as a project in the sidebar, on the given tab. */
async function showProject(tab: "files" | "versions" | "stats"): Promise<void> {
  const s = store();
  const manifest = await loadProjectManifest(DEMO_PROJECT);
  if (!manifest) throw new Error("Nella prova manca il progetto del racconto");
  s.setCurrentFolder(DEMO_PROJECT);
  s.setFileTree(await readDirectory(DEMO_PROJECT));
  await s.openProject(DEMO_PROJECT, manifest);
  s.setSidebarActiveTab(tab);
  s.setSidebarOpen(true);
}

/** Still pictures: each leaves the app showing one group of features. */
const vetrine: Partial<Record<SceneName, Scene>> = {
  "vetrina-scrivere": async (stage) => {
    // The formatting bar hides when the editor loses the focus; the focus
    // lands a frame later and takes the browser's selection with it.
    editor()!.commands.focus();
    await stage.wait(250);
    const { from, to } = rangeOf(TEXT.sharp);
    stage.select(from, to);
    await find(`[role="toolbar"] button[aria-label^="${label("toolbar.highlight")}"]`).catch(() => null);
    await stage.wait(600);
  },
  "vetrina-tabelle": async (stage) => {
    const { from } = rangeOf("Marta");
    stage.select(from, from);
    await stage.wait(600);
  },
  "vetrina-formule": (stage) => stage.wait(1500),
  "vetrina-modalita": async (stage) => {
    store().setFocusModeScope("sentence");
    store().setWritingMode("focus");
    const { to } = rangeOf(TEXT.nobodyLookedUp);
    stage.select(to, to);
    await stage.wait(600);
  },
  "vetrina-suoni": async (stage) => {
    await stage.click(await statusButton("ambient.statusButton"));
    for (const { id, volume } of MIX) store().setAmbientChannel(id, { on: true, volume });
    await stage.wait(800);
  },
  "vetrina-thesaurus": async (stage) => {
    const { from, to } = rangeOf(TEXT.thesaurusWord);
    stage.select(from, to);
    await stage.press(editor()!.view.dom, "T", { shift: true, mod: true });
    await findText("[role='dialog'] button, [role='listbox'] [role='option']", TEXT.thesaurusPick);
    await stage.wait(400);
  },
  "vetrina-statistiche": async (stage) => {
    await showProject("stats");
    await stage.click(await findText("button", label("stats.month"), { exact: true }));
    await stage.wait(800);
  },
  "vetrina-progetti": async (stage) => {
    await showProject("files");
    store().toggleSplit();
    await until(() => document.querySelectorAll(".editor-pane .ProseMirror").length === 2);
    await store().openFileInPane(stop, 1);
    await stage.wait(1200);
  },
  "vetrina-compila": async (stage) => {
    await showProject("files");
    store().setCompileDialogOpen(true);
    await find("iframe[src$='.pdf'], embed, object", 8000).catch(() => null);
    await stage.wait(2500);
  },
  "vetrina-versioni": async (stage) => {
    await showProject("versions");
    await stage.click(await find("ul li button[aria-expanded]"));
    await stage.wait(800);
  },
  "vetrina-aspetto": async (stage) => {
    store().setSettingsInitialTab("appearance");
    store().setSettingsOpen(true);
    await stage.wait(1200);
  },
  "vetrina-palette": async (stage) => {
    store().setCommandPaletteInitialQuery("callout");
    store().setCommandPaletteVisible(true);
    await stage.wait(900);
  },
  "vetrina-codice": (stage) => stage.wait(1200),
};

const apertura: Scene = async (stage) => {
  await stage.wait(600);
  await stage.type(TEXT.letterText);
};

const forma: Scene = async (stage) => {
  await stage.wait(400);
  await stage.type(TEXT.formTitle);
  await stage.type(TEXT.formNote);
  await stage.wait(500);
  await highlightNested(stage, TEXT.formSelect);
  await stage.wait(600);
  await clickInText(stage, rangeOf(TEXT.formNoteStart).from);
  await stage.wait(400);
  await runCommand(stage, "callout", label("command.callout.tip"));
  await stage.wait(900);
};

/** Clicks the text at document position `pos`, which puts the caret there and the focus in the editor. */
async function clickInText(stage: Stage, pos: number): Promise<void> {
  await stage.click(blockAt(pos));
  stage.select(pos, pos);
  editor()!.view.focus();
}

/** Picks the item labelled `key` from the writing-mode menu of the status bar: a mode, or the typewriter. */
async function writingMode(stage: Stage, key: string): Promise<void> {
  await stage.click(await find(`[aria-label='${label("statusBar.label")}'] button[title='${label("status.writingMode")}']`));
  await stage.wait(350);
  await stage.click(await findText("[role='menu'] [role^='menuitem']", label(key), { exact: true }));
}

/** Opens the command palette with its shortcut, looks for `query` and runs the command named `name`. */
async function runCommand(stage: Stage, query: string, name: string): Promise<void> {
  await stage.press(document.body, "k", { mod: true });
  const input = await find<HTMLInputElement>("[role='dialog'] input[role='combobox']");
  await stage.wait(300);
  await stage.typeInField(input, query);
  await stage.wait(400);
  // An option reads its name and then its group.
  await stage.click(await findText("[role='listbox'] [role='option']", name));
}

/** Selects `text` and adds highlight and italic from the formatting bar. */
async function highlightNested(stage: Stage, text: string): Promise<void> {
  const { from, to } = rangeOf(text);
  stage.select(from, to);
  for (const key of ["toolbar.highlight", "toolbar.italic"]) {
    const button = await find(`[role="toolbar"] button[aria-label^="${label(key)}"]`);
    await stage.click(button);
    await stage.wait(350);
  }
}

/** The top-level block element of the editor at document position `pos`. */
function blockAt(pos: number): HTMLElement {
  const view = editor()!.view;
  let node = view.domAtPos(pos).node as Node;
  while (node.parentNode && node.parentNode !== view.dom) node = node.parentNode;
  return node as HTMLElement;
}

/** Hovers `block` the way a mouse does, so the block handle shows up beside it. */
async function hover(stage: Stage, block: HTMLElement): Promise<void> {
  await stage.reveal(block);
  const r = block.getBoundingClientRect();
  const point = { x: r.left + 40, y: r.top + Math.min(r.height / 2, 14) };
  await stage.moveTo(point);
  window.dispatchEvent(new MouseEvent("mousemove", { clientX: point.x, clientY: point.y, bubbles: true }));
  await stage.wait(250);
}

const blocchi: Scene = async (stage) => {
  await stage.wait(500);
  const ed = editor()!;
  const moved = blockAt(rangeOf(TEXT.blockMoved).from);
  await hover(stage, moved);
  const grip = await find(`.block-handle-container [title='${label("blockHandle.dragTitle")}']`);
  const target = blockAt(rangeOf(TEXT.blockTarget).from).getBoundingClientRect();
  await stage.drag(grip, { x: target.left + 40, y: target.top + 4 });
  await stage.wait(700);
  await hover(stage, blockAt(rangeOf(TEXT.blockToQuote).from));
  await stage.click(await find(`.block-handle-container button[aria-label='${label("turnInto.label")}']`));
  await stage.wait(400);
  await stage.click(await findText("[role='menu'] [role^='menuitem']", label("toolbar.blockquote"), { exact: true }));
  await stage.wait(300);
  ed.commands.focus();
};

const formule: Scene = async (stage) => {
  await stage.wait(400);
  await stage.type(TEXT.formula);
  await stage.wait(300);
  await runCommand(stage, "formula", label("command.mathBlock"));
  const formula = await find<HTMLElement>(".lettera-math-block.is-editing .lettera-math-input");
  await stage.typeInField(formula, String.raw`t = \frac{d}{v}`);
  await stage.press(formula, "Enter");
  await stage.wait(500);
  editor()!.chain().focus("end").createParagraphNear().run();
  await stage.type(TEXT.diagramIntro);
  await stage.wait(300);
  await runCommand(stage, "mermaid", label("command.mermaidDiagram"));
  const diagram = await find<HTMLElement>(".lettera-mermaid-diagram.is-editing .lettera-mermaid-input");
  await stage.typeInField(diagram, TEXT.diagram);
  await stage.press(diagram, "Enter");
  await stage.wait(600);
};

const diviso: Scene = async (stage) => {
  await stage.wait(400);
  await stage.click(await find(`button[aria-label='${label("keybindings.action.view.splitToggle")}']`));
  await until(() => document.querySelectorAll(".editor-pane .ProseMirror").length === 2);
  await stage.wait(500);
  const right = document.querySelectorAll<HTMLElement>(".editor-pane")[1];
  if (!right) throw new Error("Nella scena manca il secondo riquadro");
  const scroller = right.querySelector<HTMLElement>(".overflow-y-auto") ?? right;
  await stage.moveTo(scroller);
  // The last heading that can reach the top of the pane, with the block above
  // it just out of sight: the end of the document may stop the scroll short of it.
  const offset = (el: Element) => scroller.scrollTop + el.getBoundingClientRect().bottom - scroller.getBoundingClientRect().top;
  const maxTop = scroller.scrollHeight - scroller.clientHeight;
  const headings = [...right.querySelectorAll<HTMLElement>(".ProseMirror > h2, .ProseMirror > h3")].reverse();
  const above = headings.map((h) => h.previousElementSibling).find((el) => el && offset(el) <= maxTop);
  const top = above ? offset(above) : maxTop;
  scroller.scrollTo({ top, behavior: "smooth" });
  await stage.wait(900);
  const rightEditor = right.querySelector<HTMLElement>(".ProseMirror")!;
  await stage.click(rightEditor.lastElementChild ?? rightEditor);
  await until(() => store().activePaneIndex === 1);
  editor()!.commands.focus("end");
  await stage.type(TEXT.splitLine);
};

const focus: Scene = async (stage) => {
  await stage.wait(300);
  const { to } = rangeOf(TEXT.focusSentence);
  await clickInText(stage, to);
  await stage.wait(300);
  await writingMode(stage, "status.focus");
  await stage.wait(1800);
  // The scope of Focus lives in the settings.
  await stage.click(await find(`button[aria-label='${label("settings.title")}']`));
  await stage.click(await findText("[role='dialog'] [role='tab']", label("settings.tabs.writingModes"), { exact: true }));
  await stage.wait(400);
  await stage.click(await findText("[role='dialog'] button, [role='dialog'] [role='radio']", label("settings.editor.focusScope.paragraph"), { exact: true }));
  await stage.wait(500);
  await stage.click(await find(`[role='dialog'] button[aria-label='${label("settings.close")}']`));
  await stage.wait(1800);
  await writingMode(stage, "status.typewriter");
  await stage.wait(300);
  await stage.press(document.body, "Escape");
  await stage.type(TEXT.focusLine);
  await stage.wait(1200);
  await writingMode(stage, "status.distractionFree");
  // Away from the edges, where the bars would come back; the size panel shows for its first three seconds.
  await stage.moveTo({ x: window.innerWidth * 0.55, y: window.innerHeight * 0.45 });
  await stage.wait(3800);
};

const tastiere: Scene = async (stage) => {
  store().setSettingsInitialTab("sounds");
  store().setSettingsOpen(true);
  await stage.wait(700);
  for (const name of ["Cherry MX Brown", "Cherry MX Black", "Cherry MX Brown"]) {
    await stage.click(await findText("[role='dialog'] [role='group'] button", name, { exact: true }));
    await stage.wait(900);
  }
};

const atmosfera: Scene = async (stage) => {
  await stage.wait(300);
  await stage.click(await statusButton("ambient.statusButton"));
  const mixer = await find(`[role='dialog'][aria-label='${label("ambient.title")}']`);
  for (const { id, volume } of MIX) {
    const name = label(AMBIENT_CHANNELS.find((c) => c.id === id)!.labelKey);
    await stage.click(await find(`[role='dialog'] button[data-channel-name='${name}']`));
    store().setAmbientChannel(id, { volume });
    await stage.wait(500);
  }
  await stage.wait(300);
  await stage.click(await find("[role='dialog'] button[aria-haspopup='menu']"));
  await stage.wait(350);
  await stage.click(await findText("[role='menu'] [role^='menuitem']", label("ambient.saveMix"), { exact: true }));
  const name = await find<HTMLInputElement>("form input");
  await stage.wait(300);
  // The box suggests a name: the scene's replaces it.
  await stage.typeInField(name, TEXT.mixName, { replace: true });
  await stage.wait(300);
  await stage.click(await findText("form button", label("common.save"), { exact: true }));
  await stage.moveTo(mixer);
  await stage.wait(1200);
};

const sinonimi: Scene = async (stage) => {
  await stage.wait(400);
  const { from, to } = rangeOf(TEXT.synonymWord);
  await stage.moveTo(blockAt(from));
  stage.select(from, to);
  await stage.wait(400);
  await stage.press(editor()!.view.dom, "T", { shift: true, mod: true });
  const choice = await findText("[role='dialog'] button, [role='listbox'] [role='option']", TEXT.synonymPick);
  await stage.wait(1400);
  // The pointer rests on the synonym a moment before choosing it.
  await stage.moveTo(choice);
  await stage.wait(400);
  await stage.click(choice);
};

const libro: Scene = async (stage) => {
  await stage.wait(1200);
  await stage.click(await findText("button", label("compile.title"), { exact: true }));
  await stage.wait(3000);
  await stage.click(await find(`[role='dialog'] button[aria-label='${label("common.close")}']`));
  await stage.wait(500);
  await stage.click(await findText("[role='tab']", label("sidebar.versions"), { exact: true }));
  await stage.wait(1000);
  await stage.click(await find("ul li button[aria-expanded]"));
  await stage.wait(1500);
};

const ogniGiorno: Scene = async (stage) => {
  await stage.wait(800);
  await stage.click(await statusButton("status.pomodoro"));
  await stage.click(await findText("button", label("pomodoro.start"), { exact: true }));
  await stage.wait(600);
  await stage.press(document.body, "Escape");
  editor()!.commands.focus("end");
  await stage.type(TEXT.everyDayLine);
  await stage.wait(1500);
};

export const scenes: Partial<Record<SceneName, Scene>> = {
  ...vetrine,
  apertura,
  forma,
  blocchi,
  formule,
  diviso,
  focus,
  tastiere,
  atmosfera,
  sinonimi,
  libro,
  "ogni-giorno": ogniGiorno,
};
