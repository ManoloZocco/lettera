import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import CharacterCount from "@tiptap/extension-character-count";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn(() => Promise.resolve([])) }));

import "@/i18n";
import { usePomodoroStore } from "@/stores/pomodoro-store";
import { StatusBar } from "./StatusBar";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;
let container: HTMLDivElement;
let editor: Editor;

beforeEach(async () => {
  editor = new Editor({ extensions: [StarterKit, CharacterCount], content: "<p>Ciao</p>" });
  container = document.body.appendChild(document.createElement("div"));
  root = createRoot(container);
  await act(async () => root.render(<StatusBar editor={editor as never} />));
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
  editor.destroy();
});

describe("StatusBar panels", () => {
  // The status bar scrolls horizontally, which clips anything positioned
  // inside it: the Pomodoro panel used to open as an empty shadow.
  it("opens the Pomodoro panel outside the status bar, where it cannot be clipped", async () => {
    const trigger = [...container.querySelectorAll<HTMLButtonElement>('button[aria-haspopup="dialog"]')].find(
      (b) => b.textContent?.includes("Pomodoro"),
    )!;
    await act(async () => trigger.click());
    const panel = document.querySelector<HTMLElement>('[role="dialog"][aria-label="Timer Pomodoro"]');
    expect(panel).not.toBeNull();
    expect(container.contains(panel)).toBe(false);
    expect(panel!.className).toContain("fixed");
  });

  it("keeps the Pomodoro going when the bar goes away, as with a code tab", async () => {
    await act(async () => usePomodoroStore.getState().start());
    expect(container.textContent).toContain("1/4");
    act(() => root.unmount());
    expect(usePomodoroStore.getState().phase).toBe("work");
    root = createRoot(container);
    await act(async () => root.render(<StatusBar editor={editor as never} />));
    expect(container.textContent).toContain("1/4");
    await act(async () => usePomodoroStore.getState().stop());
  });
});
