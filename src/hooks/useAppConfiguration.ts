import { useEffect, useRef, useState, type RefObject } from "react";
import { useAppStore, type AppSettings } from "@/stores/app-store";
import i18n from "@/i18n";
import { useTheme } from "@/hooks/useTheme";
import { useThemeScheduler } from "@/lib/hooks/useThemeScheduler";
import {
  getConfigDir,
  loadJsonFile,
  loadSettings,
  registerTrustedScope,
  saveJsonFile,
  saveSettings,
} from "@/lib/tauri";
import { createSettingsSync } from "@/lib/settings-sync";
import { joinPath } from "@/lib/path-utils";
import type { KeybindingsMap } from "@/lib/keybindings";
import type { CardPreset } from "@/components/card-mode/types";
import type { SnippetsList } from "@/lib/snippets";
import type { WritingStats } from "@/lib/writing-stats";
import { applyRetention } from "@/lib/writing-stats";
import {
  SETTINGS_CHANGED_EVENT,
  type SettingsChangedPayload,
} from "@/lib/settings-window";
import {
  CONFIG_FILES,
  configDirFor,
  configMigrationPlan,
  configSyncKey,
  effectiveConfigLocation,
  sharedSettings,
  stripMachineLocalSettings,
  type ConfigFile,
  type ConfigMove,
} from "@/lib/config-location";
import { createDirectory, fileExists, readFile, writeFile } from "@/lib/tauri";

/** Cached config dir path — resolved once on startup, never changes. */
let cachedConfigDir: string | null = null;

/**
 * The configuration changing home. Nothing is written while it does: what
 * waits to be saved would end up over the files that are being read.
 */
let moving: Promise<void> = Promise.resolve();

async function getConfigDirCached(): Promise<string> {
  if (!cachedConfigDir) {
    cachedConfigDir = await getConfigDir();
    // Register the config dir as trusted so atomicWriteFile (keybindings, snippets,
    // writing-stats) can bypass the TRUSTED_SCOPES security gate.
    registerTrustedScope(cachedConfigDir).catch(() => {});
  }
  return cachedConfigDir;
}

/**
 * The directory the configuration files live in right now: Lettera's own
 * folder, or `.lettera/` inside the vault. Both are registered as trusted,
 * since the config files are written straight to disk.
 */
async function resolveConfigDir(): Promise<string> {
  const appDir = await getConfigDirCached();
  const { configLocation, vaultFolder } = useAppStore.getState().settings;
  const dir = configDirFor(configLocation, appDir, vaultFolder);

  if (dir !== appDir) {
    try {
      await createDirectory(dir);
      await registerTrustedScope(dir);
    } catch (err) {
      console.error("Could not prepare the config folder in the vault:", err);
      return appDir;
    }
  }
  return dir;
}

/**
 * Puts the configuration found in a folder into the store; false without
 * settings there. What is missing stays as it is, or goes back to empty when
 * the store holds what belongs to another vault.
 */
async function loadConfiguration(dir: string, clears = false): Promise<boolean> {
  const [fullSettings, keybindings, snippets, cardPresets, writingStats] = await Promise.all([
    loadJsonFile<Partial<AppSettings>>(joinPath(dir, "settings.json")).catch(() => null),
    loadJsonFile<KeybindingsMap>(joinPath(dir, "keybindings.json")).catch(() => null),
    loadJsonFile<SnippetsList>(joinPath(dir, "snippets.json")).catch(() => null),
    loadJsonFile<CardPreset[]>(joinPath(dir, "card-presets.json")).catch(() => null),
    loadJsonFile<WritingStats>(joinPath(dir, "writing-stats.json")).catch(() => null),
  ]);

  const store = useAppStore.getState();
  if (fullSettings) {
    if (clears) {
      store.setKeybindings({});
      store.setSnippets([]);
      store.setCardPresets([]);
      store.setWritingStats({ daily: [], monthly: [], longestStreak: 0 });
    }
    // Whatever describes this machine stays as the bootstrap file left
    // it: a settings file that came from another device would otherwise
    // point this one at a vault that is not here.
    store.loadSettings(stripMachineLocalSettings(fullSettings));
  }
  if (keybindings) store.setKeybindings(keybindings);
  if (snippets) store.setSnippets(snippets);
  if (Array.isArray(cardPresets)) store.setCardPresets(cardPresets);
  if (writingStats) store.setWritingStats(applyRetention(writingStats));

  // `store` is the state from before the loads above: every set() makes
  // a new state object, so the loaded settings are only on getState().
  const { language } = useAppStore.getState().settings;
  if (language) store.setLanguage(language);
  return fullSettings !== null;
}

/** Copies the configuration files; those that are not there are skipped. */
async function copyConfiguration(plan: ConfigMove[]): Promise<void> {
  for (const move of plan) {
    try {
      if (!(await fileExists(move.source))) continue;
      await writeFile(move.destination, await readFile(move.source));
    } catch (err) {
      console.error(`Could not move ${move.file}:`, err);
    }
  }
}

/**
 * Mirror a configuration file into the sync layer, so the other devices get
 * it. App-global config travels under a namespace of its own; vault-bound
 * config travels as a path inside the vault.
 */
async function pushConfig(filename: string, data: unknown) {
  if (!(CONFIG_FILES as readonly string[]).includes(filename)) return;
  try {
    const { useSyncStore } = await import("@/stores/sync-store");
    if (!useSyncStore.getState().status.running) return;

    const { configLocation, vaultFolder } = useAppStore.getState().settings;
    const location = effectiveConfigLocation(configLocation, vaultFolder);
    const { invoke } = await import("@tauri-apps/api/core");
    await invoke("sync_upsert_file", {
      key: configSyncKey(location, filename as ConfigFile),
      content: JSON.stringify(
        filename === "settings.json" ? sharedSettings(data as Record<string, unknown>) : data,
        null,
        2,
      ),
    });
  } catch (err) {
    console.warn(`Could not share ${filename} with the other devices:`, err);
  }
}

/**
 * Creates a debounced Zustand subscriber that auto-saves a store slice
 * to a JSON file in the configuration directory.
 */
function subscribeAutoSaveJson<T>(
  selector: (state: ReturnType<typeof useAppStore.getState>) => T,
  filename: string,
  guardRef: RefObject<boolean>,
) {
  let timer: ReturnType<typeof setTimeout>;
  const unsub = useAppStore.subscribe(selector, () => {
    if (!guardRef.current) return;
    clearTimeout(timer);
    timer = setTimeout(async () => {
      try {
        await moving;
        const data = selector(useAppStore.getState());
        const dir = await resolveConfigDir();
        await saveJsonFile(joinPath(dir, filename), data);
        void pushConfig(filename, data);
      } catch (err) {
        console.error(`Failed to save ${filename}:`, err);
      }
    }, 500);
  });
  return () => {
    clearTimeout(timer);
    unsub();
  };
}

export function useAppConfiguration(): boolean {
  const [configLoaded, setConfigLoaded] = useState(false);

  // Theme system. Both wait for the configuration: until then the store holds
  // the defaults, and the theme on screen is the one public/boot.js restored.
  useTheme(configLoaded);

  // Auto dark-mode schedule — must run AFTER useTheme() so it wins the last
  // write to `data-theme` when enabled, and restores the user's themeMode
  // choice when disabled.
  useThemeScheduler(configLoaded);

  const configLoadedRef = useRef(false);
  // Settings received from the other windows are applied but never sent back.
  const settingsSyncRef = useRef(createSettingsSync());
  const windowLabelRef = useRef(useAppStore.getState().windowLabel);

  useEffect(() => {
    return useAppStore.subscribe(
      (state) => state.windowLabel,
      (label) => {
        windowLabelRef.current = label;
      },
    );
  }, []);

  // Load all configurations, check for pending files, and handle skipStartScreen before app load.
  useEffect(() => {
    async function initApp() {
      const store = useAppStore.getState();
      try {
        await getConfigDirCached();

        // 1. The machine-local file first: it is the one that says where the
        // vault is and which sede the rest of the configuration lives in, so
        // it has to be read before anything can be looked for.
        const savedSettings = await loadSettings().catch(() => null);
        if (savedSettings) {
          store.loadSettings(savedSettings);
        }

        // 2. Then the configuration itself, from whichever sede is in force.
        const dir = await resolveConfigDir();
        await loadConfiguration(dir);

        // 3. Check for pending files and handle skipStartScreen before marking loaded
        let pendingFiles: string[] = [];
        try {
          const { invoke } = await import("@tauri-apps/api/core");
          pendingFiles = await invoke<string[]>("get_pending_open_files");
        } catch {
          // Tauri or invoke not available (e.g. web/unit test environment)
        }

        if (pendingFiles.length > 0) {
          for (const file of pendingFiles) {
            await store.openFile(file);
          }
        } else {
          const { skipStartScreen } = useAppStore.getState().settings;
          if (skipStartScreen) {
            store.newFile();
          }
        }

      } catch (err) {
        console.error("Failed to initialize app configuration:", err);
      } finally {
        // Mark loaded AFTER all config is set, so auto-save subscribers don't fire on initial hydration.
        configLoadedRef.current = true;
        setConfigLoaded(true);
      }
    }
    initApp();
  }, []);

  // Changing the sede moves the configuration, it does not blank it: the
  // files are copied to the new home and the old ones are left where they
  // are, so a switch made by mistake costs nothing to undo.
  useEffect(() => {
    return useAppStore.subscribe(
      (state) => state.settings.configLocation,
      (location, previous) => {
        if (!configLoadedRef.current || location === previous) return;

        moving = moving.then(async () => {
          try {
            const appDir = await getConfigDirCached();
            const { vaultFolder } = useAppStore.getState().settings;
            const plan = configMigrationPlan(previous, location, appDir, vaultFolder);
            if (plan.length === 0) return;

            const destinationDir = configDirFor(location, appDir, vaultFolder);
            await createDirectory(destinationDir);
            await registerTrustedScope(destinationDir);

            await copyConfiguration(plan);

            const { toast } = await import("sonner");
            toast.success(i18n.t("settings.configLocation.moved"), {
              description: destinationDir,
              duration: 6000,
            });
          } catch (err) {
            console.error("Could not move the configuration:", err);
          }
        });
      },
    );
  }, []);

  // With the configuration bound to the vault, another vault brings its own.
  // Only one that has none starts from the settings in use: written over what
  // it had, they would be lost for every device that opens it.
  useEffect(() => {
    return useAppStore.subscribe(
      (state) => state.settings.vaultFolder,
      (vaultFolder, previous) => {
        if (!configLoadedRef.current) return;
        const { configLocation } = useAppStore.getState().settings;
        if (configLocation !== "vault") return;

        moving = moving.then(async () => {
          try {
            const appDir = await getConfigDirCached();
            const from = configDirFor(configLocation, appDir, previous);
            const dir = await resolveConfigDir();
            if (dir !== configDirFor(configLocation, appDir, vaultFolder)) return;
            if (dir === from || (await loadConfiguration(dir, true))) return;
            await copyConfiguration(
              CONFIG_FILES.map((file) => ({ file, source: joinPath(from, file), destination: joinPath(dir, file) })),
            );
          } catch (err) {
            console.error("Could not read the configuration of the vault:", err);
          }
        });
      },
    );
  }, []);

  // Auto-save settings, keybindings, snippets, and stats on change.
  useEffect(() => {
    const unsubs = [
      subscribeAutoSaveJson((s) => s.settings, "settings.json", configLoadedRef),
      subscribeAutoSaveJson((s) => s.keybindings, "keybindings.json", configLoadedRef),
      subscribeAutoSaveJson((s) => s.snippets, "snippets.json", configLoadedRef),
      subscribeAutoSaveJson((s) => s.cardPresets, "card-presets.json", configLoadedRef),
      subscribeAutoSaveJson((s) => s.writingStats, "writing-stats.json", configLoadedRef),
    ];
    return () => unsubs.forEach((fn) => fn());
  }, []);

  // Keep the existing settings auto-save via Tauri command (for Rust-side settings)
  // and broadcast changes to sibling windows so the main app reflects settings
  // changed from the standalone Settings window.
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout>;
    const unsub = useAppStore.subscribe(
      (state) => state.settings,
      (settings) => {
        if (!configLoadedRef.current) return;
        const shouldBroadcast = settingsSyncRef.current.shouldBroadcast(settings);
        clearTimeout(timer);
        timer = setTimeout(() => {
          saveSettings(settings).catch((err) =>
            console.error("Failed to save settings:", err),
          );

          if (!shouldBroadcast) return;
          import("@tauri-apps/api/event")
            .then(({ emit }) =>
              emit<SettingsChangedPayload>(SETTINGS_CHANGED_EVENT, {
                source: windowLabelRef.current,
                settings,
              }),
            )
            .catch(() => {});
        }, 500);
      },
    );
    return () => {
      clearTimeout(timer);
      unsub();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    import("@tauri-apps/api/event")
      .then(({ listen }) =>
        listen<SettingsChangedPayload>(SETTINGS_CHANGED_EVENT, (event) => {
          const payload = event.payload;
          if (!payload || payload.source === windowLabelRef.current) return;

          const store = useAppStore.getState();
          // Identical to ours: applying them would only re-render everything.
          if (!settingsSyncRef.current.receive(payload.settings, store.settings)) return;
          store.syncSettings(payload.settings);
          if (payload.settings.language) {
            void i18n.changeLanguage(payload.settings.language);
          }
        }),
      )
      .then((cleanup) => {
        if (cancelled) cleanup();
        else unlisten = cleanup;
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  return configLoaded;
}
