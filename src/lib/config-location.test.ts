import { describe, expect, it } from "vitest";
import {
  configDirFor,
  configMigrationPlan,
  configSyncKey,
  effectiveConfigLocation,
  parseConfigKey,
  sharedSettings,
  stripMachineLocalSettings,
} from "./config-location";

describe("effectiveConfigLocation", () => {
  it("keeps the app folder when that is the choice", () => {
    expect(effectiveConfigLocation("app", "/home/m/Scrittura")).toBe("app");
  });

  it("uses the vault when there is one", () => {
    expect(effectiveConfigLocation("vault", "/home/m/Scrittura")).toBe("vault");
  });

  it("falls back to the app folder when the vault mode has no vault", () => {
    expect(effectiveConfigLocation("vault", "")).toBe("app");
  });
});

describe("configDirFor", () => {
  it("points at Lettera's own folder in app mode", () => {
    expect(configDirFor("app", "/home/m/.config/lettera", "/home/m/Scrittura")).toBe(
      "/home/m/.config/lettera",
    );
  });

  it("points inside the vault in vault mode", () => {
    expect(configDirFor("vault", "/home/m/.config/lettera", "/home/m/Scrittura")).toBe(
      "/home/m/Scrittura/.lettera",
    );
  });

  it("drops a trailing separator on the vault", () => {
    expect(configDirFor("vault", "/home/m/.config/lettera", "/home/m/Scrittura/")).toBe(
      "/home/m/Scrittura/.lettera",
    );
  });

  it("follows Windows separators", () => {
    expect(configDirFor("vault", "C:\\Users\\m\\AppData\\lettera", "C:\\Users\\m\\Vault")).toBe(
      "C:\\Users\\m\\Vault\\.lettera",
    );
  });

  it("stays in the app folder when the vault mode has no vault", () => {
    expect(configDirFor("vault", "/home/m/.config/lettera", "")).toBe("/home/m/.config/lettera");
  });
});

describe("configSyncKey", () => {
  it("gives app config a namespace of its own", () => {
    expect(configSyncKey("app", "settings.json")).toBe(".lettera-config/settings.json");
  });

  it("gives vault config an ordinary vault path", () => {
    expect(configSyncKey("vault", "snippets.json")).toBe(".lettera/snippets.json");
  });
});

describe("parseConfigKey", () => {
  it("reads back both sedi", () => {
    expect(parseConfigKey(".lettera-config/settings.json")).toEqual({
      file: "settings.json",
      location: "app",
    });
    expect(parseConfigKey(".lettera/keybindings.json")).toEqual({
      file: "keybindings.json",
      location: "vault",
    });
  });

  it("ignores anything that is not one of the configuration files", () => {
    expect(parseConfigKey("capitoli/uno.md")).toBeNull();
    expect(parseConfigKey(".lettera/history/uno.md/1.md")).toBeNull();
    expect(parseConfigKey(".lettera-config/segreti.json")).toBeNull();
  });
});

describe("configMigrationPlan", () => {
  it("moves every configuration file to the new home", () => {
    const plan = configMigrationPlan("app", "vault", "/home/m/.config/lettera", "/home/m/Scrittura");

    expect(plan).toHaveLength(5);
    expect(plan[0]).toEqual({
      file: "settings.json",
      source: "/home/m/.config/lettera/settings.json",
      destination: "/home/m/Scrittura/.lettera/settings.json",
    });
    expect(plan[plan.length - 1]?.destination).toBe(
      "/home/m/Scrittura/.lettera/writing-stats.json",
    );
  });

  it("moves them back the other way too", () => {
    const plan = configMigrationPlan("vault", "app", "/home/m/.config/lettera", "/home/m/Scrittura");

    expect(plan[0]).toEqual({
      file: "settings.json",
      source: "/home/m/Scrittura/.lettera/settings.json",
      destination: "/home/m/.config/lettera/settings.json",
    });
  });

  it("has nothing to do when both sedi are the same folder", () => {
    expect(configMigrationPlan("app", "vault", "/home/m/.config/lettera", "")).toEqual([]);
    expect(
      configMigrationPlan("app", "app", "/home/m/.config/lettera", "/home/m/Scrittura"),
    ).toEqual([]);
  });
});

describe("sharedSettings", () => {
  it("leaves out the paths of this machine", () => {
    expect(
      sharedSettings({ theme: "dark", vaultFolder: "/v", backupFolder: "", recentFiles: [], pinnedFiles: [] }),
    ).toEqual({ theme: "dark" });
  });
});

describe("stripMachineLocalSettings", () => {
  it("drops what describes this machine and keeps the rest", () => {
    const incoming = {
      theme: "dark",
      vaultFolder: "/altro/dispositivo/Scrittura",
      configLocation: "vault",
      syncFolder: "/Dropbox/lettera",
      syncFolderMigrated: true,
      syncPromptDismissed: true,
    };

    expect(stripMachineLocalSettings(incoming)).toEqual({ theme: "dark" });
  });

  it("leaves the original untouched", () => {
    const incoming = { theme: "dark", vaultFolder: "/altrove" };
    stripMachineLocalSettings(incoming);
    expect(incoming.vaultFolder).toBe("/altrove");
  });
});
