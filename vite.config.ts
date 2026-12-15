/// <reference types="vitest" />
/// <reference types="vitest" />
import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { debugBridge } from "./src/lib/debug/vite-plugin-debug-bridge";
import { demoPlugin } from "./src/demo/vite-plugin-demo";
import path from "path";

const host = process.env.TAURI_DEV_HOST;

// `--mode demo` builds the version of Lettera that the website shows, in
// dist-prova/ (see src/demo/vite-plugin-demo.ts).
export default defineConfig(async ({ mode }) => ({
  // Under vitest there is no app to bridge to: the debug bridge would only take its port.
  plugins: [
    tailwindcss(),
    react(),
    mode === "demo" ? demoPlugin() : process.env.VITEST ? null : debugBridge(),
  ],
  base: mode === "demo" ? "./" : "/",
  resolve: {
    alias: {
      "@": path.resolve(__dirname, "./src"),
    },
  },
  test: {
    globals: true,
    environment: "jsdom",
    setupFiles: ["./src/setupTests.ts"],
    exclude: ["external/**", "**/node_modules/**", ".worktrees/**", ".claude/worktrees/**", ".crew/**"],
  },
  optimizeDeps: {
    entries: ["src/**/*.{ts,tsx}"],
  },
  build: {
    ...(mode === "demo" ? { outDir: "dist-prova", sourcemap: false } : {}),
    rollupOptions: {
      output: {
        manualChunks: {
          "vendor-react": ["react", "react-dom", "react-i18next", "i18next"],
          "vendor-tiptap": [
            "@tiptap/core",
            "@tiptap/react",
            "@tiptap/starter-kit",
            "@tiptap/extension-code-block",
            "@tiptap/extension-table",
            "@tiptap/extension-table-cell",
            "@tiptap/extension-table-header",
            "@tiptap/extension-table-row",
          ],
        },
      },
    },
  },
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    watch: {
      ignored: ["**/src-tauri/**", "**/target/**"],
    },
  },
}));
