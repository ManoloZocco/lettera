import path from "node:path";
import { fileURLToPath } from "node:url";
import { defineConfig } from "vite";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../..");

/** Bundles `html.entry.ts` in one script, for the page that `webkit.swift` opens (`scripts/oracolo/html.sh`). */
export default defineConfig({
  root,
  configFile: false,
  resolve: { alias: { "@": path.join(root, "src") } },
  define: { "process.env.NODE_ENV": '"production"' },
  logLevel: "error",
  publicDir: false,
  build: {
    outDir: path.join(root, "target/oracolo-html/page"),
    emptyOutDir: true,
    minify: false,
    lib: { entry: path.join(root, "scripts/oracolo/html.entry.ts"), formats: ["iife"], name: "Oracle", fileName: () => "oracle.js" },
    rollupOptions: { output: { inlineDynamicImports: true } },
  },
});
