/**
 * Links each footnote number of an exported page to its note, and the note back to
 * its first citation. `scope` tells apart the chapters of a manuscript, which all
 * number their notes from 1.
 *
 * The editor gives a citation and its note the same `id`, that no page can have twice.
 */
export function linkFootnotes(html: string, scope = ""): string {
  if (!html.includes("data-footnote-")) return html;
  // An inert document: in the app's own, the images would start loading.
  const page = document.implementation.createHTMLDocument().body;
  page.innerHTML = html;

  const notes = new Map<string, { note: string; back: string; cited: number }>();
  page.querySelectorAll("div[data-footnote-content]").forEach((el, i) => {
    const names = { note: `note-${scope}${i + 1}`, back: `cite-${scope}${i + 1}`, cited: 0 };
    el.id = names.note;
    const label = el.getAttribute("data-footnote-id") ?? "";
    if (!notes.has(label)) notes.set(label, names);
  });
  page.querySelectorAll("sup[data-footnote-ref]").forEach((el) => {
    el.removeAttribute("id");
    const names = notes.get(el.getAttribute("data-footnote-id") ?? "");
    if (!names) return;
    names.cited += 1;
    el.id = names.cited === 1 ? names.back : `${names.back}-${names.cited}`;
    wrap(el, names.note, "doc-noteref");
  });
  for (const { note, back, cited } of notes.values()) {
    const number = cited > 0 && page.querySelector(`#${note} > .lettera-footnote-back`);
    if (number) wrap(number, back, "doc-backlink");
  }
  return page.innerHTML;
}

function wrap(el: Element, target: string, role: string): void {
  const link = el.ownerDocument.createElement("a");
  link.setAttribute("href", `#${target}`);
  link.setAttribute("role", role);
  link.append(...el.childNodes);
  el.append(link);
}
