import { beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore, type Tab } from "@/stores/app-store";

const saveJsonFile = vi.fn(async () => {});
vi.mock("@/lib/tauri", () => ({
  getConfigDir: vi.fn(async () => "/config"),
  saveJsonFile: (...args: unknown[]) => saveJsonFile(...(args as [])),
}));

const tab = (id: string, path: string, content = ""): Tab => ({ id, path, title: id, content, isUnsaved: true });

describe("persistSessionIfChanged", () => {
  beforeEach(() => {
    vi.resetModules();
    saveJsonFile.mockClear();
  });

  // While the user types, the open tabs change on every content sync, but the
  // session (which files are open, where) does not: no need to write it again.
  it("does not write session.json again when the session has not changed", async () => {
    const { persistSessionIfChanged } = await import("./session");
    useAppStore.setState({ panes: [{ tabs: [tab("a", "/n/a.md")], activeTabId: "a" }, { tabs: [], activeTabId: null }] });
    await persistSessionIfChanged(useAppStore.getState());
    useAppStore.setState({ panes: [{ tabs: [tab("a", "/n/a.md", "<p>testo</p>")], activeTabId: "a" }, { tabs: [], activeTabId: null }] });
    await persistSessionIfChanged(useAppStore.getState());
    expect(saveJsonFile).toHaveBeenCalledTimes(1);
  });

  it("writes it when a file is opened", async () => {
    const { persistSessionIfChanged } = await import("./session");
    useAppStore.setState({ panes: [{ tabs: [tab("a", "/n/a.md")], activeTabId: "a" }, { tabs: [], activeTabId: null }] });
    await persistSessionIfChanged(useAppStore.getState());
    useAppStore.setState({ panes: [{ tabs: [tab("a", "/n/a.md"), tab("b", "/n/b.md")], activeTabId: "b" }, { tabs: [], activeTabId: null }] });
    await persistSessionIfChanged(useAppStore.getState());
    expect(saveJsonFile).toHaveBeenCalledTimes(2);
    expect(saveJsonFile).toHaveBeenLastCalledWith("/config/session.json", expect.objectContaining({ panes: [{ paths: ["/n/a.md", "/n/b.md"], activePath: "/n/b.md" }, expect.anything()] }));
  });

  it("persistSessionNow always writes, as before quitting or updating", async () => {
    const { persistSessionNow } = await import("./session");
    useAppStore.setState({ panes: [{ tabs: [tab("a", "/n/a.md")], activeTabId: "a" }, { tabs: [], activeTabId: null }] });
    await persistSessionNow(useAppStore.getState());
    await persistSessionNow(useAppStore.getState());
    expect(saveJsonFile).toHaveBeenCalledTimes(2);
  });
});
