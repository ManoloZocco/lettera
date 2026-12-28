import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { Schema } from "@tiptap/pm/model";
import type { Editor } from "@tiptap/react";
import { useAppStore } from "@/stores/app-store";
import type { SpellcheckLanguage } from "@/stores/app-store";
import { useAutoLanguageDetect } from "./useAutoLanguageDetect";

const schema = new Schema({ nodes: { doc: { content: "text*" }, text: {} } });
const TEXT = "Era una notte buia e tempestosa, e la pioggia cadeva a torrenti sulla città. ".repeat(3);

function editorWith(text: string): Editor {
  const doc = schema.node("doc", null, [schema.text(text)]);
  return { state: { doc }, isDestroyed: false, on: vi.fn(), off: vi.fn() } as unknown as Editor;
}

async function languageAfterOpening(from: SpellcheckLanguage) {
  useAppStore.getState().setSpellcheckLanguage(from);
  const editor = editorWith(TEXT);
  const Probe = () => {
    useAutoLanguageDetect(editor);
    return null;
  };
  const root = createRoot(document.createElement("div"));
  act(() => root.render(<Probe />));
  await new Promise((done) => setTimeout(done, 1500));
  act(() => root.unmount());
  return useAppStore.getState().settings.spellcheckLanguage;
}

describe("useAutoLanguageDetect", () => {
  // The language tables load on first use: on a busy machine that can take longer than the wait above.
  beforeAll(() => import("franc-min"));

  let before: SpellcheckLanguage;
  beforeEach(() => {
    before = useAppStore.getState().settings.spellcheckLanguage;
  });
  afterEach(() => useAppStore.getState().setSpellcheckLanguage(before));

  it("follows the language of the text", async () => {
    expect(await languageAfterOpening("en")).toBe("it");
  });

  it("leaves a spell checker that is off as it is", async () => {
    expect(await languageAfterOpening("disabled")).toBe("disabled");
  });
});
