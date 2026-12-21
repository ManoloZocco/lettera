import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";

let now = Date.now();
const state = () => useAppStore.getState();

describe("newFile", () => {
  beforeEach(() => {
    vi.useFakeTimers({ now: (now += 1000), toFake: ["Date"] });
    useAppStore.setState(useAppStore.getInitialState());
  });

  afterEach(() => void vi.useRealTimers());

  // One press can arrive twice, from the menu and from the keyboard.
  it("opens one blank sheet when it is called twice in a row", () => {
    state().newFile();
    state().newFile();
    expect(state().panes[0].tabs).toHaveLength(1);
  });

  it("opens a document with its text right after a blank sheet, which stays blank", () => {
    state().newFile();
    state().newDocument("<p>importato</p>", "Relazione");
    const [blank, imported] = state().panes[0].tabs;
    expect(blank).toMatchObject({ path: NEW_FILE, content: "" });
    expect(imported).toMatchObject({ path: NEW_FILE, content: "<p>importato</p>", title: "Relazione", isUnsaved: false });
    expect(state()).toMatchObject({ activeTabId: imported!.id, fileContent: "<p>importato</p>", documentTitle: "Relazione" });
  });
});
