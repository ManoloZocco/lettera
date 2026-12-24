/**
 * Keybindings: action registry, defaults, key combo utilities.
 *
 * An "action" is a named operation (e.g. "file.save") that the user can
 * trigger via a keyboard shortcut. The default key combo can be overridden
 * per-user via keybindings.json.
 */

// ── Types ─────────────────────────────────────────────────

/** Canonical action IDs — union for type safety. */
export type ActionId =
  // File
  | "file.new"
  | "file.save"
  | "file.closeTab"
  // Edit
  | "edit.undo"
  | "edit.redo"
  | "edit.find"
  | "edit.findReplace"
  | "edit.duplicateSelection"
  | "edit.pastePlainText"
  | "edit.thesaurus"
  // Format
  | "format.bold"
  | "format.italic"
  | "format.underline"
  | "format.strikethrough"
  | "format.code"
  | "format.highlight"
  // Headings
  | "format.h1"
  | "format.h2"
  | "format.h3"
  // View
  | "view.toggleSidebar"
  | "view.commandPalette"
  | "view.shortcuts"
  // Writing modes
  | "mode.typewriter"
  | "mode.focus"
  | "mode.distractionFree"
  | "mode.dialogueFocus"
  // Split view
  | "view.splitToggle"
  | "view.splitOrientation"
  | "view.swapPanes"
  // Markdown preview
  | "view.markdownPreview";

export interface ActionDefinition {
  id: ActionId;
  labelKey: string;   // i18n key for the label
  groupKey: string;   // i18n key for the group
  /** Key combo string using "Mod" for Ctrl/Cmd, e.g. "Mod+S" */
  defaultKey: string;
  /**
   * On desktop the native menu (src-tauri/src/menu.rs) runs this action for
   * its default combo, so the JS layer must not run it too. See
   * `isHandledByNativeMenu`; keybindings.test.ts checks it against menu.rs.
   */
  nativeMenu?: true;
}

/** User keybindings map: action ID → key combo string. */
export type KeybindingsMap = Partial<Record<ActionId, string>>;

// ── Action Registry ───────────────────────────────────────

export const ACTION_GROUPS = [
  { id: "File", key: "keybindings.group.file" },
  { id: "Edit", key: "keybindings.group.edit" },
  { id: "Format", key: "keybindings.group.format" },
  { id: "Headings", key: "keybindings.group.headings" },
  { id: "View", key: "keybindings.group.view" },
  { id: "Writing Modes", key: "keybindings.group.writingModes" },
] as const;

export const ACTIONS: ActionDefinition[] = [
  // File
  { id: "file.new",      labelKey: "keybindings.action.file.new",      groupKey: "keybindings.group.file", defaultKey: "Mod+N", nativeMenu: true },
  { id: "file.save",     labelKey: "keybindings.action.file.save",     groupKey: "keybindings.group.file", defaultKey: "Mod+S" },
  { id: "file.closeTab", labelKey: "keybindings.action.file.closeTab", groupKey: "keybindings.group.file", defaultKey: "Mod+W" },
  // Edit
  { id: "edit.undo",              labelKey: "keybindings.action.edit.undo",              groupKey: "keybindings.group.edit", defaultKey: "Mod+Z", nativeMenu: true },
  { id: "edit.redo",              labelKey: "keybindings.action.edit.redo",              groupKey: "keybindings.group.edit", defaultKey: "Mod+Shift+Z", nativeMenu: true },
  { id: "edit.find",              labelKey: "keybindings.action.edit.find",              groupKey: "keybindings.group.edit", defaultKey: "Mod+F" },
  { id: "edit.findReplace",       labelKey: "keybindings.action.edit.findReplace",       groupKey: "keybindings.group.edit", defaultKey: "Mod+H" },
  { id: "edit.duplicateSelection", labelKey: "keybindings.action.edit.duplicateSelection", groupKey: "keybindings.group.edit", defaultKey: "Mod+Shift+D" },
  { id: "edit.pastePlainText",    labelKey: "keybindings.action.edit.pastePlainText",    groupKey: "keybindings.group.edit", defaultKey: "Mod+Shift+V" },
  { id: "edit.thesaurus",         labelKey: "keybindings.action.edit.thesaurus",         groupKey: "keybindings.group.edit", defaultKey: "Mod+Shift+T", nativeMenu: true },
  // Format
  { id: "format.bold",          labelKey: "keybindings.action.format.bold",          groupKey: "keybindings.group.format", defaultKey: "Mod+B" },
  { id: "format.italic",        labelKey: "keybindings.action.format.italic",        groupKey: "keybindings.group.format", defaultKey: "Mod+I" },
  { id: "format.underline",     labelKey: "keybindings.action.format.underline",     groupKey: "keybindings.group.format", defaultKey: "Mod+U" },
  { id: "format.strikethrough", labelKey: "keybindings.action.format.strikethrough", groupKey: "keybindings.group.format", defaultKey: "Mod+Shift+S" },
  { id: "format.code",          labelKey: "keybindings.action.format.code",          groupKey: "keybindings.group.format", defaultKey: "Mod+E" },
  { id: "format.highlight",     labelKey: "keybindings.action.format.highlight",     groupKey: "keybindings.group.format", defaultKey: "Mod+Shift+H" },
  // Headings
  { id: "format.h1", labelKey: "keybindings.action.format.h1", groupKey: "keybindings.group.headings", defaultKey: "Mod+Alt+1", nativeMenu: true },
  { id: "format.h2", labelKey: "keybindings.action.format.h2", groupKey: "keybindings.group.headings", defaultKey: "Mod+Alt+2", nativeMenu: true },
  { id: "format.h3", labelKey: "keybindings.action.format.h3", groupKey: "keybindings.group.headings", defaultKey: "Mod+Alt+3", nativeMenu: true },
  // View
  { id: "view.toggleSidebar",  labelKey: "keybindings.action.view.toggleSidebar",  groupKey: "keybindings.group.view", defaultKey: "Mod+\\" },
  { id: "view.commandPalette", labelKey: "keybindings.action.view.commandPalette", groupKey: "keybindings.group.view", defaultKey: "Mod+K" },
  { id: "view.shortcuts",      labelKey: "keybindings.action.view.shortcuts",      groupKey: "keybindings.group.view", defaultKey: "Mod+/" },
  // Writing Modes
  { id: "mode.typewriter",      labelKey: "keybindings.action.mode.typewriter",      groupKey: "keybindings.group.writingModes", defaultKey: "Mod+Alt+T", nativeMenu: true },
  { id: "mode.focus",           labelKey: "keybindings.action.mode.focus",           groupKey: "keybindings.group.writingModes", defaultKey: "Mod+Alt+F", nativeMenu: true },
  { id: "mode.distractionFree", labelKey: "keybindings.action.mode.distractionFree", groupKey: "keybindings.group.writingModes", defaultKey: "Mod+Alt+Enter", nativeMenu: true },
  { id: "mode.dialogueFocus",   labelKey: "keybindings.action.mode.dialogueFocus",   groupKey: "keybindings.group.writingModes", defaultKey: "Mod+Alt+D", nativeMenu: true },
  // Split View
  { id: "view.splitToggle",      labelKey: "keybindings.action.view.splitToggle",      groupKey: "keybindings.group.view", defaultKey: "Mod+Shift+\\" },
  { id: "view.splitOrientation", labelKey: "keybindings.action.view.splitOrientation", groupKey: "keybindings.group.view", defaultKey: "Mod+Alt+\\", nativeMenu: true },
  { id: "view.swapPanes",        labelKey: "keybindings.action.view.swapPanes",        groupKey: "keybindings.group.view", defaultKey: "Mod+Alt+S", nativeMenu: true },
  { id: "view.markdownPreview", labelKey: "keybindings.action.view.markdownPreview", groupKey: "keybindings.group.view", defaultKey: "Mod+Alt+P", nativeMenu: true },
];

const ACTIONS_MAP = new Map(ACTIONS.map((a) => [a.id, a]));

export function getAction(id: ActionId): ActionDefinition | undefined {
  return ACTIONS_MAP.get(id);
}

/** Returns the full keybindings map, filling in defaults for any missing action. */
export function resolveKeybindings(overrides: KeybindingsMap): Record<ActionId, string> {
  const result = {} as Record<ActionId, string>;
  for (const action of ACTIONS) {
    result[action.id] = overrides[action.id] ?? action.defaultKey;
  }
  return result;
}

/**
 * The overrides without the one of `id`. Whoever took its first keys goes back
 * to its own too, or the same keys would be of two actions.
 */
export function withoutOverride(overrides: KeybindingsMap, id: ActionId): KeybindingsMap {
  const next = { ...overrides };
  let current: ActionId | undefined = id;
  while (current) {
    delete next[current];
    const first: string | undefined = getAction(current)?.defaultKey;
    current = ACTIONS.find((action: ActionDefinition) => next[action.id] === first)?.id;
  }
  return next;
}

/**
 * Whether `combo` is what the native menu itself answers to for `actionId`,
 * i.e. the action is flagged `nativeMenu` and `combo` is its default, which
 * is also the menu accelerator. A combo the user has remapped never
 * qualifies and stays with the JS layer.
 *
 * Undo, redo and new file always were the menu's. The Alt combos joined them
 * when `eventToKeyCombo` started reading the physical key under Option:
 * before, on macOS they never matched here, so the menu was their only
 * handler, and matching them now would run each action twice. Everything
 * else keeps its JS handler, which also covers the cases where the menu item
 * is disabled (Save on a sheet that was never saved still has to open the
 * save dialog).
 */
export function isHandledByNativeMenu(actionId: ActionId, combo: string): boolean {
  const action = getAction(actionId);
  return action?.nativeMenu === true && action.defaultKey === combo;
}

// ── Key combo utilities ───────────────────────────────────

/**
 * Converts a stored key combo (e.g. "Mod+Shift+S") to a platform-specific
 * display string (e.g. "Ctrl+Shift+S" on Windows/Linux, "Cmd+Shift+S" on macOS).
 */
export function formatKeyCombo(combo: string, platform: string): string {
  if (!combo) return "";
  const modLabel = platform === "macos" ? "Cmd" : "Ctrl";
  return combo.replace(/Mod/g, modLabel);
}

/**
 * A shortcut written for every platform ("Ctrl+Shift+M") as the platform
 * draws it: ⌘⇧M on macOS, where Ctrl stands for ⌘, in Apple's order of the
 * modifiers; unchanged elsewhere.
 */
export function displayShortcut(shortcut: string, platform: string): string {
  if (platform !== "macos") return shortcut;
  const parts = shortcut.split("+");
  const key = parts.pop() ?? "";
  const marks: [string, string][] = [["Alt", "⌥"], ["Shift", "⇧"], ["Ctrl", "⌘"]];
  return marks.filter(([name]) => parts.includes(name)).map(([, mark]) => mark).join("") + key;
}

/**
 * Turns a shortcut as it is drawn on screen ("⌘⇧O", "Ctrl+N") into the form
 * `aria-keyshortcuts` expects ("Meta+Shift+O", "Control+N"), so a screen reader
 * can say what the visual-only hint says.
 */
export function toAriaKeyShortcuts(display: string): string {
  return display
    .replace(/⌘/g, "Meta+")
    .replace(/⇧/g, "Shift+")
    .replace(/⌥/g, "Alt+")
    .replace(/⌃/g, "Control+")
    .replace(/\bCtrl\+/g, "Control+")
    .replace(/\bCmd\+/g, "Meta+")
    .replace(/\+{2,}/g, "+");
}

/**
 * Converts a KeyboardEvent into a normalized key combo string using "Mod".
 * Returns null for bare modifier keys (Shift, Control, Alt, Meta).
 */
export function eventToKeyCombo(e: KeyboardEvent): string | null {
  const key = e.key;

  // Ignore bare modifier keys
  if (["Shift", "Control", "Alt", "Meta"].includes(key)) return null;

  const parts: string[] = [];
  if (e.ctrlKey || e.metaKey) parts.push("Mod");
  if (e.shiftKey) parts.push("Shift");
  if (e.altKey) parts.push("Alt");

  // Normalize key names
  let normalizedKey = key;
  if (key === " ") normalizedKey = "Space";
  else if (e.altKey && /^(Key[A-Z]|Digit[0-9])$/.test(e.code ?? "")) {
    // On macOS Option turns letters and digits into other characters
    // (Option+T is "†", Option+1 is "¡"), so `key` would never match a stored
    // "Mod+Alt+T". The physical key is what the user means here.
    normalizedKey = e.code.slice(-1);
  } else if (key.length === 1) normalizedKey = key.toUpperCase();

  // The keys that write or move the cursor, with Shift too, are not for a
  // command: it would not be possible to write with them any more.
  if (!parts.includes("Mod") && !e.altKey && !/^F\d+$/.test(normalizedKey)) return null;

  parts.push(normalizedKey);
  return parts.join("+");
}

/**
 * Finds which action (if any) is bound to a given key combo.
 */
export function findConflict(
  combo: string,
  keybindings: Record<ActionId, string>,
  excludeAction?: ActionId,
): ActionId | null {
  for (const [actionId, bound] of Object.entries(keybindings)) {
    if (actionId === excludeAction) continue;
    if (bound === combo) return actionId as ActionId;
  }
  return null;
}
