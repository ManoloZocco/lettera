import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "@/stores/app-store";
import { Titlebar } from "./Titlebar";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, opts?: unknown) =>
      typeof opts === "string" ? opts : opts && typeof opts === "object" && "title" in opts ? `${key}:${(opts as { title: string }).title}` : key,
  }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));

const tab = (id: string, title: string, isUnsaved = false) => ({
  id,
  path: `/ws/${title}.md`,
  content: "",
  title,
  isUnsaved,
});

describe("Titlebar tabs", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    root = null;
    container = null;
    useAppStore.setState({ tabs: [], activeTabId: null });
  });

  function render() {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(<Titlebar />);
    });
  }

  const tabs = () => Array.from(container!.querySelectorAll<HTMLElement>('[role="tab"]'));
  const key = (el: HTMLElement, k: string, init: KeyboardEventInit = {}) =>
    act(() => {
      el.dispatchEvent(new KeyboardEvent("keydown", { key: k, bubbles: true, ...init }));
    });

  it("is a labelled tablist, with the active tab selected and the only tab stop", () => {
    useAppStore.setState({ tabs: [tab("a", "Uno"), tab("b", "Due")], activeTabId: "b" });
    render();
    expect(container!.querySelector('[role="tablist"]')?.getAttribute("aria-label")).toBe("tabs.list");
    expect(tabs().map((t) => [t.textContent, t.getAttribute("aria-selected"), t.tabIndex])).toEqual([
      ["Uno", "false", -1],
      ["Due", "true", 0],
    ]);
  });

  it("calls an imported document by the name of its file, and an empty one untitled", () => {
    const fresh = (id: string, title: string) => ({ ...tab(id, title), path: "__new__" });
    useAppStore.setState({ tabs: [fresh("a", "Tesi finale"), fresh("b", "Untitled")], activeTabId: "b" });
    render();
    expect(tabs().map((t) => t.textContent)).toEqual(["Tesi finale", "editor.untitled"]);
  });

  it("says which tabs have unsaved changes", () => {
    useAppStore.setState({ tabs: [tab("a", "Uno", true), tab("b", "Due")], activeTabId: "b" });
    render();
    expect(tabs()[0]!.textContent).toContain("tabs.unsaved");
    expect(tabs()[1]!.textContent).not.toContain("tabs.unsaved");
  });

  it("opens the focused tab with Enter and reorders with Alt+arrow", () => {
    useAppStore.setState({ tabs: [tab("a", "Uno"), tab("b", "Due")], activeTabId: "b" });
    render();
    key(tabs()[0]!, "Enter");
    expect(useAppStore.getState().activeTabId).toBe("a");

    key(tabs()[0]!, "ArrowRight", { altKey: true });
    expect(useAppStore.getState().tabs.map((t) => t.id)).toEqual(["b", "a"]);
  });

  it("renames the focused tab with F2, into a labelled field", () => {
    useAppStore.setState({ tabs: [tab("a", "Uno")], activeTabId: "a" });
    render();
    key(tabs()[0]!, "F2");
    const input = container!.querySelector<HTMLInputElement>("input");
    expect(input?.getAttribute("aria-label")).toBe("tabs.renameLabel");
    expect(input?.value).toBe("Uno");
  });

  it("opens in the other pane also a document that has no file", async () => {
    const untitled = { ...tab("a", "Appunti", true), path: "__new__", content: "<p>ciao</p>" };
    const panes: ReturnType<typeof useAppStore.getState>["panes"] = [
      { tabs: [untitled], activeTabId: "a" },
      { tabs: [], activeTabId: null },
    ];
    useAppStore.setState({ panes, tabs: [untitled], activeTabId: "a", activePaneIndex: 0, splitMode: "none" });
    render();
    act(() => {
      tabs()[0]!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 10, clientY: 10 }));
    });
    const item = Array.from(document.querySelectorAll<HTMLElement>('[role="menuitem"]')).find(
      (i) => i.textContent === "split.openInOtherPane",
    );
    await act(async () => item!.click());

    const state = useAppStore.getState();
    expect(state.splitMode).toBe("horizontal");
    expect(state.activePaneIndex).toBe(1);
    expect(state.panes[1].tabs.map((t) => [t.title, t.content, t.isUnsaved])).toEqual([["Appunti", "<p>ciao</p>", true]]);
    act(() => useAppStore.setState({ panes: [{ tabs: [], activeTabId: null }, { tabs: [], activeTabId: null }], activePaneIndex: 0, splitMode: "none" }));
  });

  it("is a banner landmark", () => {
    useAppStore.setState({ tabs: [tab("a", "Uno")], activeTabId: "a" });
    render();
    expect(container!.querySelector("header")).not.toBeNull();
  });
});
