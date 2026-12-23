import { beforeEach, describe, expect, it, vi } from "vitest";
import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import i18n from "@/i18n";
import { htmlToMarkdown } from "@/lib/markdown";
import { useAppStore, type AppSettings } from "@/stores/app-store";
import { openImportedFile } from "./import";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/plugin-fs", () => ({
  stat: vi.fn(async () => ({ size: 10 })),
  readFile: vi.fn(),
}));
vi.mock("sonner", () => ({ toast: { success: vi.fn(), warning: vi.fn(), error: vi.fn() } }));

const TYPESCRIPT_TEXT = "Letto da TypeScript";

/** `reply` is what `import_document` answers; `read_file`, which only TypeScript uses, always works. */
function answer(reply: () => unknown) {
  vi.mocked(invoke).mockImplementation(async (command) => {
    if (command === "import_document") return reply();
    if (command === "read_file") return `{\\rtf1\\ansi ${TYPESCRIPT_TEXT}\\par}`;
    throw new Error(`unexpected command: ${command}`);
  });
}

function imported(content: unknown[], warnings: unknown[] = [], assetsFolder = "") {
  const text = JSON.stringify({ assetsFolder, warnings, document: { type: "doc", content } });
  return () => new TextEncoder().encode(text).buffer;
}

const paragraph = (text: string) => ({ type: "paragraph", content: [{ type: "text", text }] });

async function open(path: string, rustImport?: AppSettings["rustImport"]) {
  useAppStore.getState().loadSettings({ rustImport });
  await openImportedFile(path, i18n.t.bind(i18n));
  const { tabs, activeTabId } = useAppStore.getState();
  return tabs.find((tab) => tab.id === activeTabId);
}

const usedRust = () => vi.mocked(invoke).mock.calls.some(([command]) => command === "import_document");

describe("openImportedFile with the Rust readers", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    vi.spyOn(console, "warn").mockImplementation(() => {});
    useAppStore.setState({
      panes: [{ tabs: [], activeTabId: null }, { tabs: [], activeTabId: null }],
      tabs: [],
      activeTabId: null,
    });
  });

  it.each(["rtf", "odt", "docx"])("uses them for .%s files without any setting", async (extension) => {
    answer(imported([paragraph("Letto da Rust")]));
    expect((await open(`/casa/tesi.${extension}`))?.content).toContain("Letto da Rust");
    expect((await open(`/casa/tesi.${extension}`, {}))?.content).toContain("Letto da Rust");
  });

  it("does not use them for a format that the hidden setting turns off", async () => {
    answer(imported([paragraph("Letto da Rust")]));
    expect((await open("/casa/tesi.rtf", { rtf: false }))?.content).toContain(TYPESCRIPT_TEXT);
    expect(usedRust()).toBe(false);
    expect((await open("/casa/tesi.rtf", { docx: false }))?.content).toContain("Letto da Rust");
  });

  it("opens the document as it is, in a new tab with the name of the file", async () => {
    // Two spaces and a tab, which HTML would read as one space.
    const document = [paragraph("Letto  da\tRust")];
    answer(imported(document));
    const tab = await open("/casa/Tesi finale.RTF");
    expect(tab).toMatchObject({ title: "Tesi finale", content: expect.stringContaining("Letto  da\tRust") });
    expect(tab?.parsedDoc).toEqual({ html: tab?.content, json: { type: "doc", content: document } });
    expect(toast.success).toHaveBeenCalled();
  });

  it.each([
    ["/casa/mia/tesi.docx", "localfile://localhost/casa/mia/tesi_assets/img001.png"],
    ["C:\\casa\\tesi.docx", "http://localfile.localhost/C%3A%5Ccasa%5Ctesi_assets%5Cimg001.png"],
  ])("shows the pictures in %s at once, and saves them with a relative path", async (path, url) => {
    const image = { type: "image", attrs: { src: "img001.png", alt: "Un gatto" } };
    const cell = { type: "tableCell", content: [structuredClone(image)] };
    answer(imported([image, { type: "table", content: [{ type: "tableRow", content: [cell] }] }], [], "tesi_assets"));
    const html = (await open(path))?.content ?? "";
    expect(html.split(`src="${url}"`)).toHaveLength(3);
    expect(htmlToMarkdown(html)).toContain("![Un gatto](tesi_assets/img001.png)");
  });

  it("says in the user's language what was lost", async () => {
    await i18n.changeLanguage("it");
    answer(imported([paragraph("a")], [{ kind: "damaged" }, { kind: "pictures", count: 3 }]));
    await open("/casa/tesi.odt");
    expect(toast.warning).toHaveBeenCalledWith(
      "Alcuni elementi non importati: parti del file, che è danneggiato, immagini in formati che Lettera non mostra (3)",
      expect.anything(),
    );
  });

  it("has words for every loss in both languages", () => {
    for (const kind of ["damaged", "pictures", "notePictures", "equations", "symbols", "links", "other"]) {
      for (const lng of ["it", "en"]) {
        expect(i18n.exists(`import.lost.${kind}`, { lng, fallbackLng: [] }), `${kind} (${lng})`).toBe(true);
      }
    }
  });

  it("lets TypeScript try when they fail", async () => {
    answer(() => Promise.reject("not a file in the RTF format"));
    expect((await open("/casa/tesi.rtf"))?.content).toContain(TYPESCRIPT_TEXT);
    expect(toast.error).not.toHaveBeenCalled();
  });

  it("lets TypeScript try with a document that the editor does not know", async () => {
    answer(imported([{ type: "sconosciuto" }]));
    expect((await open("/casa/tesi.rtf"))?.content).toContain(TYPESCRIPT_TEXT);
  });

  it.each([
    ["ENCRYPTED", "import.encrypted"],
    ["FILE_TOO_LARGE", "import.fileTooLarge"],
  ])("tells the user about %s, without a second try", async (error, key) => {
    answer(() => Promise.reject(error));
    expect(await open("/casa/tesi.rtf")).toBeUndefined();
    expect(toast.error).toHaveBeenCalledWith(i18n.t(key));
    expect(vi.mocked(invoke)).toHaveBeenCalledTimes(1);
  });
});
