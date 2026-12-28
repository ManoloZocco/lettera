import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type MenuHandler = (event: { payload: { id: string } }) => void;
const tauri = vi.hoisted(() => ({
  onMenu: null as MenuHandler | null,
  exit: vi.fn(async () => {}),
  hide: vi.fn(async () => {}),
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ onCloseRequested: async () => () => {}, destroy: vi.fn(), hide: tauri.hide }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_: string, handler: MenuHandler) => {
    tauri.onMenu = handler;
    return () => (tauri.onMenu = null);
  },
}));
vi.mock("@tauri-apps/plugin-process", () => ({ exit: tauri.exit }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ message: vi.fn(), save: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn() }));
vi.mock("@/lib/document-saved", () => ({ noteDocumentSaved: vi.fn() }));
vi.mock("@/lib/platform", async (importOriginal) => ({
  ...(await importOriginal<typeof import("@/lib/platform")>()),
  getDesktopPlatform: async () => "macos",
}));
vi.mock("sonner", () => ({ toast: Object.assign(vi.fn(), { error: vi.fn(), success: vi.fn() }) }));

import { invoke } from "@tauri-apps/api/core";
import { message, save } from "@tauri-apps/plugin-dialog";
import "@/i18n";
import { NEW_FILE } from "@/lib/path-utils";
import { useAppStore, type Tab } from "@/stores/app-store";
import { useCloseGuard } from "./useCloseGuard";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const doc: Tab = { id: "uno", path: "/x/uno.md", title: "uno", content: "<p>ciao</p>", isUnsaved: true };

function Harness() {
  useCloseGuard();
  return null;
}

let root: Root;

async function start(tab: Tab) {
  useAppStore.setState({
    panes: [{ tabs: [tab], activeTabId: tab.id }, { tabs: [], activeTabId: null }],
    tabs: [tab],
    activeTabId: tab.id,
  });
  root = createRoot(document.createElement("div"));
  await act(async () => root.render(<Harness />));
  await vi.waitFor(() => expect(invoke).toHaveBeenCalledWith("guard_quit", { isGuarded: true }));
}

const choose = (id: string) => tauri.onMenu!({ payload: { id } });
const settle = () => act(async () => void (await new Promise((resolve) => setTimeout(resolve, 30))));

function answer(button: "yes" | "no" | "cancel") {
  vi.mocked(message).mockImplementation(async (_text, options) => (options as unknown as { buttons: Record<string, string> }).buttons[button]!);
}

beforeEach(() => {
  vi.clearAllMocks();
  vi.mocked(invoke).mockImplementation(async (cmd) => (cmd === "get_config_dir" ? "/config" : undefined));
});
afterEach(() => {
  act(() => root.unmount());
  useAppStore.setState(useAppStore.getInitialState());
});

describe("Esci dal menu", () => {
  it("senza modifiche esce subito, e su Mac non si limita a nascondere la finestra", async () => {
    await start({ ...doc, isUnsaved: false });
    choose("file.new");
    await settle();
    expect(tauri.exit).not.toHaveBeenCalled();
    choose("app.quit");
    await vi.waitFor(() => expect(tauri.exit).toHaveBeenCalledExactlyOnceWith(0));
    expect(message).not.toHaveBeenCalled();
    expect(tauri.hide).not.toHaveBeenCalled();
  });

  it("con modifiche non salvate chiede, una volta sola, e «Annulla» lascia tutto com'è", async () => {
    await start(doc);
    answer("cancel");
    choose("app.quit");
    choose("app.quit");
    await settle();
    expect(message).toHaveBeenCalledOnce();
    expect(tauri.exit).not.toHaveBeenCalled();
    // Then it can be asked again.
    choose("app.quit");
    await settle();
    expect(message).toHaveBeenCalledTimes(2);
  });

  it("«Scarta» esce senza scrivere il documento", async () => {
    await start(doc);
    answer("no");
    choose("app.quit");
    await vi.waitFor(() => expect(tauri.exit).toHaveBeenCalledOnce());
    expect(invoke).not.toHaveBeenCalledWith("atomic_write_file", expect.objectContaining({ path: doc.path }));
  });

  it("«Salva e chiudi» scrive il documento, poi esce", async () => {
    await start(doc);
    answer("yes");
    let wasWritten = false;
    tauri.exit.mockImplementationOnce(async () => {
      wasWritten = vi.mocked(invoke).mock.calls.some(
        ([cmd, args]) => cmd === "atomic_write_file" && (args as { path: string }).path === doc.path,
      );
    });
    choose("app.quit");
    await vi.waitFor(() => expect(tauri.exit).toHaveBeenCalledOnce());
    expect(wasWritten).toBe(true);
  });

  it("«Salva e chiudi» non esce se resta un foglio senza titolo", async () => {
    await start({ ...doc, path: NEW_FILE });
    answer("yes");
    vi.mocked(save).mockResolvedValueOnce(null).mockResolvedValueOnce("/x/nuovo.md");
    choose("app.quit");
    await settle();
    expect(save).toHaveBeenCalledOnce();
    expect(tauri.exit).not.toHaveBeenCalled();
    // The second time the user says where it goes.
    choose("app.quit");
    await vi.waitFor(() => expect(tauri.exit).toHaveBeenCalledOnce());
  });

  it("quando la pagina se ne va, Esci torna a chiudere l'app da solo", async () => {
    await start(doc);
    act(() => root.unmount());
    expect(invoke).toHaveBeenLastCalledWith("guard_quit", { isGuarded: false });
    expect(tauri.onMenu).toBeNull();
  });
});
