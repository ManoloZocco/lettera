import { beforeEach, describe, expect, it, vi } from "vitest";
import { NEW_FILE } from "./path-utils";
import { saveCropToAssets } from "./image-assets";

const writeBinaryFile = vi.hoisted(() => vi.fn<(path: string, data: Uint8Array) => Promise<void>>(() => Promise.resolve()));
vi.mock("@/lib/tauri", () => ({ createDirectory: vi.fn(), writeBinaryFile }));

describe("saveCropToAssets", () => {
  beforeEach(() => {
    writeBinaryFile.mockClear();
  });

  const blob = new Blob(["abc"], { type: "image/png" });

  it("puts the picture into the text of a document that was never saved", async () => {
    for (const path of [null, NEW_FILE]) {
      expect(await saveCropToAssets(blob, null, path)).toEqual({ src: "data:image/png;base64,YWJj", relativeSrc: null });
    }
    expect(writeBinaryFile).not.toHaveBeenCalled();
  });

  it("writes a new file next to a document that has one", async () => {
    const { relativeSrc } = await saveCropToAssets(blob, "assets/foto.png", "/libro/uno.md");
    expect(relativeSrc).toMatch(/^assets\/\d+-cropped-foto\.png$/);
    expect(writeBinaryFile.mock.calls[0]![0]).toBe(`/libro/${relativeSrc}`);
  });
});
