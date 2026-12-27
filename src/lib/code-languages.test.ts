import { describe, it, expect } from "vitest";
import i18n from "@/i18n";
import { codeLanguageForPath, codeLanguageLabel, loadCodeLanguage } from "./code-languages";

describe("codeLanguageForPath", () => {
  it.each([
    ["/a/x.py", "python"],
    ["/a/x.rs", "rust"],
    ["/a/x.cpp", "cpp"],
    ["/a/x.h", "cpp"],
    ["/a/x.ini", "ini"],
    ["/a/x.conf", "ini"],
    ["/a/x.bat", "plain"],
    ["/a/x.html", "html"],
    ["/a/x.tsx", "tsx"],
    ["/a/x.txt", "plain"],
    ["/a/x.weird", "plain"],
    ["/a/Makefile", "plain"],
    ["/a/x.sh", "shell"],
    ["/a/x.ps1", "powershell"],
    ["/a/x.toml", "toml"],
    ["/a/x.md", "markdown"],
    ["/a/x.mdx", "mdx"],
    ["/a/x.mkd", "markdown"],
  ])("%s -> %s", (path, id) => {
    expect(codeLanguageForPath(path)).toBe(id);
  });
});

describe("codeLanguageLabel", () => {
  it("returns visible names", () => {
    expect(codeLanguageLabel("python")).toBe("Python");
    expect(codeLanguageLabel("ini")).toBe("INI");
  });
  it("translates the plain label", async () => {
    await i18n.changeLanguage("en");
    expect(codeLanguageLabel("plain")).toBe("Plain text");
    await i18n.changeLanguage("it");
    expect(codeLanguageLabel("plain")).toBe("Testo semplice");
  });
});

describe("loadCodeLanguage", () => {
  it("returns null for plain", async () => {
    expect(await loadCodeLanguage("plain")).toBeNull();
  });
  it("loads python", async () => {
    expect(await loadCodeLanguage("python")).not.toBeNull();
  });
  it("loads every non-plain language", async () => {
    const ids = ["javascript","typescript","jsx","tsx","python","rust","cpp","json","html","css","xml","yaml","sql","java","go","shell","toml","ini","powershell","markdown"] as const;
    for (const id of ids) expect(await loadCodeLanguage(id)).not.toBeNull();
  });
});
