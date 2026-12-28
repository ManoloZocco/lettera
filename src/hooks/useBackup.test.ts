import { act, createElement } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "@/stores/app-store";
import type { VaultFileEntry } from "@/lib/tauri";
import { useBackup } from "./useBackup";

const disk = vi.hoisted(() => ({
  vault: [] as VaultFileEntry[],
  snapshots: [] as string[],
  manifest: null as unknown,
  copied: [] as string[],
  linked: [] as unknown[][],
  written: [] as string[],
  saved: null as unknown,
  linkFails: false,
  trusted: [] as string[],
}));

vi.mock("@/lib/platform", () => ({ getDesktopPlatform: async () => "macos" }));
vi.mock("@/lib/tauri", async (original) => ({
  ...(await original<typeof import("@/lib/tauri")>()),
  registerTrustedScope: async (path: string) => {
    disk.trusted.push(path);
  },
  // As the backend does: a new folder goes only inside one that is trusted and exists.
  createDirectory: async (path: string) => {
    const existing = disk.trusted.filter((scope) => ["/copie", "/casa/vault"].includes(scope));
    if (!existing.some((scope) => path.startsWith(`${scope}/`))) {
      throw new Error("Security Error");
    }
  },
  deletePathPermanently: async () => {},
  listVaultFiles: async () => disk.vault,
  readDirectory: async () => disk.snapshots.map((name) => ({ name, path: name, isDirectory: true })),
  loadJsonFile: async () => disk.manifest,
  saveJsonFile: async (path: string, content: unknown) => {
    disk.written.push(path);
    disk.saved = content;
  },
  copyFile: async (_: string, to: string) => {
    disk.copied.push(to);
    return 3;
  },
  hardLinkFile: async (...link: unknown[]) => {
    if (disk.linkFails) throw new Error("another size");
    disk.linked.push(link);
    return true;
  },
}));

const file = (key: string) => ({ key, size: 7, modifiedAt: 1 });

/** Runs the first backup, five seconds after the start. */
async function backUp(backupFolder: string) {
  useAppStore.setState((s) => ({
    tabs: [],
    settings: { ...s.settings, backupFolder, vaultFolder: "/casa/vault", backupInterval: 300_000 },
  }));
  const root = createRoot(document.createElement("div"));
  const Probe = () => {
    useBackup();
    return null;
  };
  act(() => root.render(createElement(Probe)));
  await vi.advanceTimersByTimeAsync(5000);
  act(() => root.unmount());
}

describe("useBackup", () => {
  beforeEach(() => {
    vi.useFakeTimers({ now: new Date(2026, 11, 24, 7, 30, 10) });
    Object.assign(disk, { vault: [file("uno.md")], snapshots: [], manifest: null, copied: [], linked: [], written: [], linkFails: false, trusted: [] });
  });
  afterEach(() => vi.useRealTimers());

  it("does not make the snapshot of a minute twice, from itself", async () => {
    disk.snapshots = ["2026-12-24_0730"];
    disk.manifest = { createdAt: "", files: [{ name: "uno.md", originalPath: "", ...file("uno.md") }] };
    await backUp("/copie");
    expect([disk.copied, disk.linked, disk.written]).toEqual([[], [], []]);
  });

  it("makes the first backup in a folder that was only just chosen", async () => {
    await backUp("/copie");
    expect(disk.copied).toHaveLength(1);
    expect(disk.written).toHaveLength(1);
  });

  it("says the size of the copy, also if the file was saved after it was listed", async () => {
    await backUp("/copie");
    expect(disk.saved).toMatchObject({ files: [{ key: "uno.md", size: 3 }] });
  });

  it("keeps the backups out of the backups when their folder is in the vault", async () => {
    disk.vault = [file("backup/2026-12-23_0900/uno.md"), file("uno.md"), file("Backup-idee.md")];
    await backUp("/casa/vault");
    expect(disk.copied).toEqual([
      "/casa/vault/backup/2026-12-24_0730/uno.md",
      "/casa/vault/backup/2026-12-24_0730/Backup-idee.md",
    ]);
  });

  it("copies the files of the vault of any kind", async () => {
    const keys = ["foto.png", "script.ts", "tesi.docx", "senza-estensione"];
    // One in the vault would take the place of that of the snapshot.
    disk.vault = [...keys, "lettera-manifest.json", "vecchio/lettera-manifest.json"].map(file);
    await backUp("/copie");
    expect((disk.saved as { files: { key: string }[] }).files.map((held) => held.key)).toEqual([
      ...keys,
      "vecchio/lettera-manifest.json",
    ]);
  });

  it("copies again a file whose last copy has not the size it had", async () => {
    disk.snapshots = ["2026-12-24_0700"];
    disk.manifest = { createdAt: "", files: [{ name: "uno.md", originalPath: "", ...file("uno.md") }] };
    await backUp("/copie");
    expect(disk.linked).toEqual([
      ["/copie/backup/2026-12-24_0700/uno.md", "/copie/backup/2026-12-24_0730/uno.md", 7],
    ]);
    disk.linkFails = true;
    await backUp("/copie");
    expect(disk.copied).toEqual(["/copie/backup/2026-12-24_0730/uno.md"]);
  });
});
