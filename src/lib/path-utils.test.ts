import { describe, expect, it } from "vitest";
import { NEW_FILE, renamedPath, stripExtension, tabLabel, UNTITLED } from "./path-utils";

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

describe("renamedPath", () => {
  it("keeps the extension and every dot of the new name", () => {
    expect(renamedPath("/casa/uno.md", " Capitolo 1.2 ")).toBe("/casa/Capitolo 1.2.md");
    expect(renamedPath("/casa/uno.md", "due.md")).toBe("/casa/due.md");
    expect(renamedPath("C:\\casa\\uno.TXT", "due.txt")).toBe("C:\\casa\\due.txt");
  });

  it("leaves the file in its folder, whatever the name", () => {
    expect(renamedPath("/casa/uno.md", "Cap. 1/2")).toBe("/casa/Cap. 1-2.md");
    expect(renamedPath("/casa/uno.md", "../Bozza")).toBe("/casa/..-Bozza.md");
  });

  it("does not take a dot in the folder for an extension", () => {
    expect(renamedPath("/casa/v1.2/Makefile", "Altro")).toBe("/casa/v1.2/Altro");
  });
});
