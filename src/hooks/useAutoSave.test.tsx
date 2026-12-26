import { act, useEffect } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useAppStore, type Tab } from "@/stores/app-store";
import { reportSaveError } from "@/lib/tauri";
import { useAutoSave } from "./useAutoSave";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const saveTab = vi.fn(async (saved: Tab) => useAppStore.getState().updateTab(saved.id, { isUnsaved: false }));
vi.mock("@/lib/tauri", () => ({
  saveTab: (saved: Tab) => saveTab(saved),
  reportSaveError: vi.fn(async () => {}),
  getFileMtime: vi.fn(async () => null),
}));

const tab = (id: string, content = "<p>testo</p>"): Tab => ({ id, path: "/notes/chapter.md", title: "chapter", content, isUnsaved: true });

describe("useAutoSave while the user keeps typing", () => {
  let root: Root | null = null;
  afterEach(() => {
    act(() => root?.unmount());
    saveTab.mockClear();
    vi.useRealTimers();
  });

  /** Mounts the autosave of a document with unsaved edits; returns the edit signal its editor would send. */
  function mount(interval: number) {
    vi.useFakeTimers();
    useAppStore.setState({
      panes: [{ tabs: [tab("left")], activeTabId: "left" }, { tabs: [], activeTabId: null }],
      activePaneIndex: 0,
      settings: { ...useAppStore.getState().settings, autoSaveInterval: interval },
    });
    const listeners = new Set<() => void>();
    const onEdit = (listener: () => void) => {
      listeners.add(listener);
      return () => void listeners.delete(listener);
    };
    function Probe() {
      useAutoSave(0, onEdit);
      return null;
    }
    const container = createRoot(document.createElement("div"));
    root = container;
    act(() => container.render(<Probe />));
    return () => listeners.forEach((l) => l());
  }

  const advance = (ms: number) => act(async () => void (await vi.advanceTimersByTimeAsync(ms)));

  it("waits for a pause in the typing, as the setting says", async () => {
    const edit = mount(2000);
    await advance(1500);
    edit();
    await advance(1500);
    expect(saveTab).not.toHaveBeenCalled();
    await advance(600);
    expect(saveTab).toHaveBeenCalledTimes(1);
  });

  it("still saves within 30 seconds when the typing never pauses", async () => {
    const edit = mount(2000);
    for (let t = 0; t < 29_500; t += 500) {
      await advance(500);
      edit();
    }
    expect(saveTab).not.toHaveBeenCalled();
    await advance(1000);
    expect(saveTab).toHaveBeenCalledTimes(1);
  });

  it("tries again by itself after a save that failed, and says so once", async () => {
    mount(2000);
    saveTab.mockRejectedValueOnce(new Error("no disk")).mockRejectedValueOnce(new Error("no disk"));
    vi.mocked(reportSaveError).mockClear();
    await advance(2000);
    expect(saveTab).toHaveBeenCalledTimes(1);
    await advance(20_000);
    expect(saveTab).toHaveBeenCalledTimes(3);
    expect(useAppStore.getState().panes[0].tabs[0]!.isUnsaved).toBe(false);
    expect(reportSaveError).toHaveBeenCalledTimes(1);
    await advance(20_000);
    expect(saveTab).toHaveBeenCalledTimes(3);
  });

  it("without edit signals, saves after the interval as before", async () => {
    mount(2000);
    await advance(2100);
    expect(saveTab).toHaveBeenCalledTimes(1);
  });
});

describe("useAutoSave with the same document in both panes", () => {
  let root: Root | null = null;
  afterEach(() => {
    act(() => root?.unmount());
    saveTab.mockClear();
  });

  /** Mounts the autosave of `paneIndex` and returns its `save`. */
  function mount(paneIndex: 0 | 1) {
    const handle: { save?: () => Promise<void> } = {};
    function Probe() {
      const { save } = useAutoSave(paneIndex);
      useEffect(() => {
        handle.save = save;
      }, [save]);
      return null;
    }
    const container = createRoot(document.createElement("div"));
    root = container;
    act(() => container.render(<Probe />));
    return () => handle.save!();
  }

  it("leaves the save to the pane being written in", async () => {
    useAppStore.setState({
      panes: [
        { tabs: [tab("left", "<p>On the</p>")], activeTabId: "left" },
        { tabs: [tab("right", "<p>On the </p>")], activeTabId: "right" },
      ],
      activePaneIndex: 1,
    });

    const saveLeft = mount(0);
    await act(saveLeft);
    expect(saveTab).not.toHaveBeenCalled();

    act(() => root?.unmount());
    const saveRight = mount(1);
    await act(saveRight);
    expect(saveTab).toHaveBeenCalledWith(expect.objectContaining({ id: "right", content: "<p>On the </p>" }));
  });
});
