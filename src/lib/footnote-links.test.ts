import { describe, expect, it } from "vitest";
import { linkFootnotes } from "./footnote-links";
import { markdownToHtml } from "./markdown";

const page = (html: string) => {
  const body = document.implementation.createHTMLDocument().body;
  body.innerHTML = html;
  return body;
};
const ids = (body: HTMLElement) => [...body.querySelectorAll("[id]")].map((el) => el.id);
const goes = (body: HTMLElement, link: Element | null) => body.querySelector(link!.getAttribute("href")!);

describe("linkFootnotes", () => {
  it("leads from each number to its note, and back to the first citation", () => {
    const body = page(linkFootnotes(markdownToHtml("Uno[^b] due[^a] tre[^b].\n\n[^a]: Nota a\n\n[^b]: Nota b\n")));
    const [first, second, again] = body.querySelectorAll("sup > a");
    expect(goes(body, first!)!.textContent).toContain("Nota b");
    expect(goes(body, second!)!.textContent).toContain("Nota a");
    expect(goes(body, again!)).toBe(goes(body, first!));
    expect(goes(body, goes(body, first!)!.querySelector("a"))).toBe(first!.parentElement);
    expect(new Set(ids(body)).size).toBe(5);
  });

  it("does not give two elements the same id, as the editor does", () => {
    const html =
      '<p>a<sup id="fn-1" data-footnote-ref="" data-footnote-id="fn-1">1</sup></p><div id="fn-1" data-footnote-content="" data-footnote-id="fn-1"><span class="lettera-footnote-back">1. </span><span class="lettera-footnote-text">Nota</span></div>';
    expect(ids(page(linkFootnotes(html)))).toEqual(["cite-1", "note-1"]);
  });

  it("leaves without a link a number that has no note, and a note that nobody cites", () => {
    const body = page(linkFootnotes('<p>a<sup id="x" data-footnote-ref="" data-footnote-id="x">1</sup></p>' + markdownToHtml("[^a]: Sola\n")));
    expect(body.querySelector("a")).toBeNull();
    expect(ids(body)).toEqual(["note-1"]);
  });

  it("does not touch a page without notes", () => {
    const html = "<p>uno<br/>due</p>";
    expect(linkFootnotes(html)).toBe(html);
  });
});
