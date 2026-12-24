import { describe, it, expect, beforeEach, vi } from "vitest";
import { parseManifest, serializeManifest, loadProjectManifest, saveProjectManifest, createProjectFromFolder, ProjectExistsError, type BinderManifest } from "../src/lib/binder";
import { readFile, fileExists, saveJsonFile, registerTrustedScope } from "../src/lib/tauri";

vi.mock("../src/lib/tauri", () => ({
  readFile: vi.fn(),
  fileExists: vi.fn(),
  saveJsonFile: vi.fn(),
  registerTrustedScope: vi.fn(),
}));

describe("Binder Utils", () => {
  it("should parse and serialize a valid project manifest", () => {
    const raw = JSON.stringify({
      binderVersion: "1.0",
      title: "My Book",
      tree: [{ id: "1", type: "file", path: "intro.md", title: "Intro" }]
    });

    const parsed = parseManifest(raw);
    expect(parsed.title).toBe("My Book");
    expect(parsed.tree[0].id).toBe("1");

    const serialized = serializeManifest(parsed);
    expect(JSON.parse(serialized).title).toBe("My Book");
  });
});

describe("Binder I/O", () => {
  beforeEach(() => vi.clearAllMocks());

  it("loadProjectManifest returns parsed manifest when file exists", async () => {
    vi.mocked(fileExists).mockResolvedValue(true);
    vi.mocked(readFile).mockResolvedValue(JSON.stringify({
      binderVersion: "1.0",
      title: "My Book",
      tree: []
    }));
    const result = await loadProjectManifest("/fake/dir");
    expect(registerTrustedScope).toHaveBeenCalledWith("/fake/dir");
    expect(result?.title).toBe("My Book");
  });

  it("loadProjectManifest returns null when file does not exist", async () => {
    vi.mocked(fileExists).mockResolvedValue(false);
    const result = await loadProjectManifest("/fake/dir");
    expect(result).toBeNull();
  });

  it("non riscrive un lettera.json rovinato quando si crea il progetto", async () => {
    vi.mocked(fileExists).mockResolvedValue(true);
    vi.mocked(readFile).mockResolvedValue("{ rovinato");
    expect(await loadProjectManifest("/fake/dir")).toBeNull();
    await expect(createProjectFromFolder("/fake/dir", "Libro")).rejects.toBeInstanceOf(ProjectExistsError);
    expect(saveJsonFile).not.toHaveBeenCalled();
  });

  it("saveProjectManifest writes to correct path", async () => {
    vi.mocked(saveJsonFile).mockResolvedValue(undefined);
    const manifest: BinderManifest = { binderVersion: "1.0", title: "Test", tree: [] };
    await saveProjectManifest("/fake/dir", manifest);
    expect(saveJsonFile).toHaveBeenCalledWith("/fake/dir/lettera.json", manifest);
  });
});
