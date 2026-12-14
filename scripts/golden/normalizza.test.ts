import JSZip from "jszip";
import { describe, expect, it } from "vitest";
import { normalizzaPacchetto, normalizzaXml } from "./normalizza";

describe("normalizzaXml", () => {
  it("ordina gli attributi, uno per riga, anche le dichiarazioni xmlns", () => {
    const xml = `<?xml version="1.0"?><a:r xmlns:b="B" z="1" xmlns:a="A" b:y="2"><a:t>ciao</a:t><a:br/></a:r>`;
    expect(normalizzaXml(xml)).toBe(
      ['<a:r b:y="2" xmlns:a="A" xmlns:b="B" z="1">', "<a:t>ciao</a:t>", "<a:br/>", "</a:r>", ""].join("\n"),
    );
  });

  it("toglie gli spazi fra i tag ma non il testo né gli spazi dentro il testo misto", () => {
    const xml = `<p>\n  <s> </s>\n  <s>a</s> <s>b</s>\n</p>`;
    expect(normalizzaXml(xml)).toBe(["<p>", "<s> </s>", "<s>a</s>", " ", "<s>b</s>", "</p>", ""].join("\n"));
  });

  it("scrive gli a capo e le tabulazioni del testo come riferimenti, per restare su una riga", () => {
    expect(normalizzaXml("<t>a\nb &amp; c &lt; d</t>")).toBe("<t>a&#10;b &amp; c &lt; d</t>\n");
  });

  it("sostituisce le date e solo quelle", () => {
    const xml = `<m xmlns:dc="D" xmlns:dcterms="T" xmlns:w="W"><dcterms:created>2026-12-14T10:00:00Z</dcterms:created><dc:title>2026</dc:title><w:ins w:author="x" w:date="2026-01-01"/></m>`;
    expect(normalizzaXml(xml)).toBe(
      ['<m xmlns:dc="D" xmlns:dcterms="T" xmlns:w="W">', "<dcterms:created>[data]</dcterms:created>", "<dc:title>2026</dc:title>", '<w:ins w:author="x" w:date="[data]"/>', "</m>", ""].join("\n"),
    );
  });

  it("rinomina gli identificativi casuali nell'ordine in cui compaiono, uguali fra le parti", () => {
    const ids = new Map<string, string>();
    const a = "rIdxv2fnnj8bd1mcg9ji2qkv";
    const b = "rIdjewycwi3rurdf9-vzw3qb";
    const rels = normalizzaXml(`<R><Relationship Id="rId6"/><Relationship Id="${a}"/><Relationship Id="${b}"/></R>`, ids);
    const corpo = normalizzaXml(`<d><h r:id="${b}" xmlns:r="R"/><h r:id="${a}" xmlns:r="R"/><h r:id="rId9" xmlns:r="R"/></d>`, ids);
    expect(rels).toBe(['<R>', '<Relationship Id="rId6"/>', '<Relationship Id="rId-casuale-1"/>', '<Relationship Id="rId-casuale-2"/>', '</R>', ''].join("\n"));
    expect(corpo).toBe(['<d>', '<h r:id="rId-casuale-2" xmlns:r="R"/>', '<h r:id="rId-casuale-1" xmlns:r="R"/>', '<h r:id="rId9" xmlns:r="R"/>', '</d>', ''].join("\n"));
  });

  it("rifiuta un XML mal formato invece di normalizzarlo", () => {
    expect(() => normalizzaXml("<a><b></a>")).toThrow();
  });
});

describe("normalizzaPacchetto", () => {
  it("elenca le voci nell'ordine dello zip e tiene i file binari com'erano", async () => {
    const zip = new JSZip();
    zip.file("mimetype", "application/x", { compression: "STORE" });
    zip.file("a/b.xml", "<r>\n <x/>\n</r>");
    zip.file("img.png", new Uint8Array([1, 2, 3]));
    const voci = await normalizzaPacchetto(await zip.generateAsync({ type: "uint8array" }));
    expect(voci.map((v) => v.percorso)).toEqual(["mimetype", "a/b.xml", "img.png", "_pacchetto.txt"]);
    expect(voci[1]!.contenuto).toBe("<r>\n<x/>\n</r>\n");
    expect(voci[2]!.contenuto).toEqual(new Uint8Array([1, 2, 3]));
    // JSZip registra anche la cartella `a/`
    expect(voci[3]!.contenuto).toBe("mimetype\na/\na/b.xml\nimg.png\n");
  });
});
