import { beforeEach, describe, expect, it, vi } from "vitest";
import { useAppStore } from "@/stores/app-store";
import { toLocalFileUrl } from "@/lib/local-file-url";
import { embedLocalImages, writingLanguage } from "./standalone-html";

const readImageBase64 = vi.hoisted(() => vi.fn());
vi.mock("@/lib/tauri", () => ({ readImageBase64 }));

describe("an exported HTML page", () => {
  beforeEach(() => {
    readImageBase64.mockReset();
    useAppStore.setState(useAppStore.getInitialState());
  });

  it("has its local pictures inside, each file read once", async () => {
    readImageBase64.mockResolvedValue("data:image/png;base64,AAAA");
    const img = `<img src="${toLocalFileUrl("/casa/mia/è.png")}" alt="uno">`;
    const html = await embedLocalImages(`<p>a &amp; b</p>${img}${img}<img src="https://x.it/a.png">`);
    const embedded = '<img src="data:image/png;base64,AAAA" alt="uno">';
    expect(html).toBe(`<p>a &amp; b</p>${embedded}${embedded}<img src="https://x.it/a.png">`);
    expect(readImageBase64.mock.calls).toEqual([["/casa/mia/è.png"]]);
  });

  it("keeps the relative path of a picture that cannot be read", async () => {
    readImageBase64.mockRejectedValue(new Error("no"));
    const html = await embedLocalImages(`<img src="${toLocalFileUrl("/casa/a.png")}" data-relative-src="a.png">`);
    expect(html).toBe('<img src="a.png" data-relative-src="a.png">');
  });

  it("says the language of the text, not always English", () => {
    const set = (spellcheckLanguage: "fr" | "disabled") =>
      useAppStore.setState((s) => ({ settings: { ...s.settings, language: "it", spellcheckLanguage } }));
    set("fr");
    expect(writingLanguage()).toBe("fr");
    set("disabled");
    expect(writingLanguage()).toBe("it");
  });
});
