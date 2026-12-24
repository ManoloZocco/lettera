import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore, type FileEntry, type Tab } from "@/stores/app-store";
import { FileContextMenu } from "./FileContextMenu";
import { FileTree } from "./FileTree";
import { FileTreeContext, type FileTreeCtxValue } from "./FileTreeContext";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (key: string, values?: { name?: string; n?: number }) =>
      key === "fileMenu.copyName" ? `${values?.name} (copia)` : key === "fileMenu.copyNameN" ? `${values?.name} (copia ${values?.n})` : key,
  }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));

const ask = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask }));

const disk = vi.hoisted(() => ({
  copyFile: vi.fn(),
  deletePath: vi.fn(),
  deletePathPermanently: vi.fn(),
  fileExists: vi.fn(),
  readDirectory: vi.fn(),
  renamePath: vi.fn(),
}));
vi.mock("@/lib/tauri", async (original) => ({ ...(await original<typeof import("@/lib/tauri")>()), ...disk }));

let root: Root;
let container: HTMLDivElement;

beforeEach(() => {
  for (const command of Object.values(disk)) command.mockReset().mockResolvedValue(undefined);
  disk.readDirectory.mockResolvedValue([]);
  ask.mockReset().mockResolvedValue(true);
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

async function choose(path: string, item: string) {
  await act(async () => root.render(<FileContextMenu x={0} y={0} targetPath={path} isDirectory={false} onClose={() => {}} />));
  const button = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((el) => el.textContent?.includes(item));
  await act(async () => button!.click());
}

const tab = (id: string, path: string, isUnsaved = false): Tab => ({ id, path, content: "", title: id, isUnsaved });

function open(...tabs: Tab[]) {
  const panes = useAppStore.getState().panes;
  useAppStore.setState({ panes: [{ ...panes[0], tabs, activeTabId: tabs[0]!.id }, { ...panes[1], tabs: [], activeTabId: null }] });
}

const openPaths = () => useAppStore.getState().panes.flatMap((pane) => pane.tabs).map((t) => t.path);

describe("il menu di un file", () => {
  it("duplica i byte, con un nome libero", async () => {
    disk.fileExists.mockResolvedValueOnce(true).mockResolvedValue(false);
    await choose("/libro/foto.png", "duplicate");
    await vi.waitFor(() => expect(disk.copyFile).toHaveBeenCalledWith("/libro/foto.png", "/libro/foto (copia 2).png"));
  });

  async function rename(path: string, name: string) {
    await choose(path, "rename");
    const input = container.querySelector("input")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, name);
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => void input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
  }

  it("rinominando non sposta il file per una barra nel nome", async () => {
    await rename("/libro/uno.md", "Cap. 1/2.md");
    expect(disk.renamePath).toHaveBeenCalledWith("/libro/uno.md", "/libro/Cap. 1-2.md");
  });

  it("rinominando senza estensione il file tiene la sua", async () => {
    await rename("/libro/uno.md", "Capitolo 1.2");
    expect(disk.renamePath).toHaveBeenCalledWith("/libro/uno.md", "/libro/Capitolo 1.2.md");
  });

  it("chiude la scheda di un file cestinato; con modifiche non salvate diventa senza titolo", async () => {
    open(tab("a", "/libro/uno.md"), tab("b", "/libro/due.md", true), tab("c", "/libro/tre.md"));
    await choose("/libro/uno.md", "delete");
    await vi.waitFor(() => expect(openPaths()).toEqual(["/libro/due.md", "/libro/tre.md"]));
    act(() => useAppStore.getState().closeDeletedTabs("/libro"));
    expect(openPaths()).toEqual(["__new__"]);
  });

  it("senza Cestino elimina solo dopo un'altra conferma", async () => {
    disk.deletePath.mockRejectedValue("NO_TRASH");
    ask.mockResolvedValueOnce(true).mockResolvedValueOnce(false);
    await choose("/rete/uno.md", "delete");
    await vi.waitFor(() => expect(ask).toHaveBeenCalledTimes(2));
    expect(disk.deletePathPermanently).not.toHaveBeenCalled();
    act(() => root.render(null));
    await choose("/rete/uno.md", "delete");
    await vi.waitFor(() => expect(disk.deletePathPermanently).toHaveBeenCalledWith("/rete/uno.md"));
  });

  it("di più file senza Cestino chiede una volta sola", async () => {
    disk.deletePath.mockRejectedValue("NO_TRASH");
    const paths = ["/rete/uno.md", "/rete/due.md"];
    await act(async () => root.render(<FileContextMenu x={0} y={0} targetPath={paths[0]!} isDirectory={false} multiPaths={paths} onClose={() => {}} />));
    const button = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((el) => el.textContent?.includes("delete"));
    await act(async () => button!.click());
    await vi.waitFor(() => expect(disk.deletePathPermanently.mock.calls.flat()).toEqual(paths));
    expect(ask).toHaveBeenCalledTimes(2);
  });

  it("mettendo in evidenza più file, quelli che lo erano già restano", async () => {
    const settings = useAppStore.getState().settings;
    useAppStore.setState({ settings: { ...settings, pinnedFiles: ["/libro/uno.md"] } });
    const paths = ["/libro/uno.md", "/libro/due.md"];
    await act(async () => root.render(<FileContextMenu x={0} y={0} targetPath={paths[0]!} isDirectory={false} multiPaths={paths} onClose={() => {}} />));
    const button = [...document.querySelectorAll<HTMLElement>('[role="menuitem"]')].find((el) => el.textContent?.includes("contextMenu.pin"));
    await act(async () => button!.click());
    expect(useAppStore.getState().settings.pinnedFiles).toEqual(paths);
    useAppStore.setState({ settings });
  });
});

describe("l'albero dei file", () => {
  it("legge una cartella troppo profonda quando si apre", async () => {
    const deep: FileEntry = { name: "fondo", path: "/libro/a/b/c/fondo", isDirectory: true };
    disk.readDirectory.mockResolvedValue([{ name: "uno.md", path: `${deep.path}/uno.md`, isDirectory: false }]);
    await act(async () => root.render(<FileTree entries={[deep]} depth={1} />));
    expect(disk.readDirectory).not.toHaveBeenCalled();
    await act(async () => container.querySelector<HTMLElement>('[role="treeitem"]')!.click());
    await vi.waitFor(() => expect(container.textContent).toContain("uno"));
    expect(disk.readDirectory).toHaveBeenCalledWith(deep.path);
  });

  it("rinominando con F2 senza estensione il file tiene la sua", async () => {
    const entry: FileEntry = { name: "uno.md", path: "/libro/uno.md", isDirectory: false };
    const setEditingPath = vi.fn();
    const context: FileTreeCtxValue = {
      sortMode: "nameAsc",
      collapseVersion: 0,
      editingPath: entry.path,
      setEditingPath,
      selectedSet: new Set(),
      onFileClick: () => {},
      onRowContextMenu: () => false,
    };
    await act(async () => root.render(<FileTreeContext.Provider value={context}><FileTree entries={[entry]} depth={1} /></FileTreeContext.Provider>));
    const input = container.querySelector("input")!;
    await act(async () => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, "Capitolo 1.2");
      input.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await act(async () => void input.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true })));
    await vi.waitFor(() => expect(setEditingPath).toHaveBeenCalledWith(null));
    expect(disk.renamePath).toHaveBeenCalledExactlyOnceWith("/libro/uno.md", "/libro/Capitolo 1.2.md");
  });
});
