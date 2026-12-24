import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import type { Editor } from "@tiptap/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "@/stores/app-store";
import type { ActionId } from "@/lib/keybindings";
import { useKeybindings } from "./useKeybindings";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const editor = {} as Editor;

function Probe({ onAction, isActive }: { onAction: (id: ActionId) => void; isActive?: () => boolean }) {
  useKeybindings({ editor, onAction, isActive });
  return null;
}

let root: Root | null = null;

function mount(onAction: (id: ActionId) => void, isActive?: () => boolean) {
  const container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  act(() => root!.render(<Probe onAction={onAction} isActive={isActive} />));
}

/** Dispatches a keydown on the body and says whether the page prevented it. */
function press(init: KeyboardEventInit): boolean {
  const e = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  document.body.dispatchEvent(e);
  return e.defaultPrevented;
}

describe("useKeybindings on desktop", () => {
  beforeEach(() => {
    (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__ = {};
    useAppStore.setState({ keybindings: {} });
  });

  afterEach(() => {
    act(() => root?.unmount());
    delete (window as unknown as Record<string, unknown>).__TAURI_INTERNALS__;
  });

  it("leaves a native menu combo alone, so the menu receives it", () => {
    const onAction = vi.fn();
    mount(onAction);
    // Mod+Shift+T is the default of edit.thesaurus, a menu accelerator.
    const prevented = press({ key: "T", code: "KeyT", metaKey: true, shiftKey: true });
    expect(prevented).toBe(false);
    expect(onAction).not.toHaveBeenCalled();
  });

  it("handles a remapped combo itself", () => {
    useAppStore.setState({ keybindings: { "edit.thesaurus": "Mod+Alt+Y" } });
    const onAction = vi.fn();
    mount(onAction);
    const prevented = press({ key: "¥", code: "KeyY", metaKey: true, altKey: true });
    expect(prevented).toBe(true);
    expect(onAction).toHaveBeenCalledWith("edit.thesaurus", expect.anything());
  });

  it("still handles the combos the menu does not", () => {
    const onAction = vi.fn();
    mount(onAction);
    expect(press({ key: "f", code: "KeyF", metaKey: true })).toBe(true);
    expect(onAction).toHaveBeenCalledWith("edit.find", expect.anything());
  });
});

describe("useKeybindings before the editor's own keymap", () => {
  let text: HTMLElement;
  const keymap = vi.fn((e: KeyboardEvent) => e.preventDefault());

  beforeEach(() => {
    keymap.mockClear();
    text = document.createElement("div");
    text.className = "ProseMirror";
    text.addEventListener("keydown", keymap);
    document.body.appendChild(text);
  });

  afterEach(() => {
    act(() => root?.unmount());
    text.remove();
  });

  const pressInText = (key: string) =>
    void text.dispatchEvent(new KeyboardEvent("keydown", { key, metaKey: true, bubbles: true, cancelable: true }));

  it("gives two exchanged actions their new keys", () => {
    useAppStore.setState({ keybindings: { "format.bold": "Mod+K", "view.commandPalette": "Mod+B" } });
    const onAction = vi.fn();
    mount(onAction);
    pressInText("b");
    pressInText("k");
    expect(onAction.mock.calls.map(([id]) => id)).toEqual(["view.commandPalette", "format.bold"]);
    expect(keymap).not.toHaveBeenCalled();
  });

  it("frees the first keys of a changed action, and leaves the others to the editor", () => {
    useAppStore.setState({ keybindings: { "format.bold": "Mod+J" } });
    const onAction = vi.fn();
    mount(onAction);
    pressInText("b");
    expect(keymap).not.toHaveBeenCalled();
    pressInText("i");
    expect(keymap).toHaveBeenCalledOnce();
    expect(onAction).not.toHaveBeenCalled();
  });
});

describe("useKeybindings in an inactive editor", () => {
  beforeEach(() => useAppStore.setState({ keybindings: {} }));
  afterEach(() => act(() => root?.unmount()));

  it("leaves the key alone, so the active pane or the native menu gets it", () => {
    const onAction = vi.fn();
    mount(onAction, () => false);
    expect(press({ key: "s", code: "KeyS", metaKey: true })).toBe(false);
    expect(onAction).not.toHaveBeenCalled();
  });
});
