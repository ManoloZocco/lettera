import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore, type Tab, type PaneState } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { onWriteReady, resetWriteReadyForTests } from "@/lib/write-ready";
import { TipTapEditor } from "./TipTapEditor";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => null), convertFileSrc: (p: string) => p }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}), emit: vi.fn() }));

// Startup on a blank sheet: the keys typed before the editor existed
// (public/boot.js keeps them) and the ones typed right after it took the
// caret must all end up in the document.

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

const blank: Tab = { id: "nuovo", path: NEW_FILE, content: "", title: "Untitled", isUnsaved: false };

/** What public/boot.js leaves on window: the kept keys, handed over once. */
function keepEarlyKeys(keys: string[]) {
  window.__letteraTakeEarlyKeys = () => {
    window.__letteraTakeEarlyKeys = undefined;
    return keys.splice(0);
  };
}

describe("TipTapEditor at startup", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  async function mount(activeTabId: string | null) {
    const panes: [PaneState, PaneState] = [{ tabs: [blank], activeTabId }, { tabs: [], activeTabId: null }];
    useAppStore.setState({ panes, tabs: panes[0].tabs, activeTabId, activePaneIndex: 0 });
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root!.render(<TipTapEditor content="" paneIndex={0} />);
    });
    await act(async () => {
      await sleep(40);
    });
    return useAppStore.getState().editorsByPane[0] ?? useAppStore.getState().editor!;
  }

  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
    resetWriteReadyForTests();
    window.__letteraTakeEarlyKeys = undefined;
  });

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    root = null;
    container = null;
    window.__letteraTakeEarlyKeys = undefined;
  });

  it("types the keys kept before the editor existed into the new sheet", async () => {
    keepEarlyKeys(["C", "i", "a", "o"]);
    const editor = await mount("nuovo");
    expect(editor.getText()).toBe("Ciao");
  });

  it("marks the moment the user can type only once those keys are in the document", async () => {
    keepEarlyKeys(["C", "i", "a", "o"]);
    let textWhenReady: string | null = null;
    onWriteReady(() => {
      // the page, not the store: the store may get the editor a moment later
      textWhenReady = document.querySelector(".ProseMirror")?.textContent ?? "";
    });
    await mount("nuovo");
    // write-ready waits for a painted frame: with the machine busy that can
    // take longer than mount's 40 ms
    await vi.waitFor(() => expect(textWhenReady).toBe("Ciao"));
  });

  // Keys typed after the kept ones are taken must reach the editor itself:
  // TipTap would put the caret in only one frame later, and in between they
  // went to the page and were lost.
  it("has the caret already when it takes the kept keys", async () => {
    let focusedWhenTaken: Element | null = null;
    window.__letteraTakeEarlyKeys = () => {
      window.__letteraTakeEarlyKeys = undefined;
      focusedWhenTaken = document.activeElement;
      return ["a"];
    };
    const editor = await mount("nuovo");
    expect(focusedWhenTaken).toBe(editor.view.dom);
  });

  // The sheet can become the active tab after the editor has already taken
  // the caret and the first keys: the view holds that same empty sheet, so
  // there is nothing to reset.
  it("keeps what was typed when the blank sheet becomes the active tab", async () => {
    const editor = await mount(null);
    await act(async () => {
      editor.view.dispatch(editor.state.tr.insertText("prime parole", 1));
    });
    await act(async () => {
      useAppStore.setState((s) => ({
        panes: [{ ...s.panes[0], activeTabId: "nuovo" }, s.panes[1]],
        activeTabId: "nuovo",
      }));
      await sleep(20);
    });
    expect(editor.getText()).toBe("prime parole");
  });
});
