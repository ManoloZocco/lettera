import { readFileSync } from "node:fs";
import path from "node:path";
import { describe, expect, it } from "vitest";

type WindowConf = Record<string, unknown>;
const read = (name: string) =>
  JSON.parse(readFileSync(path.resolve(__dirname, "../../src-tauri", name), "utf8")) as { app: { windows: WindowConf[] } };

// tauri.macos.conf.json replaces the whole windows array (JSON Merge Patch), so
// it must repeat the main window and change only what macOS needs.
describe("tauri.macos.conf.json", () => {
  it("is the main window of tauri.conf.json, opaque", () => {
    const [main] = read("tauri.conf.json").app.windows;
    const [mac] = read("tauri.macos.conf.json").app.windows;
    expect(mac).toEqual({ ...main, transparent: false });
  });
});
