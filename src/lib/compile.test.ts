import { describe, expect, it, vi } from "vitest";
import { buildCompiledHtml, buildCompiledHtmlPage, chapterHtml, compileSelection, preparePdfDocuments, type CompileDocument } from "./compile";
import { DEFAULT_COMPILE_CONFIG } from "./binder";
import { printedContentCss } from "./print";

vi.mock("@/components/editor/extensions/MermaidDiagram", () => ({
  renderMermaidForPrint: async (source: string) => `<svg data-source="${source}"></svg>`,
}));

function chapter(markdown: string, path = "capitoli/uno.md"): CompileDocument {
  return { id: path, title: "Uno", path, markdown, html: "", wordCount: 0, missing: false };
}

describe("i capitoli del manoscritto", () => {
  it("lasciano fuori il frontmatter", () => {
    const html = chapterHtml(chapter("---\ntitolo: Uno\n---\n\nC'era una volta."));
    expect(html).toContain("C'era una volta.");
    expect(html).not.toContain("titolo");
  });

  it("puntano le immagini ai file, rispetto alla cartella del capitolo", () => {
    const html = buildCompiledHtml([chapter("![mare](img/mare.png)")], DEFAULT_COMPILE_CONFIG, "/progetto");
    expect(html).toContain('src="localfile://localhost/progetto/capitoli/img/mare.png"');
  });

  it("per il PDF hanno immagini file://, formule e diagrammi disegnati", async () => {
    const {
      documents: [doc],
      stylesheet,
    } = await preparePdfDocuments(
      [chapter("![mare](img/mare.png)\n\nEnergia $E=mc^2$.\n\n```mermaid\ngraph TD\n```")],
      "/progetto",
    );
    expect(doc!.html).toContain('src="file:///progetto/capitoli/img/mare.png"');
    expect(doc!.html).toContain('class="katex"');
    expect(doc!.html).toContain('<svg data-source="graph TD');
    // Vitest hands CSS files over empty: KaTeX's stylesheet is not checked here.
    expect(stylesheet).toContain("container-type: inline-size");
  });

  it("per il PDF non portano il foglio di stile delle formule se non ce ne sono", async () => {
    expect((await preparePdfDocuments([chapter("Solo testo.")])).stylesheet).toBe(printedContentCss("body"));
  });

  it("nel PDF e nell'HTML hanno tabelle, attività, riquadri e colonne come nella stampa", async () => {
    const { stylesheet } = await preparePdfDocuments([chapter("| a | b |\n| - | - |\n| 1 | 2 |")]);
    const page = buildCompiledHtmlPage("<p>Testo</p>", "Titolo", DEFAULT_COMPILE_CONFIG, "it");
    for (const css of [stylesheet, page]) {
      expect(css).toMatch(/body td, body th \{\s*border: /);
      expect(css).toContain('body ul[data-type="taskList"] { list-style: none;');
      expect(css).toContain("body .lettera-callout {");
      expect(css).toContain('body div[data-type="layout-row"] { display: flex;');
    }
  });

  it("per il PDF segnano su ogni formula in blocco la sua larghezza in em", async () => {
    // jsdom lays nothing out: the probe gives every formula 2300px at 100px.
    const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({ width: 2300 } as DOMRect);
    try {
      const {
        documents: [doc],
      } = await preparePdfDocuments([chapter("$$\na+b\n$$\n\n$$\n\\frac{\n$$")]);
      const [drawn, failed] = new DOMParser()
        .parseFromString(doc!.html, "text/html")
        .querySelectorAll<HTMLElement>('[data-type="math-block"]');
      // Rounded up by half a percent, so that it surely fits.
      expect(drawn!.style.getPropertyValue("--lettera-math-width")).toBe("23.115");
      expect(failed!.getAttribute("style")).toBeNull();
    } finally {
      rect.mockRestore();
    }
  });

  it("per il PDF saltano i capitoli mancanti", async () => {
    expect((await preparePdfDocuments([{ ...chapter("x"), missing: true }], "/progetto")).documents).toEqual([]);
  });
});

describe("toFileUrl", () => {
  it("codifica i percorsi di macOS, Linux e Windows", async () => {
    const { toFileUrl } = await import("./local-file-url");
    expect(toFileUrl("/Users/marta/Il mare #1.png")).toBe("file:///Users/marta/Il%20mare%20%231.png");
    expect(toFileUrl("C:\\Users\\marta\\mare?.png")).toBe("file:///C:/Users/marta/mare%3F.png");
  });
});

describe("la scelta dei capitoli", () => {
  const docs = ["a.md", "b.md", "c.md"].map((path) => chapter("", path));

  it("senza niente di salvato li prende tutti, nell'ordine del progetto", () => {
    const { order, selected } = compileSelection(docs, {});
    expect(order).toEqual(["a.md", "b.md", "c.md"]);
    expect([...selected]).toEqual(["a.md", "b.md", "c.md"]);
  });

  it("tiene l'ordine e la scelta dell'ultima volta", () => {
    const { order, selected } = compileSelection(docs, { docOrder: ["c.md", "a.md", "b.md"], selectedDocIds: ["a.md"] });
    expect(order).toEqual(["c.md", "a.md", "b.md"]);
    expect([...selected]).toEqual(["a.md"]);
  });

  it("mette in fondo, già scelto, un capitolo scritto dopo", () => {
    const { order, selected } = compileSelection(docs, { docOrder: ["b.md", "a.md"], selectedDocIds: ["a.md"] });
    expect(order).toEqual(["b.md", "a.md", "c.md"]);
    expect([...selected].sort()).toEqual(["a.md", "c.md"]);
  });

  it("lascia fuori i capitoli che non ci sono più", () => {
    const { order } = compileSelection(docs, { docOrder: ["x.md", "b.md", "a.md", "c.md"] });
    expect(order).toEqual(["b.md", "a.md", "c.md"]);
  });
});
