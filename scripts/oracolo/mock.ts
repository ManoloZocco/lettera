/**
 * Gli stessi mock di `scripts/golden/congela.run.ts` (vitest applica `vi.mock` dai file di
 * setup a tutti i test): i comandi Tauri che leggono file, e la lettura del Markdown che
 * l'importazione passa a `markdownToHtml`.
 */
import { vi } from "vitest";

vi.mock("@tauri-apps/plugin-fs", async (originale) => ({
  ...(await originale<object>()),
  ...(await import("../golden/finti")).pluginFs,
}));
vi.mock("@tauri-apps/api/core", async (originale) => ({
  ...(await originale<object>()),
  invoke: (await import("../golden/finti")).invokeFinto,
}));
vi.mock("@/lib/markdown", async (originale) => {
  const vero = await originale<typeof import("@/lib/markdown")>();
  const { registro } = await import("../golden/finti");
  return {
    ...vero,
    markdownToHtml: (md: string) => {
      registro.markdownImportato = md;
      return vero.markdownToHtml(md);
    },
  };
});
