import { act } from "react";
import type { Editor } from "@tiptap/core";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { CardSlide } from "./CardSlide";
import { DEFAULT_CARD_SETTINGS } from "./types";

vi.mock("@/components/editor/BubbleToolbar", () => ({ BubbleToolbar: () => null }));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

describe("il testo di una card cambiato altrove", () => {
  let root: Root;
  let page: HTMLElement;
  let content: string;
  const changed = vi.fn((_: string, html: string) => void (content = html));

  const show = (html: string) => {
    content = html;
    return act(async () =>
      root.render(
        <CardSlide
          slide={{ id: "s1", content: html }}
          settings={DEFAULT_CARD_SETTINGS}
          index={0}
          totalSlides={1}
          onContentChange={changed}
          onFocus={() => {}}
          onBlur={() => {}}
        />,
      ),
    );
  };
  const editor = () => (page.querySelector(".tiptap") as unknown as { editor: Editor }).editor;

  beforeEach(async () => {
    page = document.body.appendChild(document.createElement("div"));
    root = createRoot(page);
    changed.mockClear();
    await show("<p>uno</p><p>due</p>");
  });
  afterEach(() => {
    act(() => root.unmount());
    page.remove();
  });

  it("si vede, senza passare per una modifica di questa", async () => {
    await show("<p>uno</p><p>due e mezzo</p>");
    expect(editor().getHTML()).toBe("<p>uno</p><p>due e mezzo</p>");
    expect(changed).not.toHaveBeenCalled();
  });

  it("lascia il cursore, e annullare toglie solo quello scritto qui", async () => {
    act(() => void editor().commands.insertContentAt(1, "qui "));
    await show(content);
    act(() => void editor().commands.setTextSelection(3));
    await show("<p>qui uno</p><p>due di là</p>");
    expect(editor().state.selection.from).toBe(3);
    act(() => void editor().commands.undo());
    expect(editor().getHTML()).toBe("<p>uno</p><p>due di là</p>");
  });

  it.each([
    ["<p>uno</p><p>due</p><p>due</p>"],
    ["<p>uno</p>"],
    ["<p>uunoo</p><p>due</p>"],
    ["<h1>uno</h1><ul><li><p>due</p></li></ul>"],
    ["<p></p>"],
    ["<p>uno </p><p>due</p>"],
  ])("diventa quello che deve: %s", async (html) => {
    await show(html);
    const expected = editor().getHTML();
    act(() => void editor().commands.setContent(html, { parseOptions: { preserveWhitespace: true } }));
    expect(expected).toBe(editor().getHTML());
  });
});
