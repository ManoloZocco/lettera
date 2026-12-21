import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { ask } from "@tauri-apps/plugin-dialog";
import { useAppStore, type Tab } from "@/stores/app-store";
import { VersionHistoryPanel } from "./VersionHistoryPanel";

const { restoreVersion, listVersions } = vi.hoisted(() => ({ restoreVersion: vi.fn(), listVersions: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: vi.fn() }));
vi.mock("@/lib/history-store", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/history-store")>()),
  listVersions,
  restoreVersion,
  applyRestoredVersion: vi.fn(),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const sheet = (id: string, content: string): Tab => ({ id, path: `/doc/${id}.md`, title: id, content, isUnsaved: false, frontmatter: `titolo: ${id}` });

const version = (name: string) => ({ name, path: `/versioni/${name}`, date: new Date(0), size: 3 });

let root: Root;
let host: HTMLDivElement;

beforeEach(async () => {
  useAppStore.setState(useAppStore.getInitialState());
  listVersions.mockReset().mockResolvedValue([version("v1")]);
  const tabs = [sheet("a", "<p>uno</p>"), sheet("b", "<p>altro</p>")];
  useAppStore.setState((s) => ({
    settings: { ...s.settings, versionHistory: true, vaultFolder: "/doc" },
    panes: [{ tabs, activeTabId: "a" }, { tabs: [], activeTabId: null }],
    tabs,
    activeTabId: "a",
    currentFile: "/doc/a.md",
    fileContent: "<p>uno</p>",
  }));
  host = document.createElement("div");
  root = createRoot(host);
  await act(async () => root.render(<VersionHistoryPanel />));
});

afterEach(() => act(() => root.unmount()));

// Restoring keeps the text it replaces as a version of its own: that text has
// to be this document's, whatever is on screen when the question is answered.
it("keeps the text of the document being restored, not of the one on screen by then", async () => {
  let answer!: (yes: boolean) => void;
  vi.mocked(ask).mockImplementation(() => new Promise((r) => (answer = r)));
  restoreVersion.mockResolvedValue("zero\n");
  const [restore] = [...host.querySelectorAll("button")].slice(-1) as [HTMLButtonElement];
  await act(async () => restore.click());
  await act(async () => useAppStore.getState().switchTabInPane("b", 0));
  await act(async () => answer(true));
  expect(restoreVersion).toHaveBeenCalledTimes(1);
  const [path, , text] = restoreVersion.mock.calls[0]!;
  expect(path).toBe("/doc/a.md");
  expect(text).toContain("uno");
  expect(text).toContain("titolo: a");
  expect(text).not.toContain("altro");
});

// Restoring from the list of another document would put its text in this one.
it("lists only the versions of the document in front, however late the others arrive", async () => {
  const rows = () => host.querySelectorAll("li").length;
  let late!: (list: unknown[]) => void;
  listVersions.mockImplementation((path: string) =>
    path === "/doc/b.md" ? new Promise((r) => (late = r)) : Promise.resolve([version("v1")]),
  );
  await act(async () => useAppStore.getState().switchTabInPane("b", 0));
  await act(async () => useAppStore.getState().switchTabInPane("a", 0));
  expect(rows()).toBe(1);
  await act(async () => late([version("x1"), version("x2")]));
  expect(rows()).toBe(1);
});
