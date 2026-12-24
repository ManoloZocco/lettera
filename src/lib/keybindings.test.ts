import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { ACTIONS, displayShortcut, eventToKeyCombo, isHandledByNativeMenu, withoutOverride } from "./keybindings";

function key(init: KeyboardEventInit): KeyboardEvent {
  return new KeyboardEvent("keydown", init);
}

describe("eventToKeyCombo", () => {
  it("reads the physical key under Option, where macOS rewrites the character", () => {
    expect(eventToKeyCombo(key({ key: "†", code: "KeyT", metaKey: true, altKey: true }))).toBe("Mod+Alt+T");
    expect(eventToKeyCombo(key({ key: "¡", code: "Digit1", metaKey: true, altKey: true }))).toBe("Mod+Alt+1");
  });

  it("keeps the layout character without Alt", () => {
    // AZERTY: the key labelled A sits where QWERTY has Q.
    expect(eventToKeyCombo(key({ key: "a", code: "KeyQ", ctrlKey: true }))).toBe("Mod+A");
  });

  it("leaves the keys that write alone, with Shift too", () => {
    for (const name of ["a", "Backspace", "ArrowUp"]) {
      expect(eventToKeyCombo(key({ key: name }))).toBeNull();
      expect(eventToKeyCombo(key({ key: name, shiftKey: true }))).toBeNull();
    }
    expect(eventToKeyCombo(key({ key: "F5" }))).toBe("F5");
  });
});

describe("withoutOverride", () => {
  it("gives back its keys also to the action that had exchanged them", () => {
    const exchanged = { "format.bold": "Mod+K", "view.commandPalette": "Mod+B", "file.save": "Mod+J" };
    expect(withoutOverride(exchanged, "format.bold")).toEqual({ "file.save": "Mod+J" });
  });
});

describe("isHandledByNativeMenu", () => {
  it("leaves default Alt combos and undo/redo/new to the menu", () => {
    expect(isHandledByNativeMenu("format.h1", "Mod+Alt+1")).toBe(true);
    expect(isHandledByNativeMenu("mode.typewriter", "Mod+Alt+T")).toBe(true);
    expect(isHandledByNativeMenu("edit.undo", "Mod+Z")).toBe(true);
  });

  it("keeps remapped combos and Save in the JS layer", () => {
    expect(isHandledByNativeMenu("format.h1", "Mod+Shift+1")).toBe(false);
    expect(isHandledByNativeMenu("file.save", "Mod+S")).toBe(false);
    expect(isHandledByNativeMenu("format.bold", "Mod+B")).toBe(false);
  });
});

describe("nativeMenu flags", () => {
  // The accelerators the desktop menu registers, written the way ACTIONS writes combos.
  const menuSource = readFileSync(resolve(__dirname, "../../src-tauri/src/menu.rs"), "utf8");
  const accelerators = new Set(
    [...menuSource.matchAll(/\.accelerator\("((?:[^"\\]|\\.)+)"\)/g)].map(([, acc]) =>
      acc!.replace(/\\\\/g, "\\").replace("CmdOrCtrl+", "Mod+"),
    ),
  );

  it("finds the menu accelerators", () => {
    expect(accelerators.has("Mod+S")).toBe(true);
    expect(accelerators.has("Mod+Alt+\\")).toBe(true);
  });

  it("only flags actions the menu really has an accelerator for", () => {
    // Otherwise the default combo would reach neither the menu nor the JS handler.
    const orphaned = ACTIONS.filter((a) => a.nativeMenu && !accelerators.has(a.defaultKey)).map((a) => a.id);
    expect(orphaned).toEqual([]);
  });

  it("flags every Alt combo the menu handles", () => {
    // Otherwise the menu and the JS handler would both run it.
    const doubled = ACTIONS.filter(
      (a) => a.defaultKey.includes("Alt+") && accelerators.has(a.defaultKey) && !a.nativeMenu,
    ).map((a) => a.id);
    expect(doubled).toEqual([]);
  });
});

describe("toAriaKeyShortcuts", () => {
  it("rewrites the symbols and names drawn on screen into the aria-keyshortcuts form", async () => {
    const { toAriaKeyShortcuts } = await import("./keybindings");
    expect(toAriaKeyShortcuts("⌘N")).toBe("Meta+N");
    expect(toAriaKeyShortcuts("⌘⇧O")).toBe("Meta+Shift+O");
    expect(toAriaKeyShortcuts("Ctrl+Shift+O")).toBe("Control+Shift+O");
  });
});

describe("displayShortcut", () => {
  it("draws the palette's shortcuts with Apple's marks on macOS", () => {
    expect(displayShortcut("Ctrl+Shift+M", "macos")).toBe("⇧⌘M");
    expect(displayShortcut("Ctrl+Alt+1", "macos")).toBe("⌥⌘1");
    expect(displayShortcut("Ctrl+/", "macos")).toBe("⌘/");
  });

  it("leaves them as written elsewhere", () => {
    expect(displayShortcut("Ctrl+Shift+M", "windows")).toBe("Ctrl+Shift+M");
    expect(displayShortcut("Ctrl+B", "linux")).toBe("Ctrl+B");
  });
});
