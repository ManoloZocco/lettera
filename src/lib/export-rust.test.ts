import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { useAppStore, type AppSettings } from "@/stores/app-store";
import { buildOfficeDocument, type OfficeFormat } from "./export-office";
import type { DocNode } from "./export-document";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

const RUST = new Uint8Array([1, 2, 3]);
/** The first bytes of a zip, which the TypeScript writers make. */
const ZIP = [0x50, 0x4b];

/** A GIF as far as its size, and some bytes that tell it from another; one of them is a newline. */
const gif = (width: number, mark: number) =>
  new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61, width, 0, 5, 0, 10, mark]);
const dataUrl = (bytes: Uint8Array) => `data:image/gif;base64,${btoa(String.fromCharCode(...bytes))}`;
const image = (src: string): DocNode => ({ type: "image", attrs: { src } });
const DOC: DocNode = { type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text: "Perché\nno" }] }] };

function build(format: OfficeFormat, doc = DOC, rustExport?: AppSettings["rustExport"]) {
  useAppStore.setState((s) => ({ settings: { ...s.settings, rustExport } }));
  return buildOfficeDocument(format, doc, { title: "Tesi", language: "it", pageNumbers: false });
}

/** What the Rust command received: the line of JSON, and the bytes after it. */
function sent() {
  const [command, body] = vi.mocked(invoke).mock.calls[0] as unknown as [string, Uint8Array];
  const end = body.indexOf(10);
  return { command, head: JSON.parse(new TextDecoder().decode(body.subarray(0, end))), pictures: body.subarray(end + 1) };
}

describe("buildOfficeDocument", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.spyOn(console, "warn").mockImplementation(() => {});
    vi.mocked(invoke).mockResolvedValue(RUST.buffer);
  });

  it.each(["docx", "odt"] as const)("has the %s file written in Rust, without any setting", async (format) => {
    expect(await build(format)).toEqual(RUST);
    const { command, head, pictures } = sent();
    expect(command).toBe("export_document");
    expect(head).toEqual({
      format,
      options: { title: "Tesi", language: "it", created: expect.stringMatching(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d$/) },
      images: [],
      document: DOC,
    });
    expect(pictures).toHaveLength(0);
  });

  it("leaves out a language and page numbers that are off", async () => {
    await buildOfficeDocument("odt", DOC, { title: "Tesi", language: "disabled", pageNumbers: false });
    expect(Object.keys(sent().head.options)).toEqual(["title", "created"]);
  });

  it("sends the pictures that it can read, one after the other", async () => {
    const [first, second] = [gif(7, 1), gif(9, 2)];
    const content = [image(dataUrl(first)), image("mancante.png"), image(dataUrl(second))];
    await build("docx", { type: "doc", content });
    const { head, pictures } = sent();
    expect(head.images).toEqual([
      { src: dataUrl(first), type: "gif", width: 7, height: 5, bytes: first.length },
      { src: dataUrl(second), type: "gif", width: 9, height: 5, bytes: second.length },
    ]);
    expect([...pictures]).toEqual([...first, ...second]);
  });

  it.each(["docx", "odt"] as const)("lets TypeScript write the %s file when Rust fails", async (format) => {
    vi.mocked(invoke).mockRejectedValue("the table is too large");
    expect([...(await build(format)).subarray(0, 2)]).toEqual(ZIP);
  });

  it("does not use Rust for a format that the hidden setting turns off", async () => {
    expect([...(await build("docx", DOC, { docx: false })).subarray(0, 2)]).toEqual(ZIP);
    expect(invoke).not.toHaveBeenCalled();
    expect(await build("odt", DOC, { docx: false })).toEqual(RUST);
  });
});
