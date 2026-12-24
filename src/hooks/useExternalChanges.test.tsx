import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/stores/app-store";
import { useExternalChanges } from "./useExternalChanges";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn() }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const root = createRoot(document.createElement("div"));
const reload = vi.fn(async () => true);

beforeEach(async () => {
  reload.mockClear();
  const tab = { id: "a", path: "/x/a.md", title: "a", content: "<p>a</p>", isUnsaved: false, lastKnownMtime: 100 };
  useAppStore.setState({ panes: [{ tabs: [tab], activeTabId: "a" }, { tabs: [], activeTabId: null }], reloadTabFromDisk: reload });
  await act(async () => root.render(createElement(() => (useExternalChanges(), null))));
});
afterEach(() => useAppStore.setState(useAppStore.getInitialState()));

it.each([[99, 1], [100, 0], [101, 1]])("un file con data %i invece di 100 si rilegge %i volte", async (mtime, times) => {
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "get_file_mtime" ? mtime : undefined));
  await act(async () => {
    window.dispatchEvent(new Event("focus"));
    await new Promise((r) => setTimeout(r, 0));
  });
  expect(reload).toHaveBeenCalledTimes(times);
});
