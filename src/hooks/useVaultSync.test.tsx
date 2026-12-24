import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  files: new Map<string, string>(),
  documents: new Map<string, string>(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  propagated: [] as string[],
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args?: { key?: string }) => {
    if (command === "sync_get_file") {
      const content = mocks.documents.get(args!.key!);
      return content === undefined ? null : { id: "1", path: args!.key, content };
    }
    return command === "sync_list_files" ? [] : null;
  },
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (name: string, run: (event: { payload: unknown }) => void) => {
    mocks.listeners.set(name, run);
    return () => mocks.listeners.delete(name);
  },
}));
vi.mock("@/hooks/useCaseInsensitiveFs", () => ({ useCaseInsensitiveFs: () => true }));
vi.mock("@/lib/tauri", () => ({
  atomicWriteFile: async (path: string, text: string) => void mocks.files.set(path, text),
  createDirectory: async () => {},
  deletePath: async (path: string, options?: { propagate?: boolean }) => {
    mocks.files.delete(path);
    if (options?.propagate !== false) mocks.propagated.push(path);
  },
  fileExists: async (path: string) => path === "/vault" || mocks.files.has(path),
  listVaultFiles: async () => [],
  readFile: async (path: string) => mocks.files.get(path) ?? "",
  registerTrustedScope: async () => {},
  renamePath: async (from: string, to: string, options?: { propagate?: boolean }) => {
    mocks.files.set(to, mocks.files.get(from)!);
    mocks.files.delete(from);
    if (options?.propagate !== false) mocks.propagated.push(from);
  },
}));

import { useAppStore } from "@/stores/app-store";
import { useVaultSync } from "./useVaultSync";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;
const send = (name: string, payload: unknown) => mocks.listeners.get(`sync://${name}`)!({ payload });
const onDisk = () => Object.fromEntries(mocks.files);

describe("what another device does to the files of the vault", () => {
  beforeEach(async () => {
    [mocks.files, mocks.documents, mocks.listeners].forEach((map) => map.clear());
    mocks.propagated.length = 0;
    useAppStore.setState((s) => ({ settings: { ...s.settings, vaultFolder: "/vault" } }));
    root = createRoot(document.createElement("div"));
    await act(async () => root.render(createElement(() => (useVaultSync(), null))));
    await vi.waitFor(() => expect(mocks.listeners.size).toBe(3));
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("moves a file that was renamed there, and says nothing back", async () => {
    mocks.files.set("/vault/uno.md", "testo");
    mocks.documents.set("a/due.md", "testo nuovo");
    send("document-moved", { from: "uno.md", to: "a/due.md" });
    send("document-updated", { id: "1", path: "a/due.md" });
    await vi.waitFor(() => expect(onDisk()).toEqual({ "/vault/a/due.md": "testo nuovo" }));
    expect(mocks.propagated).toEqual([]);
  });

  it("does not write over a file that has the new name already", async () => {
    mocks.files.set("/vault/uno.md", "testo");
    mocks.files.set("/vault/due.md", "altro");
    send("document-moved", { from: "uno.md", to: "due.md" });
    await vi.waitFor(() => expect(onDisk()).toEqual({ "/vault/due.md": "altro" }));
  });

  it("does not touch what this device would never send", async () => {
    mocks.files.set("/vault/uno.md", "testo");
    mocks.documents.set(".lettera/history/x.md", "no");
    mocks.documents.set("programma.sh", "no");
    mocks.documents.set("due.md", "sì");
    send("document-moved", { from: "uno.md", to: "uno.sh" });
    send("document-updated", { id: "1", path: ".lettera/history/x.md" });
    send("document-updated", { id: "2", path: "programma.sh" });
    send("document-updated", { id: "3", path: "due.md" });
    await vi.waitFor(() => expect(mocks.files.has("/vault/due.md")).toBe(true));
    expect(Object.keys(onDisk())).toEqual(["/vault/uno.md", "/vault/due.md"]);
  });
});
