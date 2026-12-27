import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { describe, expect, it } from "vitest";
import tauriConf from "../../src-tauri/tauri.conf.json";
import windowsConf from "../../src-tauri/tauri.windows.conf.json";

const hooks = readFileSync(resolve(__dirname, "../../src-tauri", windowsConf.bundle.windows.nsis.installerHooks), "utf8").replace(/\r/g, "");
/** The "extension name" pairs that a list of the hooks goes through. */
const list = (macro: string) =>
  [...hooks.match(new RegExp(`^!macro ${macro} DO$([\\s\\S]*?)^!macroend$`, "m"))![1]!.matchAll(/\$\{DO\} "(.*?)" "(.*?)"/g)].map(
    ([, ext, name]) => `${ext} ${name}`,
  );
const pairs = (rank: string) =>
  tauriConf.bundle.fileAssociations.filter((a) => a.rank === rank).flatMap((a) => a.ext.map((ext) => `${ext} ${a.name}`));

describe("the types of file on Windows", () => {
  // The template would make Lettera the default of every association it is given.
  it("are left to the hooks of the installer", () => {
    expect(windowsConf.bundle.fileAssociations).toEqual([]);
    expect(hooks).toContain("!insertmacro LETTERA_MARKDOWN LETTERA_TAKE");
    expect(hooks).toContain("!insertmacro LETTERA_OTHERS LETTERA_OFFER");
  });

  it("the installer goes through the same types as the configuration", () => {
    expect(list("LETTERA_MARKDOWN")).toEqual(pairs("Default"));
    expect(list("LETTERA_OTHERS")).toEqual(pairs("Alternate"));
  });
});
