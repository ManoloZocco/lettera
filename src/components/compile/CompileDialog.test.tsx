import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { CompileDialog } from "./CompileDialog";
import { useAppStore } from "../../stores/app-store";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

// Mock i18next
vi.mock("react-i18next", () => ({
  useTranslation: () => ({
    t: (_key: string, fallback: string) => fallback,
  }),
  initReactI18next: {
    type: "3rdParty",
    init: () => {},
  },
}));

// Mock tauri functions
const compileProjectToPdfMock = vi.fn().mockResolvedValue("/fake/path/preview.pdf");
const pickSavePathMock = vi.fn().mockResolvedValue(null);
vi.mock("../../lib/tauri", () => ({
  compileProjectToPdf: (...args: unknown[]) => compileProjectToPdfMock(...args),
  pdfEngineAvailable: vi.fn().mockResolvedValue(true),
  registerTrustedScope: vi.fn().mockResolvedValue(undefined),
  fileExists: vi.fn().mockResolvedValue(true),
  writeFile: vi.fn(),
  writeBinaryFile: vi.fn(),
  copyFile: vi.fn(),
  pickSavePath: (...args: unknown[]) => pickSavePathMock(...args),
}));

vi.mock("./ExportButton", () => ({
  ExportButton: ({ onExport }: { onExport: (format: string) => void }) => (
    <button type="button" onClick={() => onExport("markdown")}>Markdown</button>
  ),
}));

const saveProjectManifestMock = vi.fn().mockResolvedValue(undefined);
vi.mock("../../lib/binder", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../lib/binder")>()),
  saveProjectManifest: (...args: unknown[]) => saveProjectManifestMock(...args),
  syncManifestWithFolder: vi.fn(async (_dir: string, manifest: unknown) => ({ manifest, changed: false })),
}));

// Mock compile functions
vi.mock("../../lib/compile", async () => ({
  flattenBinderTree: vi.fn().mockReturnValue([{ id: "1", type: "file", title: "Test Doc", path: "test.md" }]),
  loadCompileDocuments: vi.fn().mockResolvedValue([
    { id: "1", title: "Test Doc", html: "<p>Test</p>", markdown: "Test", wordCount: 1, path: "", missing: false }
  ]),
  buildCompiledHtml: vi.fn().mockReturnValue("<p>Test</p>"),
  buildCompiledHtmlPage: vi.fn().mockReturnValue("<html><p>Test</p></html>"),
  buildCompiledMarkdown: vi.fn().mockReturnValue("Test"),
  chaptersForOneFile: vi.fn((docs) => docs),
  compileSelection: (await vi.importActual<typeof import("../../lib/compile")>("../../lib/compile")).compileSelection,
  preparePdfDocuments: vi.fn(async (documents: unknown[]) => ({ documents, stylesheet: ".katex {}" })),
}));

describe("CompileDialog Integration", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  beforeEach(() => {
    vi.useFakeTimers();
    compileProjectToPdfMock.mockClear();

    useAppStore.setState({
      compileDialogOpen: true,
      activeProjectDir: "/fake/dir",
      projectManifest: {
        binderVersion: "1.0",
        title: "Test Project",
        tree: [{ id: "1", type: "file", title: "Test Doc", path: "test.md" }],
        compileConfig: {
          separator: "pageBreak",
          autoHeading: true,
          headingLevel: 1,
          fontFamily: "Literata",
          fontSizePt: 11,
          lineSpacing: "onePointFive",
          margins: "normal",
          pageNumbers: true,
          pageNumberPosition: "bottomCenter",
          selectedDocIds: ["1"],
          docOrder: ["1"],
          variables: {},
        },
      },
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    if (root) {
      act(() => {
        root?.unmount();
      });
    }
    container?.remove();
    root = null;
    container = null;
  });

  it("should compile PDF via tauri on config change after debounce", async () => {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);

    await act(async () => {
      root?.render(<CompileDialog />);
    });

    // Wait for documents to load and dialog to render fully
    await act(async () => {
      await Promise.resolve(); // Flush loadCompileDocuments promise
    });

    // Initially compilation is triggered. Wait for the debounce timer (750ms) to fire.
    expect(compileProjectToPdfMock).not.toHaveBeenCalled();

    await act(async () => {
      vi.advanceTimersByTime(800);
    });

    // Now it should have been called
    expect(compileProjectToPdfMock).toHaveBeenCalledTimes(1);
    expect(compileProjectToPdfMock).toHaveBeenCalledWith(
      {
        documents: [
          { id: "1", title: "Test Doc", html: "<p>Test</p>", markdown: "Test", wordCount: 1, path: "", missing: false }
        ],
        stylesheet: ".katex {}",
      },
      expect.objectContaining({
        fontFamily: "Literata",
      }),
    );
  });

  it("ricorda capitoli e ordine per la prossima apertura", async () => {
    // A project compiled for the first time: nothing chosen yet.
    const { projectManifest } = useAppStore.getState();
    useAppStore.setState({ projectManifest: { ...projectManifest!, compileConfig: undefined } });
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);

    await act(async () => {
      root?.render(<CompileDialog />);
    });
    await act(async () => {
      await Promise.resolve();
    });

    const close = document.querySelector<HTMLButtonElement>('button[aria-label="Close"]');
    await act(async () => {
      close?.click();
      await Promise.resolve();
    });

    const state = useAppStore.getState();
    expect(saveProjectManifestMock).toHaveBeenCalledTimes(1);
    expect(state.compileDialogOpen).toBe(false);
    expect(state.projectManifest?.compileConfig).toMatchObject({ selectedDocIds: ["1"], docOrder: ["1"], fontFamily: "Literata" });
    expect(state.projectManifest).toEqual(saveProjectManifestMock.mock.calls[0]![1]);
  });

  it("propone di salvare il Markdown fuori dal progetto, dove non diventa un capitolo", async () => {
    vi.useRealTimers();
    const { projectManifest } = useAppStore.getState();
    useAppStore.setState({ activeProjectDir: "/fake/dir", projectManifest: { ...projectManifest!, title: "Parte 1/2" } });
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => {
      root?.render(<CompileDialog />);
    });

    const button = [...document.querySelectorAll("button")].find((b) => b.textContent === "Markdown");
    await act(async () => button?.click());
    await vi.waitFor(() => expect(pickSavePathMock).toHaveBeenCalled());
    expect(pickSavePathMock.mock.calls[0]![0]).toMatchObject({ defaultPath: "/fake/Parte 1-2.md" });
  });
});
