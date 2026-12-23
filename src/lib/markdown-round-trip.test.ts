import { describe, expect, it } from "vitest";
import { composeMarkdownFile, extractFrontmatter, htmlToMarkdown, isMarkdownContent, markdownToHtml } from "./markdown";

const roundTrip = (html: string) => markdownToHtml(htmlToMarkdown(html)).trim();

describe("quello che si scrive si ritrova riaprendo il file", () => {
  it.each(["Caro &lt;nome&gt;,", "&lt;!-- a --&gt;", "&lt;/p&gt;", "&amp;copy; 2026", "1) a", "+", "#", "http://a.it/x_y_z"])(
    "il testo %s resta testo",
    (text) => {
      const div = document.createElement("div");
      div.innerHTML = roundTrip(`<p>${text}</p>`);
      const typed = document.createElement("div");
      typed.innerHTML = text;
      expect(div.querySelector("p")?.textContent).toBe(typed.textContent);
    },
  );

  it.each([
    "<strong>Nota:</strong>testo",
    "disse<em>«ciao»</em>",
    "<strong>a<em>b</em></strong><em>c</em>",
    "<sup>a b</sup>c",
    "<sub>a~b</sub>c",
    "<mark>a=b</mark>c",
    "<del>a~~b</del>c",
  ])("il formato di %s non lascia segni nel testo", (inline) => {
    expect(roundTrip(`<p>${inline}</p>`)).toBe(`<p>${inline}</p>`);
  });

  it("i segni semplici restano quelli di prima", () => {
    expect(htmlToMarkdown("<p><strong>a</strong> e <em>b</em>, x<sup>2</sup></p>")).toBe("**a** e *b*, x^2^");
  });

  it.each([
    "http://a.it/_next/a", "http://a.it/x__y", "http://a.it/x_(y)_z", "http://a.it/*a*/b", "mario_rossi@example.it", "(vedi mario_rossi@a.it).",
  ])("l'indirizzo %s non prende barre rovesciate", (address) => {
    const div = document.createElement("div");
    div.innerHTML = roundTrip(`<p>${address}</p>`);
    expect(div.textContent).toBe(address);
    expect(div.querySelector("a")?.getAttribute("href")).toContain(address.replace(/^\(vedi |\)\.$/g, ""));
  });

  it("nel testo di un link gli indirizzi tengono i loro segni", () => {
    const link = '<a href="http://a.it/*a*/_b_">http://a.it/*a*/_b_</a>';
    expect(roundTrip(`<p>${link}</p>`)).toBe(`<p>${link}</p>`);
  });

  it.each(["<del>x y</del><sub>a</sub>", "<sub>b</sub>~", "~<del>a</del>", 'Guarda!<a href="u">x</a>'])("%s resta com'è", (inline) => {
    expect(roundTrip(`<p>${inline}</p>`)).toBe(`<p>${inline}</p>`);
  });

  it.each(["_a_ b", "==a== $x$ {{k}} ~b~ ^c^", "<b>", "&copy; x"])("la descrizione e il titolo %s restano testo", (text) => {
    const img = document.createElement("img");
    img.setAttribute("src", "a&copy;.png");
    img.alt = img.title = text;
    const div = document.createElement("div");
    div.innerHTML = roundTrip(img.outerHTML);
    expect(div.querySelector("img")?.alt).toBe(text);
    expect(div.querySelector("img")?.title).toBe(text);
    expect(div.querySelector("img")?.getAttribute("src")).toBe("a&copy;.png");
  });

  it("un titolo resta un titolo solo, con il suo cancelletto finale", () => {
    expect(roundTrip("<h2>a<br>b</h2>")).toBe("<h2>a<br>b</h2>");
    expect(roundTrip("<h2>a #</h2>")).toBe("<h2>a #</h2>");
  });

  it("un'immagine tiene descrizione, titolo, didascalia e percorso", () => {
    const md = htmlToMarkdown('<img src="a b(1.png" alt="x]y" title="d&quot;e" data-caption="a > &amp;amp; b">');
    expect(md).toBe('![x\\]y](<a b(1.png> "d\\"e")<!-- img:{"caption":"a \\u003e &amp; b"} -->');
    const div = document.createElement("div");
    div.innerHTML = markdownToHtml(md);
    const img = div.querySelector("img");
    expect(img?.alt).toBe("x]y");
    expect(img?.title).toBe('d"e');
    expect(img?.dataset.caption).toBe("a > &amp; b");
  });

  it("riaprire non aggiunge righe vuote sopra le immagini né in fondo al codice", () => {
    expect(markdownToHtml("![x](a.png)")).not.toContain("<p>");
    expect(markdownToHtml("testo ![x](a.png)")).toContain("<p>");
    expect(markdownToHtml("```js\na\n```")).toBe('<pre><code class="language-js">a</code></pre>\n');
  });

  it("le righe di una cella restano separate", () => {
    expect(htmlToMarkdown("<table><tr><th>H</th></tr><tr><td><p>a</p><p>b</p></td></tr></table>")).toContain("| a<br>b |");
  });

  it("un documento fra due linee non diventa la sua intestazione", () => {
    const file = composeMarkdownFile("", "<hr><p>a: b</p><hr>");
    expect(extractFrontmatter(file).frontmatter).toBe("");
  });
});

describe("isMarkdownContent", () => {
  it.each(["<u>a</u> b\n\n# T", "<strong>(a)</strong>b", "<!-- nota -->\n# T", "<https://a.it>", "<br>a", "# T"])("%s è Markdown", (text) => {
    expect(isMarkdownContent(text)).toBe(true);
  });
  it.each(["<p>a</p>", "<h1>a</h1>", '<div data-type="callout">', "<!DOCTYPE html>", "<hr>", "  <ul><li>a</li></ul>"])("%s è HTML", (text) => {
    expect(isMarkdownContent(text)).toBe(false);
  });
});
