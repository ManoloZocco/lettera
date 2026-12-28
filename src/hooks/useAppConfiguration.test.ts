import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { act, createElement } from "react";
import { createRoot, type Root } from "react-dom/client";

// The saved configuration the app finds on disk at startup.
const saved = vi.hoisted(() => ({
  settings: { skipStartScreen: true, language: "en" } as Record<string, unknown>,
  files: new Map<string, unknown>(),
}));

vi.mock("@/lib/tauri", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/lib/tauri")>();
  return {
    ...actual,
    getConfigDir: vi.fn(async () => "/config"),
    registerTrustedScope: vi.fn(async () => {}),
    loadSettings: vi.fn(async () => saved.settings),
    loadJsonFile: vi.fn(async (path: string) => saved.files.get(path) ?? null),
    saveSettings: vi.fn(async () => {}),
    saveJsonFile: vi.fn(async (path: string, data: unknown) => void saved.files.set(path, data)),
    createDirectory: vi.fn(async () => {}),
    fileExists: vi.fn(async (path: string) => saved.files.has(path)),
    readFile: vi.fn(async (path: string) => JSON.stringify(saved.files.get(path))),
    writeFile: vi.fn(async (path: string, text: string) => void saved.files.set(path, JSON.parse(text))),
  };
});

import { useAppConfiguration } from "./useAppConfiguration";
import { useAppStore } from "@/stores/app-store";

/** Mounts the hook and resolves once the startup configuration has loaded. */
let root: Root | null = null;
async function startApp(): Promise<void> {
  // The hook's result is written into the DOM rather than into a variable
  // outside the component, which the hooks lint rules rightly refuse.
  function Probe() {
    const loaded = useAppConfiguration();
    return createElement("span", { "data-loaded": String(loaded) });
  }
  const host = document.createElement("div");
  root = createRoot(host);
  await act(async () => {
    root!.render(createElement(Probe));
  });
  await vi.waitFor(() => expect(host.querySelector("span")?.getAttribute("data-loaded")).toBe("true"));
}

describe("useAppConfiguration at startup", () => {
  let startedAt = Date.now();
  beforeEach(() => {
    // Each test is a start of its own: newFile() ignores a second call within 200 ms, as a key pressed twice.
    vi.setSystemTime((startedAt += 1000));
    // jsdom has no matchMedia; the theme hook asks it for the system scheme.
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: false,
      media: query,
      addEventListener: () => {},
      removeEventListener: () => {},
      addListener: () => {},
      removeListener: () => {},
    }));
    useAppStore.setState(useAppStore.getInitialState());
  });
  afterEach(() => {
    act(() => root?.unmount());
    root = null;
    vi.useRealTimers();
  });

  it("opens a blank sheet when the saved settings say to skip the start screen", async () => {
    await startApp();

    expect(useAppStore.getState().tabs).toHaveLength(1);
  });

  it("keeps the saved interface language instead of the default one", async () => {
    await startApp();

    expect(useAppStore.getState().settings.language).toBe("en");
  });

  // public/boot.js has already painted the theme of the last session: the
  // defaults the store starts with must not show for the moment it takes to
  // read the configuration.
  it("does not switch to the default theme before the configuration is read", async () => {
    const html = document.documentElement;
    html.setAttribute("data-theme", "sepia");
    saved.settings = { ...saved.settings, themeMode: "sepia" };
    const seen: (string | null)[] = [];
    const observer = new MutationObserver((records) => {
      for (const r of records) seen.push(r.oldValue, html.getAttribute("data-theme"));
    });
    observer.observe(html, { attributes: true, attributeFilter: ["data-theme"], attributeOldValue: true });
    try {
      await startApp();
      await act(async () => {});
      observer.takeRecords().forEach((r) => seen.push(r.oldValue, html.getAttribute("data-theme")));
      expect(new Set(seen)).toEqual(new Set(seen.length ? ["sepia"] : []));
      expect(html.getAttribute("data-theme")).toBe("sepia");
    } finally {
      observer.disconnect();
      delete saved.settings.themeMode;
      useAppStore.setState((s) => ({ settings: { ...s.settings, themeMode: "auto" } }));
    }
  });

  // The settings in use used to be written over those the new vault had.
  it("takes the settings of another vault when they are bound to the vault", async () => {
    const goal = (path: string) => (saved.files.get(path) as { dailyWordGoal?: number } | undefined)?.dailyWordGoal;
    const { settings, snippets } = useAppStore.getState();
    saved.settings = { ...saved.settings, configLocation: "vault", vaultFolder: "/uno" };
    saved.files.set("/uno/.lettera/settings.json", { dailyWordGoal: 111 });
    saved.files.set("/uno/.lettera/snippets.json", [{ id: "1", trigger: ";uno", content: "Uno" }]);
    saved.files.set("/due/.lettera/settings.json", { dailyWordGoal: 222 });
    try {
      await startApp();
      expect(useAppStore.getState().settings.dailyWordGoal).toBe(111);

      useAppStore.getState().setVaultFolder("/due");
      await vi.waitFor(() => expect(useAppStore.getState().settings.dailyWordGoal).toBe(222));
      expect(useAppStore.getState().settings.vaultFolder).toBe("/due");
      expect(useAppStore.getState().snippets).toEqual([]);
      await new Promise((resolve) => setTimeout(resolve, 700));
      expect(goal("/due/.lettera/settings.json")).toBe(222);
      expect(goal("/uno/.lettera/settings.json")).toBe(111);

      // One that has none starts from the settings in use.
      useAppStore.getState().setVaultFolder("/tre");
      await vi.waitFor(() => expect(goal("/tre/.lettera/settings.json")).toBe(222));
      expect(useAppStore.getState().settings.dailyWordGoal).toBe(222);
    } finally {
      delete saved.settings.configLocation;
      delete saved.settings.vaultFolder;
      saved.files.clear();
      useAppStore.setState({ settings, snippets });
    }
  });
});
