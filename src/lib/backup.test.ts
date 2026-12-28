import { describe, expect, it, vi } from "vitest";
import {
  disambiguateFileNames,
  uniqueSnapshotName,
  getSnapshotsToPurge,
  withoutLastComplete,
  incrementalSnapshotPlan,
  parseBackupTimestamp,
  readableManifest,
  type SnapshotManifest,
} from "./backup";

function manifest(files: { key: string; size: number; modifiedAt: number }[]): SnapshotManifest {
  return {
    createdAt: new Date(2026, 8, 5, 12, 0).toISOString(),
    files: files.map((file) => ({
      name: file.key,
      originalPath: `/home/m/Scrittura/${file.key}`,
      key: file.key,
      size: file.size,
      modifiedAt: file.modifiedAt,
      source: "vault" as const,
    })),
  };
}

describe("readableManifest", () => {
  it("takes a manifest as it is and refuses what is not one", () => {
    const good = manifest([{ key: "uno.md", size: 1, modifiedAt: 1 }]);
    expect(readableManifest(good)).toBe(good);
    for (const bad of [null, undefined, "x", {}, { files: null }, { files: {} }, { files: [null] }, { files: [{ key: "a" }] }]) {
      expect(readableManifest(bad)).toBeNull();
    }
  });
});

describe("incrementalSnapshotPlan", () => {
  it("copies everything when there is no previous snapshot", () => {
    const plan = incrementalSnapshotPlan(
      [
        { key: "uno.md", size: 100, modifiedAt: 1000 },
        { key: "capitoli/due.md", size: 200, modifiedAt: 2000 },
      ],
      null,
    );

    expect(plan).toEqual([
      { key: "uno.md", action: "copy" },
      { key: "capitoli/due.md", action: "copy" },
    ]);
  });

  it("links what has not moved and copies what has", () => {
    const previous = manifest([
      { key: "uno.md", size: 100, modifiedAt: 1000 },
      { key: "due.md", size: 200, modifiedAt: 2000 },
    ]);

    const plan = incrementalSnapshotPlan(
      [
        { key: "uno.md", size: 100, modifiedAt: 1000 },
        { key: "due.md", size: 260, modifiedAt: 9000 },
        { key: "tre.md", size: 50, modifiedAt: 9000 },
      ],
      previous,
    );

    expect(plan).toEqual([
      { key: "uno.md", action: "link" },
      { key: "due.md", action: "copy" },
      { key: "tre.md", action: "copy" },
    ]);
  });

  it("copies a file whose size is the same but whose mtime moved", () => {
    const previous = manifest([{ key: "uno.md", size: 100, modifiedAt: 1000 }]);

    const plan = incrementalSnapshotPlan([{ key: "uno.md", size: 100, modifiedAt: 5000 }], previous);

    expect(plan).toEqual([{ key: "uno.md", action: "copy" }]);
  });

  it("copies everything against a snapshot from before the manifest carried keys", () => {
    const legacy: SnapshotManifest = {
      createdAt: new Date(2026, 8, 5, 12, 0).toISOString(),
      files: [{ name: "uno.md", originalPath: "/home/m/Scrittura/uno.md" }],
    };

    const plan = incrementalSnapshotPlan([{ key: "uno.md", size: 100, modifiedAt: 1000 }], legacy);

    expect(plan).toEqual([{ key: "uno.md", action: "copy" }]);
  });

  it("says nothing about files the previous snapshot holds and the vault no longer does", () => {
    const previous = manifest([
      { key: "uno.md", size: 100, modifiedAt: 1000 },
      { key: "cancellato.md", size: 10, modifiedAt: 10 },
    ]);

    const plan = incrementalSnapshotPlan([{ key: "uno.md", size: 100, modifiedAt: 1000 }], previous);

    expect(plan).toEqual([{ key: "uno.md", action: "link" }]);
  });
});

describe("parseBackupTimestamp", () => {
  it("reads a snapshot directory name", () => {
    expect(parseBackupTimestamp("2026-09-05_1432")?.getHours()).toBe(14);
  });

  it("ignores anything else", () => {
    expect(parseBackupTimestamp("ospiti")).toBeNull();
    expect(parseBackupTimestamp("lettera-manifest.json")).toBeNull();
  });
});

describe("disambiguateFileNames", () => {
  it("keeps two files with the same name apart", () => {
    expect(disambiguateFileNames(["/a/readme.md", "/b/readme.md", "/c/altro.md"])).toEqual([
      "readme.md",
      "readme_1.md",
      "altro.md",
    ]);
  });

  it("never gives a copy the name of another file", () => {
    expect(disambiguateFileNames(["/a/a.md", "/b/a.md", "/c/a_1.md", "/d/A.md"])).toEqual([
      "a.md",
      "a_1.md",
      "a_1_1.md",
      "A_2.md",
    ]);
  });

  it("keeps guests and unsaved documents off the files already in the snapshot", () => {
    const taken = new Set(["ospiti/nota.md", "scratch_untitled.md"]);
    expect(disambiguateFileNames(["/x/nota.md"], "ospiti/", taken)).toEqual(["ospiti/nota_1.md"]);
    expect(uniqueSnapshotName("scratch_Untitled.md", taken)).toBe("scratch_Untitled_1.md");
    expect(uniqueSnapshotName("scratch_Untitled.md", taken)).toBe("scratch_Untitled_2.md");
  });
});

describe("withoutLastComplete", () => {
  const names = Array.from({ length: 60 }, (_, n) => `2020-01-01_10${String(n).padStart(2, "0")}`);

  it("keeps the newest fifty complete ones, however many without something come after", async () => {
    // Complete are the oldest, and the first seven of the newest.
    const complete = new Set([names[0], ...names.slice(3, 10)]);
    const purge = await withoutLastComplete(names.slice(0, 10), names, async (name) => complete.has(name));
    expect(purge).toEqual([names[2], names[1]]);
  });

  it("asks no more than it needs", async () => {
    const isComplete = vi.fn(async () => true);
    expect(await withoutLastComplete([], names, isComplete)).toEqual([]);
    expect(isComplete).not.toHaveBeenCalled();
    expect(await withoutLastComplete(names.slice(0, 10), names, isComplete)).toHaveLength(10);
    expect(isComplete).toHaveBeenCalledTimes(50);
  });
});

describe("getSnapshotsToPurge", () => {
  it("keeps recent snapshots", () => {
    const now = new Date();
    const pad = (n: number) => String(n).padStart(2, "0");
    const name = `${now.getFullYear()}-${pad(now.getMonth() + 1)}-${pad(now.getDate())}_${pad(now.getHours())}${pad(now.getMinutes())}`;

    expect(getSnapshotsToPurge([name])).toEqual([]);
  });

  it("drops one that is both old and beyond the newest fifty", () => {
    const names: string[] = [];
    for (let i = 0; i < 60; i++) {
      const date = new Date();
      date.setDate(date.getDate() - 40 - i);
      const pad = (n: number) => String(n).padStart(2, "0");
      names.push(
        `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}_${pad(12)}${pad(0)}`,
      );
    }

    expect(getSnapshotsToPurge(names)).toHaveLength(10);
  });
});
