/// <reference types="vitest" />
import react from "@vitejs/plugin-react";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

const radice = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

/**
 * L'ambiente dei test dell'app (jsdom, alias `@`, setup) per il solo congela.
 * Il congela riscrive le cartelle `attesi` del corpus: il file si chiama `.run.ts`, non
 * `.test.ts`, così `bun run test` non lo raccoglie. Si lancia con `bun run golden:congela`.
 */
export default defineConfig({
  root: radice,
  plugins: [react()],
  resolve: {
    alias: {
      "@": path.join(radice, "src"),
      // La WebView carica mammoth con il campo `browser` del suo package.json (unzip e file
      // del browser, che leggono un ArrayBuffer); Node no. Il pacchetto per il browser è lo stesso codice.
      mammoth: path.join(radice, "node_modules/mammoth/mammoth.browser.js"),
    },
  },
  test: {
    globals: true,
    environment: "jsdom",
    setupFiles: ["./src/setupTests.ts"],
    include: ["scripts/golden/congela.run.ts"],
    testTimeout: 600_000,
  },
});
