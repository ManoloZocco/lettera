import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({
  files: new Map<string, string>(),
  documents: new Map<string, string>(),
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  propagated: [] as string[],
  calls: [] as string[],
  written: [] as string[],
  /** The documents that this device never had in its file. */
  displaced: new Set<string>(),
  merged: new Set<string>(),
  moves: [] as [string, string][],
  readOnly: new Set<string>(),
  followed: [] as [string, string | null][],
  isThere: true,
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args: { key: string; onDisk?: string | null; create?: boolean; id: string; from: string; to: string | null }) => {
    mocks.calls.push(command);
    if (command === "sync_mirror_file") {
      const content = mocks.documents.get(args.key) ?? (args.create ? args.onDisk : null);
      if (content == null) return null;
      mocks.documents.set(args.key, content);
      const displaced = mocks.displaced.has(args.key) && args.onDisk != null && args.onDisk !== content;
      return { id: args.key, content, displaced, merged: mocks.merged.has(args.key), heads: [] };
    }
    if (command === "sync_vault_is_there") return mocks.isThere;
    if (command === "sync_pending_moves") return mocks.moves;
    if (command === "sync_file_moved") {
      mocks.moves = mocks.moves.filter(([from]) => from !== args.from);
      mocks.followed.push([args.from, args.to]);
    }
    if (command === "sync_file_written") mocks.written.push(args.id);
    return command === "sync_list_files" ? [...mocks.documents.keys()].map((path) => ({ path })) : null;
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
  atomicWriteFile: async (path: string, text: string) => {
    if (mocks.readOnly.has(path)) throw new Error("READ_ONLY_FILE");
    mocks.files.set(path, text);
  },
  copyFile: async (from: string, to: string) => void mocks.files.set(to, mocks.files.get(from)!),
  createDirectory: async () => {},
  saveInOrder: (_: string, save: () => Promise<void>) => save(),
  deletePathPermanently: async (path: string) => void mocks.files.delete(path),
  readDirectory: async (folder: string) =>
    [...mocks.files.keys()]
      .filter((path) => path.startsWith(`${folder}/`))
      .map((path) => ({ name: path.slice(folder.length + 1).split("/")[0] })),
  deletePath: async (path: string, options?: { propagate?: boolean }) => {
    mocks.files.delete(path);
    if (options?.propagate !== false) mocks.propagated.push(path);
  },
  fileExists: async (path: string) => path === "/vault" || [...mocks.files.keys()].some((file) => file.toLowerCase() === path.toLowerCase()),
  listVaultFiles: async () =>
    [...mocks.files.keys()].map((path) => ({ key: path.replace("/vault/", "") })),
  readFile: async (path: string) => mocks.files.get(path) ?? "",
  registerTrustedScope: async () => {},
  renamePath: async (from: string, to: string, options?: { propagate?: boolean }) => {
    // The disk makes no difference between capitals: a file goes in the folder that is there.
    const folder = to.slice(0, to.lastIndexOf("/") + 1);
    const there = [...mocks.files.keys()].find((path) => path.toLowerCase().startsWith(folder.toLowerCase()));
    const place = (there ?? to).slice(0, folder.length) + to.slice(folder.length);
    // A folder too, with all that is in it.
    for (const [path, text] of [...mocks.files]) {
      if (path !== from && !path.startsWith(`${from}/`)) continue;
      mocks.files.delete(path);
      mocks.files.set(place + path.slice(from.length), text);
    }
    if (options?.propagate !== false) mocks.propagated.push(from);
  },
}));

import { useAppStore } from "@/stores/app-store";
import { useSyncStore } from "@/stores/sync-store";
import { useVaultSync } from "./useVaultSync";

const keepVersion = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("@/lib/history-store", () => ({ keepVersion }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;
const send = (name: string, payload: unknown) => mocks.listeners.get(`sync://${name}`)!({ payload });
const onDisk = () => Object.fromEntries(mocks.files);

describe("what another device does to the files of the vault", () => {
  beforeEach(async () => {
    [mocks.files, mocks.documents, mocks.listeners, mocks.displaced, mocks.merged, mocks.readOnly].forEach((all) => all.clear());
    mocks.moves = [];
    mocks.followed = [];
    mocks.isThere = true;
    [mocks.propagated, mocks.calls, mocks.written].forEach((all) => (all.length = 0));
    keepVersion.mockClear();
    useAppStore.setState((s) => ({ settings: { ...s.settings, vaultFolder: "/vault" } }));
    root = createRoot(document.createElement("div"));
    await act(async () => root.render(createElement(() => (useVaultSync(), null))));
    await vi.waitFor(() => expect(mocks.listeners.size).toBe(3));
  });
  afterEach(async () => {
    await act(async () => root.unmount());
    useAppStore.setState(useAppStore.getInitialState());
    useSyncStore.setState(useSyncStore.getInitialState());
  });

  it("keeps a file that both devices had under another name", async () => {
    mocks.files.set("/vault/a/uno.md", "di qua");
    mocks.documents.set("a/uno.md", "di là");
    mocks.displaced.add("a/uno.md");
    send("document-updated", { id: "1", path: "a/uno.md" });
    await vi.waitFor(() => expect(mocks.written).toEqual(["a/uno.md"]));
    expect(onDisk()).toEqual({ "/vault/a/uno.md": "di là", "/vault/a/uno (copia).md": "di qua" });
    expect(mocks.documents.get("a/uno (copia).md")).toBe("di qua");
    // The other windows hear of it too.
    send("document-updated", { id: "1", path: "a/uno.md" });
    await vi.waitFor(() => expect(mocks.written).toHaveLength(2));
    expect(mocks.files.size).toBe(2);
  });

  it("keeps a version where both changed the same file", async () => {
    mocks.files.set("/vault/uno.md", "Mio uno");
    mocks.documents.set("uno.md", "Mio uno, di là");
    mocks.merged.add("uno.md");
    send("document-updated", { id: "1", path: "uno.md" });
    await vi.waitFor(() => expect(onDisk()).toEqual({ "/vault/uno.md": "Mio uno, di là" }));
    expect(keepVersion).toHaveBeenCalledWith("/vault/uno.md", "Mio uno");
  });

  it("does not make a copy each time for a file that cannot be written", async () => {
    mocks.files.set("/vault/uno.md", "di qua");
    mocks.documents.set("uno.md", "di là");
    mocks.displaced.add("uno.md");
    mocks.readOnly.add("/vault/uno.md");
    send("document-updated", { id: "1", path: "uno.md" });
    send("document-updated", { id: "1", path: "uno.md" });
    const parked = { "/vault/.lettera/pending/uno.md": "di là" };
    await vi.waitFor(() => expect(onDisk()).toEqual({ "/vault/uno.md": "di qua", ...parked }));
    expect([...mocks.documents.keys()]).toEqual(["uno.md"]);
    expect(mocks.written).toEqual([]);
  });

  it("does not take the file of another document for one with almost the same name", async () => {
    mocks.files.set("/vault/Uno.md", "un altro");
    mocks.documents.set("uno.md", "di là");
    send("document-updated", { id: "1", path: "uno.md" });
    await vi.waitFor(() => expect(mocks.files.get("/vault/.lettera/pending/uno.md")).toBe("di là"));
    expect(mocks.files.get("/vault/Uno.md")).toBe("un altro");
    expect(mocks.files.size).toBe(2);
  });

  it("does not bring back a file that was changed and then deleted", async () => {
    mocks.files.set("/vault/uno.md", "uno");
    send("document-updated", { id: "1", path: "uno.md" });
    send("document-deleted", { id: "1", path: "uno.md" });
    await vi.waitFor(() => expect(onDisk()).toEqual({}));
    expect(mocks.documents.size).toBe(0);
  });

  it("moves first what was moved elsewhere while the app was closed", async () => {
    mocks.files.set("/vault/uno.md", "uno");
    mocks.documents.set("due.md", "uno");
    mocks.moves = [["uno.md", "due.md"]];
    await act(async () => useSyncStore.setState({ status: { space_id: "x", peer_count: 0, running: true } }));
    await vi.waitFor(() => expect(onDisk()).toEqual({ "/vault/due.md": "uno" }));
    await vi.waitFor(() => expect(mocks.calls).toContain("sync_list_files"));
    expect([...mocks.documents.keys()]).toEqual(["due.md"]);
    expect(mocks.moves).toEqual([]);
  });

  it("keeps for later what comes while the vault is not there", async () => {
    mocks.files.set("/vault/uno.md", "uno");
    mocks.files.set("/vault/due.md", "due");
    await act(async () => useSyncStore.setState({ status: { space_id: "x", peer_count: 0, running: true } }));
    await vi.waitFor(() => expect(mocks.calls).toContain("sync_list_files"));
    const away = new Map(mocks.files);
    mocks.files.clear();
    mocks.isThere = false;
    mocks.documents.set("uno.md", "uno, di là");
    mocks.documents.delete("due.md");
    await act(async () => {
      send("document-updated", { id: "1", path: "uno.md" });
      send("document-deleted", { id: "2", path: "due.md" });
    });
    await vi.waitFor(() => expect(useSyncStore.getState().pauseReason).toBe("vault-missing"));
    expect(onDisk()).toEqual({});
    away.forEach((text, path) => mocks.files.set(path, text));
    mocks.isThere = true;
    await act(async () => void window.dispatchEvent(new Event("focus")));
    await vi.waitFor(() => expect(onDisk()).toEqual({ "/vault/uno.md": "uno, di là" }));
    expect([...mocks.documents.keys()]).toEqual(["uno.md"]);
  });

  it("does not wait to move a file whose place was taken", async () => {
    mocks.files.set("/vault/uno.md", "uno");
    mocks.files.set("/vault/due.md", "due");
    send("document-moved", { id: "1", from: "uno.md", to: "due.md" });
    await vi.waitFor(() => expect(mocks.followed).toEqual([["uno.md", null]]));
    expect(onDisk()).toEqual({ "/vault/due.md": "due" });
  });

  it("changes the capitals of a folder too, which a rename of its files leaves", async () => {
    mocks.files.set("/vault/Parte/Capitoli/uno.md", "uno");
    mocks.files.set("/vault/Parte/Capitoli/due.md", "due");
    send("document-moved", { id: "1", from: "Parte/Capitoli/uno.md", to: "Parte/capitoli/uno.md" });
    await vi.waitFor(() => expect(mocks.followed).toHaveLength(1));
    expect(onDisk()).toEqual({ "/vault/Parte/capitoli/uno.md": "uno", "/vault/Parte/capitoli/due.md": "due" });
  });

  it("writes what is behind when the network starts, and nothing over what is here", async () => {
    mocks.files.set("/vault/uno.md", "uno");
    mocks.files.set("/vault/due.md", "due");
    mocks.documents.set("due.md", "due e mezzo");
    mocks.documents.set("tre.md", "tre");
    await act(async () => useSyncStore.setState({ status: { space_id: "x", peer_count: 0, running: true } }));
    await vi.waitFor(() =>
      expect(onDisk()).toEqual({ "/vault/uno.md": "uno", "/vault/due.md": "due e mezzo", "/vault/tre.md": "tre" }),
    );
    expect(mocks.calls.indexOf("sync_use_vault")).toBeLessThan(mocks.calls.indexOf("sync_mirror_file"));
    expect(mocks.documents.get("uno.md")).toBe("uno");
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
