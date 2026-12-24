import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { Editor } from "@tiptap/core";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import { useAppStore } from "@/stores/app-store";

const SNIPPETS = {
  ";saluti": "Cordiali saluti",
  ";forte": "**uno** due",
  ";due": "riga uno\n\nriga due",
  ";elenco": "- a\n- b",
  ";titolo": "# Titolo",
};

let editor: Editor | null = null;

beforeEach(() => {
  const snippets = Object.entries(SNIPPETS).map(([trigger, content]) => ({ id: trigger, label: trigger, trigger, content }));
  useAppStore.setState({ snippets });
});

afterEach(() => {
  editor?.destroy();
  editor = null;
  useAppStore.setState({ snippets: [] });
});

/** Presses `key` with the cursor at `^`: what comes out, with the cursor marked again. */
function press(html: string, key: "Tab" | " "): string {
  const ed = new Editor({ element: document.createElement("div"), extensions: createDocumentExtensions({ placeholder: "" }), content: html });
  editor = ed;
  let at = 0;
  ed.state.doc.descendants((node, pos) => {
    const i = node.text?.indexOf("^") ?? -1;
    if (i >= 0) at = pos + i;
  });
  ed.view.dispatch(ed.state.tr.delete(at, at + 1));
  ed.commands.setTextSelection(at);
  ed.view.someProp("handleKeyDown", (f) => f(ed.view, new KeyboardEvent("keydown", { key })) || undefined);
  ed.view.dispatch(ed.state.tr.insertText("^"));
  return ed.getHTML().replace(/ (class|data-[\w-]+)="[^"]*"/g, "").replace(/<p><\/p>$/, "");
}

describe("SnippetExpander", () => {
  it("uno snippet di una riga entra nella frase senza spezzare il paragrafo", () => {
    expect(press("<p>ciao ;saluti^ dopo</p>", "Tab")).toBe("<p>ciao Cordiali saluti^ dopo</p>");
    expect(press("<p>ciao ;saluti^</p>", " ")).toBe("<p>ciao Cordiali saluti ^</p>");
    expect(press("<p>ciao ;forte^ dopo</p>", "Tab")).toBe("<p>ciao <strong>uno</strong> due^ dopo</p>");
  });

  it("con più paragrafi il primo e l'ultimo si uniscono al testo intorno", () => {
    expect(press("<p>ciao ;due^ dopo</p>", "Tab")).toBe("<p>ciao riga uno</p><p>riga due^ dopo</p>");
  });

  it("un elenco o un titolo prendono il posto della riga vuota, o stanno fra le due metà", () => {
    expect(press("<p>;elenco^</p>", " ")).toBe("<ul><li><p>a</p></li><li><p>b ^</p></li></ul>");
    expect(press("<p>;titolo^</p>", "Tab")).toBe("<h1>Titolo^</h1>");
    expect(press("<p>ciao ;titolo^ dopo</p>", "Tab")).toBe("<p>ciao </p><h1>Titolo^</h1><p> dopo</p>");
  });

  it("nel codice il contenuto resta com'è scritto", () => {
    expect(press("<pre><code>;forte^</code></pre>", "Tab")).toBe("<pre><code>**uno** due^</code></pre>");
  });

  it("vale solo come parola intera", () => {
    expect(press("<p>a;saluti^</p>", "Tab")).not.toContain("Cordiali");
  });
});
