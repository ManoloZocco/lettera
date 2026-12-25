import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn(async () => null));
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@/lib/tauri", () => ({ readFile: async () => "testo" }));
vi.mock("@/lib/platform", () => ({ getDesktopPlatform: async () => "macos" }));

import { useAppStore } from "@/stores/app-store";
import { useSyncStore } from "@/stores/sync-store";
import { pushDeletedFile, pushRenamedFile, resetVaultSyncBridge } from "./vault-sync-bridge";

describe("folders of the vault, while sync is on", () => {
  beforeEach(() => {
    invoke.mockClear();
    resetVaultSyncBridge();
    useAppStore.setState((s) => ({ settings: { ...s.settings, vaultFolder: "/vault" } }));
    useSyncStore.setState({ status: { space_id: "x", peer_count: 1, running: true }, paused: false });
  });

  it("moves the documents of a renamed folder", async () => {
    await pushRenamedFile("/vault/a", "/vault/b/a");
    expect(invoke.mock.calls).toEqual([["sync_rename_folder", { from: "a", to: "b/a" }]]);
  });

  it("deletes the documents of a folder that goes to the trash, or out of the vault", async () => {
    await pushDeletedFile("/vault/a");
    await pushRenamedFile("/vault/b", "/altrove/b");
    expect(invoke.mock.calls).toEqual([
      ["sync_delete_folder", { key: "a" }],
      ["sync_delete_folder", { key: "b" }],
    ]);
  });

  it("still follows single files", async () => {
    await pushRenamedFile("/vault/uno.md", "/vault/due.md");
    await pushDeletedFile("/vault/due.md");
    expect(invoke.mock.calls).toEqual([
      ["sync_rename_file", { from: "uno.md", to: "due.md" }],
      // What was saved a moment before is not left behind.
      ["sync_mirror_file", { key: "due.md", onDisk: "testo" }],
      ["sync_delete_file", { key: "due.md" }],
    ]);
  });

  it("says nothing of Lettera's own folder, or of what is out of the vault", async () => {
    await pushDeletedFile("/vault/.lettera/history");
    await pushDeletedFile("/altrove/a");
    expect(invoke).not.toHaveBeenCalled();
  });
});
