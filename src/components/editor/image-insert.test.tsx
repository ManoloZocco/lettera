import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import type { Editor } from "@tiptap/core";
import { toast } from "sonner";
import { useAppStore, type PaneState, type Tab } from "@/stores/app-store";
import { askForImage, insertImageWhenReady, pickImageFile } from "./image-insert-actions";
import { ImageInsertDialog } from "./ImageInsertDialog";
import { TipTapEditor } from "./TipTapEditor";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn(async () => null), convertFileSrc: (p: string) => p }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ save: vi.fn(), ask: vi.fn(), open: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}), emit: vi.fn() }));
/** The crop box only: the test decides when the crop is applied. */
let applyCrop: (blob: Blob) => void = () => {};
vi.mock("./extensions/CropOverlay", () => ({
  CropOverlay: ({ onApply }: { onApply: (blob: Blob) => void }) => {
    applyCrop = onApply;
    return null;
  },
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

globalThis.ResizeObserver ??= class {
  observe() {}
  unobserve() {}
  disconnect() {}
} as never;

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const pause = (ms = 20) => act(async () => void (await sleep(ms)));
const sheet = (id: string, path: string, content: string): Tab => ({ id, path, title: id, content, isUnsaved: false });
const tabOf = (id: string) => useAppStore.getState().panes.flatMap((p) => p.tabs).find((t) => t.id === id)!;
const goTo = async (id: string, pane: 0 | 1 = 0) => {
  await act(async () => useAppStore.getState().switchTabInPane(id, pane));
  await pause();
};

/** Makes the slow step `name` wait until the returned function is called, then give `result`. */
function hold(name: string, result: unknown = null) {
  let release!: () => void;
  const gate = new Promise<void>((r) => (release = r));
  vi.mocked(invoke).mockImplementation(async (cmd: string) => {
    if (cmd !== name) return null;
    await gate;
    return result;
  });
  return release;
}

const files = () => vi.mocked(invoke).mock.calls.map(([, a]) => JSON.stringify(a ?? {})).join("\n");

describe("a picture goes in the document it was added to", () => {
  let root: Root | null = null;
  let host: HTMLDivElement;

  beforeEach(() => {
    vi.mocked(invoke).mockReset().mockResolvedValue(null);
    vi.mocked(openDialog).mockReset();
    useAppStore.setState(useAppStore.getInitialState());
  });

  afterEach(async () => {
    vi.unstubAllGlobals();
    await act(async () => root?.unmount());
    root = null;
    host.remove();
  });

  async function mount(left: Tab[], right: Tab[] = []) {
    const panes: [PaneState, PaneState] = [
      { tabs: left, activeTabId: left[0]!.id },
      { tabs: right, activeTabId: right[0]?.id ?? null },
    ];
    useAppStore.setState({ panes, tabs: left, activeTabId: left[0]!.id, activePaneIndex: 0, currentFile: left[0]!.path, splitMode: right.length ? "horizontal" : "none" });
    host = document.createElement("div");
    document.body.appendChild(host);
    root = createRoot(host);
    await act(async () =>
      root!.render(
        <>
          <TipTapEditor content={left[0]!.content} paneIndex={0} />
          <ImageInsertDialog />
          {right.length > 0 && <TipTapEditor content={right[0]!.content} paneIndex={1} />}
        </>,
      ),
    );
    await pause();
    return useAppStore.getState().editorsByPane;
  }

  const paste = (editor: Editor) => {
    const file = new File([new Uint8Array([1])], "foto.png", { type: "image/png" });
    const event = { preventDefault() {}, clipboardData: { items: [{ type: "image/png", getAsFile: () => file }] } };
    editor.view.someProp("handlePaste", (f) => f(editor.view, event as never, null as never) || undefined);
  };

  it("pasted, when the user goes to another tab while it is being saved", async () => {
    const [editor] = await mount([sheet("a", "/doc/a.md", "<p>uno</p>"), sheet("b", "/doc/b.md", "<p>altro</p>")]);
    act(() => void editor!.commands.setTextSelection(4));
    const release = hold("write_binary_file");
    paste(editor!);
    await goTo("b");
    release();
    await pause();
    expect(editor!.getHTML()).toBe("<p>altro</p>");
    expect(tabOf("b")).toMatchObject({ content: "<p>altro</p>", isUnsaved: false });
    expect(tabOf("a").content).toMatch(/^<p>uno<\/p>.*<img[^>]*foto\.png/);
    expect(tabOf("a").isUnsaved).toBe(true);
    await goTo("a");
    expect(editor!.getHTML()).toContain("foto.png");
  });

  // The new text appears a moment after the tab changes: the view still shows the old one.
  it("pasted, when it is saved right after the tab changes", async () => {
    const [editor] = await mount([sheet("a", "/doc/a.md", "<p>uno</p>"), sheet("b", "/doc/b.md", "<p>altro</p>")]);
    act(() => void editor!.commands.setTextSelection(4));
    act(() => editor!.view.dispatch(editor!.state.tr.insertText(" due")));
    vi.stubGlobal("requestIdleCallback", (run: () => void) => setTimeout(run, 200));
    let ready!: (image: { src: string; relativeSrc: string }) => void;
    const done = insertImageWhenReady(editor!, new Promise((r) => (ready = r)));
    await goTo("b");
    expect(editor!.getText()).toBe("uno due");
    await act(async () => {
      ready({ src: "localfile://foto.png", relativeSrc: "assets/foto.png" });
      await done;
    });
    await pause(300);
    expect(editor!.getHTML()).toBe("<p>altro</p>");
    expect(tabOf("a").content).toMatch(/^<p>uno due<\/p>.*foto\.png/);
    expect(tabOf("a").isUnsaved).toBe(true);
    vi.unstubAllGlobals();
    await goTo("a");
    expect(editor!.getHTML()).toContain("foto.png");
  });

  it("pasted, at the place it was pasted even if more is typed before it", async () => {
    const [editor] = await mount([sheet("a", "/doc/a.md", "<p>uno</p><p>due</p>")]);
    act(() => void editor!.commands.setTextSelection(4));
    const release = hold("write_binary_file");
    paste(editor!);
    await pause(5);
    act(() => editor!.view.dispatch(editor!.state.tr.insertText("prima ", 1)));
    release();
    await pause();
    expect(editor!.getHTML()).toMatch(/^<p>prima uno<\/p>.*foto\.png.*<p>due<\/p>/);
  });

  it("pasted in the pane that is not the active one, next to that pane's document", async () => {
    const [, right] = await mount([sheet("a", "/doc/a.md", "<p>uno</p>")], [sheet("b", "/altrove/b.md", "<p>altro</p>")]);
    paste(right!);
    await pause();
    expect(files()).toContain("/altrove/assets");
    expect(files()).not.toContain("/doc/assets");
  });

  it("chosen from a file", async () => {
    const [editor] = await mount([sheet("a", "/doc/a.md", "<p>uno</p>"), sheet("b", "/altrove/b.md", "<p>altro</p>")]);
    let choose!: (path: string) => void;
    vi.mocked(openDialog).mockImplementation(() => new Promise((r) => (choose = r as never)));
    await act(async () => void insertImageWhenReady(editor!, pickImageFile(editor!)));
    await pause();
    await goTo("b");
    choose("/foto/gatto.png");
    await pause();
    expect(editor!.getHTML()).toBe("<p>altro</p>");
    expect(tabOf("a").content).toContain("gatto.png");
    expect(files()).toContain("/doc/assets");
    expect(files()).not.toContain("/altrove/assets");
  });

  it("is not added when its file cannot be copied, and the user knows", async () => {
    const [editor] = await mount([sheet("a", "/doc/a.md", "<p>uno</p>")]);
    vi.mocked(openDialog).mockResolvedValue("/foto/gatto.png" as never);
    vi.mocked(invoke).mockImplementation(async (cmd: string) => {
      if (cmd === "copy_image_file") throw "Source file not found";
      return null;
    });
    const error = vi.spyOn(toast, "error");
    await act(async () => void insertImageWhenReady(editor!, pickImageFile(editor!)));
    await pause();
    expect(error).toHaveBeenCalledWith(expect.any(String), { description: "Source file not found" });
    expect(editor!.getHTML()).toBe("<p>uno</p>");
  });

  /** Asks for a picture by address, and confirms the dialog. */
  async function askByUrl(editor: Editor) {
    await act(async () => void insertImageWhenReady(editor, askForImage(editor, "url")));
    await pause(80);
    const field = document.querySelector<HTMLInputElement>("[role=dialog] input[type=text]")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "https://esempio.it/gatto.png");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    await pause();
  }

  const holdDownload = () => hold("download_image", { fileName: "gatto.png", mime: "image/png" });

  it("downloaded from an address", async () => {
    const [editor] = await mount([sheet("a", "/doc/a.md", "<p>uno</p>"), sheet("b", "/altrove/b.md", "<p>altro</p>")]);
    const release = holdDownload();
    await askByUrl(editor!);
    await goTo("b");
    release();
    await pause();
    expect(editor!.getHTML()).toBe("<p>altro</p>");
    expect(tabOf("a").content).toContain("assets/gatto.png");
    expect(files()).toContain("/doc/assets");
    expect(files()).not.toContain("/altrove/assets");
    expect(useAppStore.getState().imageInsertDialogMode).toBeNull();
  });

  it("is not added when the dialog is cancelled during the download", async () => {
    const [editor] = await mount([sheet("a", "/doc/a.md", "<p>uno</p>")]);
    const release = holdDownload();
    await askByUrl(editor!);
    const cancel = document.querySelector<HTMLButtonElement>("[role=dialog] button")!;
    await act(async () => cancel.click());
    release();
    await pause();
    expect(editor!.getHTML()).toBe("<p>uno</p>");
  });

  it("shows no bar of the text when a picture is selected", async () => {
    const [editor] = await mount([sheet("a", "/doc/a.md", '<p>uno</p><img src="localfile://a.png">')]);
    const bar = () => document.querySelector(".lettera-bubble-toolbar");
    // The keys: in jsdom the text has no place on the screen, so it is given one.
    vi.spyOn(editor!.view, "coordsAtPos").mockReturnValue({ left: 10, right: 20, top: 10, bottom: 20 });
    const select = async (change: () => void) => {
      await act(async () => {
        editor!.view.dom.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", shiftKey: true, bubbles: true }));
        change();
      });
      await pause(60);
    };
    await select(() => editor!.commands.setTextSelection({ from: 1, to: 4 }));
    expect(bar()).not.toBeNull();
    await select(() => editor!.commands.setNodeSelection(5));
    await pause(400);
    expect(bar()).toBeNull();
  });

  it("cropped, when the other document has a picture in the same place", async () => {
    const image = (name: string) => `<img src="localfile://${name}">`;
    const [editor] = await mount([sheet("a", "/doc/a.md", image("a.png")), sheet("b", "/doc/b.md", image("b.png"))]);
    await act(async () => void editor!.commands.setNodeSelection(0));
    await pause();
    const menu = host.querySelector<HTMLElement>("[aria-haspopup=menu]")!;
    await act(async () => menu.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    await pause();
    const crop = document.querySelector<HTMLElement>("[role=menuitem]")!;
    await act(async () => crop.click());
    await pause();
    const release = hold("write_binary_file");
    await act(async () => void applyCrop(new Blob([new Uint8Array([1])])));
    await goTo("b");
    release();
    await pause();
    expect(editor!.getHTML()).toContain("b.png");
    expect(editor!.getHTML()).not.toContain("cropped");
    expect(tabOf("b").isUnsaved).toBe(false);
    expect(tabOf("a").content).toContain("cropped");
  });
});
