import { Extension } from "@tiptap/core";
import { Plugin } from "@tiptap/pm/state";

/**
 * Text copied from a web page carries the page's computed colors as inline
 * styles (Chrome writes `color: rgb(31, 31, 31)` on every span). The `Color`
 * extension turns them into explicit text colors, which then beat the color
 * Lettera picks for the theme or the card background: dark text pasted from
 * Gemini disappears on a black card or in a dark theme.
 *
 * Content copied inside Lettera (ProseMirror marks its clipboard HTML with
 * `data-pm-slice`) keeps its colors: those were chosen on purpose.
 * `<mark>` keeps its background, since a highlight is meaningful formatting.
 */
export function stripPastedColors(html: string): string {
  if (html.includes("data-pm-slice") || !/color|background/i.test(html)) return html;

  const template = document.createElement("template");
  template.innerHTML = html;

  for (const el of template.content.querySelectorAll<HTMLElement>("[style], font[color]")) {
    el.removeAttribute("color");
    el.style.removeProperty("color");
    // The shorthand also clears background-color.
    if (el.tagName !== "MARK") el.style.removeProperty("background");
    if (!el.style.length) el.removeAttribute("style");
  }

  return template.innerHTML;
}

export const PasteColorCleaner = Extension.create({
  name: "pasteColorCleaner",
  addProseMirrorPlugins() {
    // ProseMirror runs every plugin's transformPastedHTML in turn.
    return [new Plugin({ props: { transformPastedHTML: stripPastedColors } })];
  },
});
