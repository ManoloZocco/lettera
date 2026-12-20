/// <reference types="vitest" />
import react from "@vitejs/plugin-react";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

const radice = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

/**
 * Lo stesso ambiente del congela (jsdom, alias `@`, mammoth per il browser, i comandi Tauri
 * finti di `scripts/golden/finti.ts`), per i due entrati dell'oracolo: `ts.run.ts` e `zip.run.ts`.
 * Si chiamano `.run.ts` perché `bun run test` non li raccolga.
 */
export default defineConfig({
  root: radice,
  plugins: [react()],
  resolve: {
    alias: {
      "@": path.join(radice, "src"),
      mammoth: path.join(radice, "node_modules/mammoth/mammoth.browser.js"),
    },
  },
  test: {
    globals: true,
    environment: "jsdom",
    setupFiles: ["./src/setupTests.ts", "./scripts/oracolo/mock.ts"],
    include: ["scripts/oracolo/*.run.ts"],
    testTimeout: 600_000,
  },
});
