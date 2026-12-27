import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import tauriConf from "../../src-tauri/tauri.conf.json";
import {
  classifyByExtension,
  isProjectProseCandidate,
  renamedEntryPath,
  newEntryPath,
  MARKDOWN_EXTENSIONS,
  PROSE_TEXT_EXTENSIONS,
  IMPORT_EXTENSIONS,
  CODE_EXTENSIONS,
} from "./document-formats";

describe("classifyByExtension", () => {
  it("classifies markdown as rich", () => {
    expect(classifyByExtension("/a/b.md")).toBe("rich");
    expect(classifyByExtension("/a/b.markdown")).toBe("rich");
  });

  it("opens the older Markdown spellings in the rich editor too", () => {
    expect(classifyByExtension("/a/b.mdown")).toBe("rich");
    expect(classifyByExtension("/a/b.MKD")).toBe("rich");
  });

  it("leaves R Markdown and Org in the code view, whose syntax TipTap would rewrite", () => {
    expect(classifyByExtension("/a/analisi.rmd")).toBe("code");
    expect(classifyByExtension("/a/note.org")).toBe("code");
    // The editor would drop its components and imports.
    expect(classifyByExtension("/a/b.MDX")).toBe("code");
  });

  it("classifies docx/odt/rtf as import", () => {
    expect(classifyByExtension("/a/b.docx")).toBe("import");
    expect(classifyByExtension("/a/b.rtf")).toBe("import");
    expect(classifyByExtension("/a/b.odt")).toBe("import");
  });

  it("classifies everything else as code", () => {
    expect(classifyByExtension("/a/b.html")).toBe("code");
    expect(classifyByExtension("/a/b.txt")).toBe("code");
    expect(classifyByExtension("/a/b.ini")).toBe("code");
    expect(classifyByExtension("/a/Makefile")).toBe("code");
    expect(classifyByExtension("/a/.gitignore")).toBe("code");
    expect(classifyByExtension("/a/b.weird")).toBe("code");
  });
});

describe("isProjectProseCandidate", () => {
  it("is true only for txt/text", () => {
    expect(isProjectProseCandidate("/p/cap1.txt")).toBe(true);
    expect(isProjectProseCandidate("/p/cap1.text")).toBe(true);
    expect(isProjectProseCandidate("/p/x.py")).toBe(false);
    expect(isProjectProseCandidate("/p/x.md")).toBe(false);
  });
});

describe("the Markdown file association", () => {
  it("lists exactly the extensions that open as Markdown", () => {
    const associations = tauriConf.bundle.fileAssociations as Array<{ ext: string[]; name: string }>;
    const markdown = associations.find((a) => a.name === "Markdown Document")!;
    expect([...markdown.ext].sort()).toEqual([...MARKDOWN_EXTENSIONS].sort());
  });
});

describe("the Linux desktop entry", () => {
  const linux = (tauriConf.bundle as { linux?: Record<string, { desktopTemplate?: string }> }).linux;
  const entry = readFileSync(resolve(__dirname, "../../src-tauri/linux/lettera.desktop"), "utf8");
  const mimeTypes = entry.match(/^MimeType=(.*)$/m)?.[1]?.split(";").filter(Boolean) ?? [];

  it("is the template of both the .deb and the .rpm", () => {
    expect(linux?.deb?.desktopTemplate).toBe("linux/lettera.desktop");
    expect(linux?.rpm?.desktopTemplate).toBe("linux/lettera.desktop");
  });

  // Without %F a file manager has no way to hand the double-clicked file over.
  it("passes the opened files to Lettera", () => {
    expect(entry).toMatch(/^Exec=\{\{exec\}\} %F$/m);
  });

  it("offers Lettera for Markdown, plain text and code, not for office documents", () => {
    for (const type of ["text/markdown", "text/plain", "text/x-python", "text/rust", "application/json"]) {
      expect(mimeTypes).toContain(type);
    }
    for (const type of ["text/html", "image/svg+xml", "text/csv", "application/rtf"]) {
      expect(mimeTypes).not.toContain(type);
    }
  });
});

describe("the Rust side", () => {
  const rust = readFileSync(resolve(__dirname, "../../src-tauri/src/document_formats.rs"), "utf8");
  /** The strings of `const <name>: &[&str] = &[…]` in document_formats.rs. */
  const rustList = (name: string) => {
    const body = rust.match(new RegExp(`const ${name}: &\\[&str\\] = &\\[([^\\]]*)\\]`))?.[1] ?? "";
    return [...body.matchAll(/"([^"]+)"/g)].map((m) => m[1]);
  };

  it("searches and previews the same Markdown and plain-text extensions", () => {
    expect(rustList("MARKDOWN_EXTENSIONS").sort()).toEqual([...MARKDOWN_EXTENSIONS].sort());
    expect(rustList("PROSE_TEXT_EXTENSIONS").sort()).toEqual([...PROSE_TEXT_EXTENSIONS].sort());
  });
});

describe("extension lists", () => {
  it("do not overlap and code includes the baseline", () => {
    for (const e of [...MARKDOWN_EXTENSIONS, ...IMPORT_EXTENSIONS]) {
      expect(CODE_EXTENSIONS).not.toContain(e);
    }
    for (const e of ["txt", "py", "rs", "html", "htm", "json", "sh", "tsx"]) {
      expect(CODE_EXTENSIONS).toContain(e);
    }
  });
});

describe("renamedEntryPath", () => {
  it("keeps the extension of a file if the new name has none", () => {
    expect(renamedEntryPath("/casa/uno.md", " Capitolo 1.2 ", false)).toBe("/casa/Capitolo 1.2.md");
    expect(renamedEntryPath("/casa/uno.md", "Lettera a Sig.Rossi", false)).toBe("/casa/Lettera a Sig.Rossi.md");
    expect(renamedEntryPath("/casa/uno.md", "uno", false)).toBe("/casa/uno.md");
  });

  it("changes the extension if the new name has one", () => {
    expect(renamedEntryPath("/casa/uno.md", "uno.TXT", false)).toBe("/casa/uno.TXT");
    expect(renamedEntryPath("/casa/foto.jpeg", "foto.jpg", false)).toBe("/casa/foto.jpg");
    expect(renamedEntryPath("/casa/Makefile", "uno.md", false)).toBe("/casa/uno.md");
  });

  it("gives a folder just the name written", () => {
    expect(renamedEntryPath("/casa/v1.md", "Parte 2", true)).toBe("/casa/Parte 2");
    expect(renamedEntryPath("/casa/v1.md", "a/b", true)).toBe("/casa/a-b");
  });
});

describe("newEntryPath", () => {
  it("makes a Markdown file of a name without extension", () => {
    expect(newEntryPath("/casa", "appunti", false)).toBe("/casa/appunti.md");
    expect(newEntryPath("/casa", " Capitolo 1.2 ", false)).toBe("/casa/Capitolo 1.2.md");
  });

  it("leaves the names that say what they are, and the folders", () => {
    expect(newEntryPath("/casa", "uno.md", false)).toBe("/casa/uno.md");
    expect(newEntryPath("/casa", "main.rs", false)).toBe("/casa/main.rs");
    expect(newEntryPath("/casa", ".gitignore", false)).toBe("/casa/.gitignore");
    expect(newEntryPath("/casa", "Parte 1.2", true)).toBe("/casa/Parte 1.2");
  });
});
