/**
 * Where the configuration lives, and how it moves when you change your mind.
 *
 * One switch, two alternatives, valid for the whole configuration: settings,
 * shortcuts, snippets, card presets, writing statistics.
 *
 * - `app`: files in Lettera's own folder, travelling on the P2P channel as
 *   entities of their own. Change vault and the settings stay.
 * - `vault`: files inside the vault's `.lettera/`, carried like anything else
 *   in the vault. Settings follow the vault, and two vaults can have two
 *   different ones.
 *
 * Pure on purpose: no Tauri, no store. `useAppConfiguration` does the reading
 * and writing, this decides where.
 */

export type ConfigLocation = "app" | "vault";

/** The configuration files the switch governs, in load order. */
export const CONFIG_FILES = [
  "settings.json",
  "keybindings.json",
  "snippets.json",
  "card-presets.json",
  "writing-stats.json",
] as const;

export type ConfigFile = (typeof CONFIG_FILES)[number];

/** Reserved key prefix for configuration that belongs to the app, not a vault. */
const APP_CONFIG_KEY_PREFIX = ".lettera-config";

/** The vault's own folder, where vault-bound configuration lives. */
export const VAULT_CONFIG_DIR = ".lettera";

/**
 * Settings that describe *this* machine and must never arrive from elsewhere.
 *
 * Where the vault is mounted, which sede the config uses, what the legacy
 * cloud folder was: all of it is local truth. A copy from another device
 * would point this one at a path that does not exist here, and in the case of
 * `vaultFolder` it would do so through the very file it just read.
 */
const MACHINE_LOCAL_SETTINGS_KEYS = [
  "vaultFolder",
  "configLocation",
  "syncFolder",
  "syncFolderMigrated",
  "syncPromptDismissed",
] as const;

type MachineLocalSettingsKey = (typeof MACHINE_LOCAL_SETTINGS_KEYS)[number];

/** The machine-local part of the settings, to keep when the rest is replaced. */
export function machineLocalSettings<T extends Record<MachineLocalSettingsKey, unknown>>(
  settings: T,
): Pick<T, MachineLocalSettingsKey> {
  return Object.fromEntries(
    MACHINE_LOCAL_SETTINGS_KEYS.map((key) => [key, settings[key]]),
  ) as Pick<T, MachineLocalSettingsKey>;
}

/** Strips the machine-local keys from a settings payload read from elsewhere. */
export function stripMachineLocalSettings<T extends Record<string, unknown>>(
  settings: T,
): Partial<T> {
  const safe: Record<string, unknown> = { ...settings };
  for (const key of MACHINE_LOCAL_SETTINGS_KEYS) delete safe[key];
  return safe as Partial<T>;
}

/**
 * Paths of this machine that its own files do have, and that another device
 * must neither get nor give: with them it would lose where its backups go.
 */
const NOT_SHARED_SETTINGS_KEYS = ["backupFolder", "recentFiles", "pinnedFiles"];

/** The settings that travel between the devices. */
export function sharedSettings<T extends Record<string, unknown>>(settings: T): Partial<T> {
  const safe = stripMachineLocalSettings(settings);
  for (const key of NOT_SHARED_SETTINGS_KEYS) delete safe[key];
  return safe;
}

/**
 * The location actually in force.
 *
 * Asking for the vault without having one is not an error worth blocking on:
 * the configuration falls back to the app folder and moves in the day a vault
 * is chosen.
 */
export function effectiveConfigLocation(
  location: ConfigLocation,
  vaultFolder: string,
): ConfigLocation {
  return location === "vault" && vaultFolder ? "vault" : "app";
}

/** The directory the configuration files are read from and written to. */
export function configDirFor(
  location: ConfigLocation,
  appConfigDir: string,
  vaultFolder: string,
): string {
  if (effectiveConfigLocation(location, vaultFolder) === "app") return appConfigDir;

  const separator = vaultFolder.includes("\\") ? "\\" : "/";
  const trimmed = vaultFolder.replace(/[/\\]+$/, "") || vaultFolder;
  return `${trimmed}${separator}${VAULT_CONFIG_DIR}`;
}

/**
 * The key a configuration file travels under.
 *
 * App-global config gets a namespace of its own, so it reaches devices that
 * have picked a different vault, or none. Vault-bound config is an ordinary
 * path inside the vault, which is exactly what makes it follow the vault.
 */
export function configSyncKey(location: ConfigLocation, file: ConfigFile): string {
  return location === "vault"
    ? `${VAULT_CONFIG_DIR}/${file}`
    : `${APP_CONFIG_KEY_PREFIX}/${file}`;
}

/**
 * Read a key back: which file it is and which sede it belongs to. Null for
 * anything that is not configuration, which is most of what arrives.
 */
export function parseConfigKey(
  key: string,
): { file: ConfigFile; location: ConfigLocation } | null {
  for (const [prefix, location] of [
    [`${APP_CONFIG_KEY_PREFIX}/`, "app"],
    [`${VAULT_CONFIG_DIR}/`, "vault"],
  ] as const) {
    if (!key.startsWith(prefix)) continue;
    const file = key.slice(prefix.length);
    if ((CONFIG_FILES as readonly string[]).includes(file)) {
      return { file: file as ConfigFile, location };
    }
  }
  return null;
}

export interface ConfigMove {
  file: ConfigFile;
  source: string;
  destination: string;
}

/**
 * What has to move when the switch changes.
 *
 * Changing sede migrates what is there, it does not blank it: the files are
 * copied to the new home and the old ones stay behind, so a switch made by
 * mistake costs nothing to undo.
 *
 * Empty when the two sedi resolve to the same directory, which is what
 * happens when the vault mode is asked for without a vault.
 */
export function configMigrationPlan(
  from: ConfigLocation,
  to: ConfigLocation,
  appConfigDir: string,
  vaultFolder: string,
): ConfigMove[] {
  const source = configDirFor(from, appConfigDir, vaultFolder);
  const destination = configDirFor(to, appConfigDir, vaultFolder);
  if (source === destination) return [];

  const separator = destination.includes("\\") ? "\\" : "/";
  return CONFIG_FILES.map((file) => ({
    file,
    source: `${source}${source.includes("\\") ? "\\" : "/"}${file}`,
    destination: `${destination}${separator}${file}`,
  }));
}
