import { Editor } from "@tiptap/core";
import { afterEach, describe, expect, it } from "vitest";
import { createDocumentExtensions } from "../document-extensions";

let editor: Editor | null = null;

afterEach(() => {
  editor?.destroy();
  editor = null;
});

/** What the document has after a paste, as a list of `text` or `kind:text`. */
function paste(text: string, html = ""): string[] {
  editor = new Editor({
    element: document.createElement("div"),
    extensions: createDocumentExtensions({ placeholder: "" }),
    autofocus: "start",
  });
  const data: Record<string, string> = { "text/plain": text, "text/html": html };
  const event = new Event("paste", { bubbles: true, cancelable: true });
  Object.defineProperty(event, "clipboardData", {
    value: { getData: (type: string) => data[type] ?? "", types: Object.keys(data), files: [] },
  });
  editor.view.dom.dispatchEvent(event);
  const found: string[] = [];
  editor.state.doc.descendants((node, _pos, parent) => {
    if (!node.isText) return;
    const link = node.marks.find((m) => m.type.name === "link");
    const kind = link?.attrs.href ?? node.marks[0]?.type.name ?? (parent!.type.name === "paragraph" ? "" : parent!.type.name);
    found.push(kind ? `${kind}|${node.text}` : node.text!);
  });
  return found;
}

describe("paste rules", () => {
  it("i nomi di file con un trattino basso restano testo", () => {
    expect(paste("apri nome_file_lungo.txt e IMG_2023.jpg")).toEqual(["apri nome_file_lungo.txt e IMG_2023.jpg"]);
  });

  it("un link incollato porta ancora alla sua pagina", () => {
    const html = '<p>vai su <a href="https://esempio.it/pagina?x=1">esempio.it</a> ora</p>';
    expect(paste("", html)).toEqual(["vai su ", "https://esempio.it/pagina?x=1|esempio.it", " ora"]);
  });

  it("un indirizzo incollato come testo diventa un link, anche con un trattino basso", () => {
    expect(paste("vedi www.a.it/b_c ora")).toEqual(["vedi ", "http://www.a.it/b_c|www.a.it/b_c", " ora"]);
  });

  it("il codice incollato resta codice", () => {
    expect(paste("", "<p>a <code>a_x</code> e <code>$x$</code></p>")).toEqual(["a ", "code|a_x", " e ", "code|$x$"]);
  });

  it("una formula saltata non ferma le altre", () => {
    expect(paste("", "<p><code>a_x</code> e poi b_y qui</p>")).toEqual(["code|a_x", " e poi ", "mathInline|b_y", " qui"]);
  });
});
