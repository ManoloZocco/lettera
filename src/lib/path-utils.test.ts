import { describe, expect, it } from "vitest";
import { NEW_FILE, stripExtension, tabLabel, UNTITLED } from "./path-utils";

describe("tabLabel", () => {
  const label = (path: string, title: string) => tabLabel({ path, title }, "Senza titolo");

  it("names a new document only if it has a name", () => {
    expect(label(NEW_FILE, UNTITLED)).toBe("Senza titolo");
    expect(label(NEW_FILE, "")).toBe("Senza titolo");
    expect(label(NEW_FILE, "Tesi finale")).toBe("Tesi finale");
  });

  it("keeps the whole title, dots included, and a file that is really called Untitled", () => {
    expect(label(NEW_FILE, "v1.2 bozza")).toBe("v1.2 bozza");
    expect(label("/casa/Untitled.md", UNTITLED)).toBe("Untitled");
  });
});

describe("stripExtension", () => {
  it("keeps the whole name of a file that starts with its only dot", () => {
    expect(stripExtension(".gitignore")).toBe(".gitignore");
    expect(stripExtension("v1.2 bozza.md")).toBe("v1.2 bozza");
    expect(stripExtension("Makefile")).toBe("Makefile");
  });
});
