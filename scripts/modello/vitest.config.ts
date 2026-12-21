/// <reference types="vitest" />
import react from "@vitejs/plugin-react";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vitest/config";

const radice = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

/**
 * L'ambiente dei test dell'app (jsdom, alias `@`, setup) per il solo `schema.run.ts`, che
 * riscrive `crates/lettera-model/src/schema_generated.rs`. Si chiama `.run.ts` e non `.test.ts` perché
 * `bun run test` non lo raccolga. Si lancia con `bun run modello:schema`.
 */
export default defineConfig({
  root: radice,
  plugins: [react()],
  resolve: { alias: { "@": path.join(radice, "src") } },
  test: {
    globals: true,
    environment: "jsdom",
    setupFiles: ["./src/setupTests.ts"],
    include: ["scripts/modello/schema.run.ts"],
    testTimeout: 60_000,
  },
});
