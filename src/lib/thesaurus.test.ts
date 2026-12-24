import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import Link from "@tiptap/extension-link";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import {
  getThesaurusTarget,
  lookupSynonyms,
  matchCase,
  replaceTarget,
  thesaurusLanguageFor,
} from "./thesaurus";

let editor: Editor | null = null;

function makeEditor(content: string) {
  editor = new Editor({
    element: document.createElement("div"),
    extensions: [StarterKit.configure({ link: false }), Link],
    content,
  });
  return editor;
}

/** Puts the cursor right before the `n`-th occurrence of `needle` (plus `shift`). */
function cursorAt(e: Editor, needle: string, shift = 0) {
  let found = -1;
  e.state.doc.descendants((node, pos) => {
    if (found >= 0 || !node.isText) return;
    const i = node.text!.indexOf(needle);
    if (i >= 0) found = pos + i;
  });
  e.commands.setTextSelection(found + shift);
}

function select(e: Editor, needle: string) {
  let from = -1;
  e.state.doc.descendants((node, pos) => {
    if (from >= 0 || !node.isText) return;
    const i = node.text!.indexOf(needle);
    if (i >= 0) from = pos + i;
  });
  e.commands.setTextSelection({ from, to: from + needle.length });
}

afterEach(() => {
  editor?.destroy();
  editor = null;
});

describe("thesaurusLanguageFor", () => {
  it("follows the document language, else the interface", () => {
    expect(thesaurusLanguageFor("it", "en")).toBe("it");
    expect(thesaurusLanguageFor("en", "it")).toBe("en");
    expect(thesaurusLanguageFor("disabled", "it-IT")).toBe("it");
    expect(thesaurusLanguageFor("fr", "it")).toBeNull();
    expect(thesaurusLanguageFor("disabled", "de")).toBeNull();
  });
});

describe("getThesaurusTarget", () => {
  it("takes the word around the cursor, wherever in it the cursor is", () => {
    const e = makeEditor("<p>Una casa bella.</p>");
    for (const shift of [0, 2, 4]) {
      cursorAt(e, "casa", shift);
      expect(getThesaurusTarget(e.state, "it")).toMatchObject({ text: "casa", before: "Una" });
    }
    cursorAt(e, "bella", 5); // right before the full stop
    expect(getThesaurusTarget(e.state, "it")?.text).toBe("bella");
  });

  it("trims spaces and punctuation from a selection", () => {
    const e = makeEditor("<p>Era «bellissima», disse.</p>");
    select(e, "«bellissima», ");
    expect(getThesaurusTarget(e.state, "it")?.text).toBe("bellissima");
  });

  it("leaves an elided article out of the word", () => {
    const e = makeEditor("<p>Vide l’amico e dell'altro.</p>");
    cursorAt(e, "amico", 1);
    const t = getThesaurusTarget(e.state, "it")!;
    expect(t.text).toBe("amico");
    expect(t.before).toBe("l’");
    expect(e.state.doc.textBetween(t.from, t.to)).toBe("amico");
    cursorAt(e, "altro", 1);
    expect(getThesaurusTarget(e.state, "it")?.text).toBe("altro");
  });

  it("does not take the end of a longer word for an article", () => {
    const e = makeEditor("<p>rispose'amico</p>");
    select(e, "amico");
    expect(getThesaurusTarget(e.state, "it")).toMatchObject({ text: "amico", before: null });
  });

  it("keeps English contractions and hyphenated words whole", () => {
    const e = makeEditor("<p>A well-known place.</p>");
    cursorAt(e, "known", 1);
    expect(getThesaurusTarget(e.state, "en")?.text).toBe("well-known");
  });

  it("refuses what it cannot look up", () => {
    const e = makeEditor("<p>Una casa.</p><p>Altro.</p><pre><code>let casa = 1</code></pre>");
    e.commands.setTextSelection(4); // the end of "Una"
    expect(getThesaurusTarget(e.state, "it")?.text).toBe("Una");
    // Across two paragraphs.
    e.commands.setTextSelection({ from: 2, to: 13 });
    expect(getThesaurusTarget(e.state, "it")).toBeNull();
    // In a code block.
    cursorAt(e, "let casa", 5);
    expect(getThesaurusTarget(e.state, "it")).toBeNull();
    // A sentence, not a word.
    const long = makeEditor("<p>uno due tre quattro cinque sei</p>");
    select(long, "uno due tre quattro cinque");
    expect(getThesaurusTarget(long.state, "it")).toBeNull();
    long.destroy();
  });

  it("refuses inline code", () => {
    const e = makeEditor("<p>Usa <code>casa</code> qui.</p>");
    cursorAt(e, "casa", 2);
    expect(getThesaurusTarget(e.state, "it")).toBeNull();
  });
});

describe("matchCase", () => {
  it("restores capitals", () => {
    expect(matchCase("bello", "carino", "it")).toBe("carino");
    expect(matchCase("Bello", "carino", "it")).toBe("Carino");
    expect(matchCase("BELLO", "carino", "it")).toBe("CARINO");
    expect(matchCase("È", "sta", "it")).toBe("Sta");
    expect(matchCase("Città", "à pieno", "it")).toBe("À pieno");
  });
});

describe("replaceTarget", () => {
  it("replaces the word as one undo step and keeps its marks", () => {
    const e = makeEditor('<p>Una <strong>casa</strong> e un <a href="https://x.it">giardino</a>.</p>');
    cursorAt(e, "casa", 1);
    const t = getThesaurusTarget(e.state, "it")!;
    expect(replaceTarget(e, t, "dimora")).toBe(true);
    expect(e.getHTML()).toContain("<strong>dimora</strong>");
    expect(e.state.selection.from).toBe(t.from + "dimora".length);

    cursorAt(e, "giardino", 2);
    const link = getThesaurusTarget(e.state, "it")!;
    replaceTarget(e, link, "orto");
    expect(e.getHTML()).toContain('href="https://x.it"');
    expect(e.getHTML()).toMatch(/<a [^>]*>orto<\/a>/);

    e.commands.undo();
    expect(e.getHTML()).toMatch(/<a [^>]*>giardino<\/a>/);
    expect(e.getHTML()).toContain("<strong>dimora</strong>");
    e.commands.undo();
    expect(e.getHTML()).toContain("<strong>casa</strong>");
  });

  it("keeps typing before and after apart from the replacement", () => {
    const e = makeEditor("<p>casa</p>");
    e.commands.setTextSelection(5);
    e.commands.insertContent(" bella");
    cursorAt(e, "casa", 1);
    replaceTarget(e, getThesaurusTarget(e.state, "it")!, "dimora");
    e.commands.insertContent("!");
    e.commands.undo();
    expect(e.getText()).toBe("dimora bella");
    e.commands.undo();
    expect(e.getText()).toBe("casa bella");
  });

  it("does nothing when the text changed meanwhile", () => {
    const e = makeEditor("<p>casa</p>");
    cursorAt(e, "casa", 1);
    const t = getThesaurusTarget(e.state, "it")!;
    e.commands.setContent("<p>cosa</p>");
    expect(replaceTarget(e, t, "dimora")).toBe(false);
    expect(e.getText()).toBe("cosa");
  });
});

describe("lookupSynonyms", () => {
  it("sends the word, normalized, to the Rust command", async () => {
    vi.mocked(invoke).mockResolvedValue({ lang: "it", entries: [] });
    await lookupSynonyms("città", "it", null, true);
    expect(invoke).toHaveBeenCalledWith("thesaurus_lookup", { word: "città", lang: "it", before: null, adapt: true });
  });
});
