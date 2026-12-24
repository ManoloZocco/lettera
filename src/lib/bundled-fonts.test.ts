import { afterEach, describe, expect, it, vi } from "vitest";

afterEach(() => {
  vi.unstubAllGlobals();
  vi.resetModules();
  vi.restoreAllMocks();
});

/** The rules as WebKit writes them: jsdom loses the `src` of a font. */
function setRules(...rules: string[]): void {
  const sheet = { cssRules: rules.map((cssText) => ({ cssText })) };
  vi.spyOn(document, "styleSheets", "get").mockReturnValue([sheet] as unknown as StyleSheetList);
}

describe("i caratteri dell'app per il PDF", () => {
  it("stanno dentro le loro regole, senza quelli di altri", async () => {
    setRules(
      "p { color: red; }",
      '@font-face { font-family: Literata; src: url("/fonts/literata/L.woff2") format("woff2"); }',
      '@font-face { font-family: KaTeX_Main; src: url("/assets/KaTeX_Main.woff2") format("woff2"); }',
    );
    const fetched = vi.fn(async () => new Response(new Blob(["abc"], { type: "font/woff2" })));
    vi.stubGlobal("fetch", fetched);
    const { bundledFontsCss } = await import("./bundled-fonts");
    const css = await bundledFontsCss();
    expect(css).toContain("font-family: Literata");
    expect(css).toMatch(/url\("data:[^"]*;base64,/);
    expect(css).not.toContain("KaTeX");
    await bundledFontsCss();
    expect(fetched).toHaveBeenCalledTimes(1);
  });

  it("se uno non si legge restano gli altri", async () => {
    setRules(
      '@font-face { font-family: Inter; src: url("/fonts/inter/I.woff2"); }',
      '@font-face { font-family: Literata; src: url("/fonts/literata/L.woff2"); }',
    );
    vi.stubGlobal("fetch", async (address: string) =>
      address.includes("inter") ? new Response("", { status: 404 }) : new Response(new Blob(["abc"])),
    );
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const { bundledFontsCss } = await import("./bundled-fonts");
    const css = await bundledFontsCss();
    expect(css).toContain("Literata");
    expect(css).not.toContain("Inter");
  });
});
