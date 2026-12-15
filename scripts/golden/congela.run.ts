/**
 * Entrata vitest del congela (`bun run golden:congela`): i mock sono qui perché
 * vitest li applica solo dal file che lancia; la logica sta in congela.ts.
 */
import { beforeAll, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/plugin-fs", async (originale) => ({
  ...(await originale<object>()),
  ...(await import("./finti")).pluginFs,
}));
vi.mock("@tauri-apps/api/core", async (originale) => ({
  ...(await originale<object>()),
  invoke: (await import("./finti")).invokeFinto,
}));
// Legge il Markdown che l'importazione passa a `markdownToHtml`, senza cambiarlo.
vi.mock("@/lib/markdown", async (originale) => {
  const vero = await originale<typeof import("@/lib/markdown")>();
  const { registro } = await import("./finti");
  return {
    ...vero,
    markdownToHtml: (md: string) => {
      registro.markdownImportato = md;
      return vero.markdownToHtml(md);
    },
  };
});

import { congelaDocumento, elencaDocumenti, preparaAmbiente } from "./congela";

describe("congela il corpus golden", () => {
  beforeAll(preparaAmbiente);

  for (const nome of elencaDocumenti()) {
    it(nome, async () => {
      const scritti = await congelaDocumento(nome);
      expect(scritti).toBeGreaterThan(0);
    }, 600_000);
  }
});
