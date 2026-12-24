import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import i18n from "@/i18n";
import { FindReplace } from "./FindReplace";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

describe("FindReplace", () => {
  let root: Root;
  let editor: Editor;
  const host = document.createElement("div");

  beforeAll(async () => void (await i18n.changeLanguage("it")));

  afterEach(() => {
    act(() => root.unmount());
    editor.destroy();
    host.remove();
    vi.useRealTimers();
  });

  function show(html: string) {
    vi.useFakeTimers();
    document.body.appendChild(host);
    const page = document.createElement("div");
    host.appendChild(page);
    editor = new Editor({ element: page, extensions: [StarterKit], content: html });
    root = createRoot(host.appendChild(document.createElement("div")));
    act(() => root.render(<FindReplace editor={editor} visible showReplace onClose={() => {}} />));
  }

  const wait = () => act(() => void vi.advanceTimersByTime(200));

  function type(label: string, text: string) {
    const field = host.querySelector<HTMLInputElement>(`input[aria-label="${label}"]`)!;
    act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(field, text);
      field.dispatchEvent(new Event("input", { bubbles: true }));
    });
    wait();
  }

  function click(label: string) {
    act(() => host.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!.click());
    wait();
  }

  const count = () => host.querySelector('[role="status"] [aria-hidden]')!.textContent;

  it("sostituire una parola all'inizio di un paragrafo non lo unisce a quello prima", () => {
    show("<p>uno</p><p>due</p><p>tre</p><p>due</p>");
    type("Trova", "due");
    type("Sostituisci con", "2");
    click("Sostituisci tutto");
    expect(editor.getHTML()).toBe("<p>uno</p><p>2</p><p>tre</p><p>2</p>");
  });

  it("non trova parole a cavallo di due paragrafi", () => {
    show("<p>por</p><p>ta e porta</p>");
    type("Trova", "porta");
    expect(count()).toBe("1/1");
  });

  it("sostituire con niente cancella", () => {
    show("<p>molto molto bello</p>");
    type("Trova", "molto ");
    click("Sostituisci tutto");
    expect(editor.getHTML()).toBe("<p>bello</p>");
  });

  it("mette il testo com'è scritto, con lo stile di quello che sostituisce", () => {
    show("<p>il <strong>primo</strong> e il primo</p>");
    type("Trova", "primo");
    type("Sostituisci con", "<i>a</i>");
    click("Sostituisci");
    expect(editor.getHTML()).toBe("<p>il <strong>&lt;i&gt;a&lt;/i&gt;</strong> e il primo</p>");
    click("Sostituisci tutto");
    expect(editor.getHTML()).toBe("<p>il <strong>&lt;i&gt;a&lt;/i&gt;</strong> e il &lt;i&gt;a&lt;/i&gt;</p>");
  });

  it("le lettere accentate fanno parte delle parole", () => {
    show("<p>perché è così: perch</p><p>è</p>");
    click("Parola intera");
    type("Trova", "perch");
    expect(count()).toBe("1/1");
    type("Trova", "è");
    expect(count()).toBe("1/2");
  });

  it("dopo una sostituzione passa al risultato che segue", () => {
    show("<p>a b a b a</p>");
    type("Trova", "a");
    click("Risultato successivo");
    type("Sostituisci con", "aa");
    click("Sostituisci");
    expect(editor.getHTML()).toBe("<p>a b aa b a</p>");
    expect(count()).toBe("4/4");
  });

  it("segue il testo che cambia mentre è aperto", () => {
    show("<p>uno due</p>");
    type("Trova", "due");
    act(() => void editor.commands.insertContentAt(1, "zero "));
    wait();
    type("Sostituisci con", "2");
    click("Sostituisci tutto");
    expect(editor.getHTML()).toBe("<p>zero uno 2</p>");
  });

  it("un'espressione che può essere vuota non blocca l'app", () => {
    show("<p>aab</p><p></p><p>ba</p>");
    click("Usa espressione regolare");
    type("Trova", "a*");
    expect(count()).toBe("1/2");
    type("Trova", "^.*$");
    expect(count()).toBe("1/2");
    type("Trova", "(");
    expect(count()).toBe("0/0");
  });

  it("trova intorno agli a capo e ai segni speciali", () => {
    show("<p>1/2 (uno)<br>due <em>o</em>ro.</p>");
    type("Trova", "oro.");
    expect(count()).toBe("1/1");
    type("Trova", "/2 (");
    expect(count()).toBe("1/1");
    click("Sostituisci tutto");
    expect(editor.getHTML()).toBe("<p>1uno)<br>due <em>o</em>ro.</p>");
  });

  it("le espressioni regolari conoscono le lettere accentate e le emoji", () => {
    show("<p>perché no 😀!</p>");
    click("Usa espressione regolare");
    type("Trova", "\\bperch\\b");
    expect(count()).toBe("0/0");
    type("Trova", "[^\\w ]!");
    type("Sostituisci con", ".");
    click("Sostituisci tutto");
    expect(editor.getHTML()).toBe("<p>perché no .</p>");
    type("Trova", "\\w+");
    expect(count()).toBe("1/2");
    type("Trova", "\\-|no");
    expect(count()).toBe("1/1");
  });

  it("dopo una ricarica dal disco non sostituisce nei posti di prima", () => {
    show("<p>uno due tre</p>");
    type("Trova", "due");
    type("Sostituisci con", "2");
    // As the app does when another program changes the file, and with no time to look again.
    act(() => void editor.commands.setContent("<p>prima di tutto uno e due</p>", { emitUpdate: false }));
    act(() => host.querySelector<HTMLButtonElement>('button[aria-label="Sostituisci"]')!.click());
    expect(editor.getHTML()).toBe("<p>prima di tutto uno e due</p>");
    act(() => host.querySelector<HTMLButtonElement>('button[aria-label="Sostituisci tutto"]')!.click());
    expect(editor.getHTML()).toBe("<p>prima di tutto uno e 2</p>");
    act(() => void editor.commands.setContent("<p>due due</p>", { emitUpdate: false }));
    wait();
    expect(count()).toMatch(/\/2$/);
  });
});
