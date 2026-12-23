import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore, type Tab } from "@/stores/app-store";
import { renamePath } from "@/lib/tauri";
import { PaneTabBar } from "./PaneTabBar";

vi.mock("@/lib/tauri", async (original) => ({ ...(await original<object>()), renamePath: vi.fn() }));

vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, opts?: unknown) =>
      opts && typeof opts === "object" && "pane" in opts ? `${key}:${(opts as { pane: number }).pane}` : key,
  }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));

const tab = (id: string, title: string, isUnsaved = false): Tab => ({
  id,
  path: `/ws/${title}.md`,
  content: "",
  title,
  isUnsaved,
});

describe("PaneTabBar", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  beforeEach(() => {
    useAppStore.setState(useAppStore.getInitialState());
    useAppStore.setState({
      splitMode: "horizontal",
      activePaneIndex: 0,
      panes: [
        { tabs: [tab("a", "Uno", true), tab("b", "Due")], activeTabId: "b" },
        { tabs: [], activeTabId: null },
      ],
    });
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<PaneTabBar paneIndex={0} />);
    });
  });

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    root = null;
    container = null;
  });

  const tabs = () => Array.from(container!.querySelectorAll<HTMLElement>('[role="tab"]'));
  const key = (el: HTMLElement, k: string, init: KeyboardEventInit = {}) =>
    act(() => {
      el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, ...init }));
    });

  it("calls an imported document by the name of its file, and an empty one untitled", () => {
    const fresh = (id: string, title: string) => ({ ...tab(id, title), path: "__new__" });
    act(() =>
      useAppStore.setState({
        panes: [
          { tabs: [fresh("a", "Tesi finale"), fresh("b", "Untitled")], activeTabId: "b" },
          { tabs: [], activeTabId: null },
        ],
      }),
    );
    expect(tabs().map((t) => t.textContent)).toEqual(["Tesi finale", "editor.untitled"]);
  });

  it("is a labelled tablist with one tab stop, the selected tab", () => {
    expect(container!.querySelector('[role="tablist"]')?.getAttribute("aria-label")).toBe("tabs.listPane:1");
    expect(tabs().map((t) => [t.getAttribute("aria-selected"), t.tabIndex])).toEqual([
      ["false", -1],
      ["true", 0],
    ]);
  });

  it("says which tab has unsaved changes", () => {
    expect(tabs()[0]!.textContent).toContain("tabs.unsaved");
    expect(tabs()[1]!.textContent).not.toContain("tabs.unsaved");
  });

  it("keeps its close buttons out of the accessibility tree", () => {
    const close = container!.querySelector(".pane-tab-close")!;
    expect(close.getAttribute("aria-hidden")).toBe("true");
    expect((close as HTMLElement).tabIndex).toBe(-1);
  });

  it("opens the focused tab with Enter and reorders with Alt+arrow", () => {
    key(tabs()[0]!, "Enter");
    expect(useAppStore.getState().panes[0].activeTabId).toBe("a");
    key(tabs()[0]!, "ArrowRight", { altKey: true });
    expect(useAppStore.getState().panes[0].tabs.map((t) => t.id)).toEqual(["b", "a"]);
  });

  it("renames with F2 into a labelled field", () => {
    key(tabs()[1]!, "F2");
    const field = container!.querySelector("input");
    expect(field?.getAttribute("aria-label")).toBe("tabs.renameLabel");
    expect(field?.value).toBe("Due");
  });

  it("gives the new name to the renamed tab, even if another one is active by then", async () => {
    let renamed: () => void = () => {};
    vi.mocked(renamePath).mockReturnValue(new Promise((resolve) => (renamed = () => resolve(undefined as never))));
    key(tabs()[1]!, "F2");
    const field = container!.querySelector("input")!;
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, "Tre");
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    act(() => void field.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    act(() => useAppStore.getState().switchTabInPane("a", 0));
    await act(async () => renamed());

    const [a, b] = useAppStore.getState().panes[0].tabs;
    expect(renamePath).toHaveBeenCalledWith("/ws/Due.md", "/ws/Tre.md");
    expect(b).toMatchObject({ path: "/ws/Tre.md", title: "Tre" });
    expect(a).toMatchObject({ path: "/ws/Uno.md", title: "Uno" });
  });
});
