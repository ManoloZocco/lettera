import { describe, expect, it } from "vitest";
import { Schema } from "@tiptap/pm/model";
import { analyzeWordFrequency, extractPlainText } from "./word-frequency";

describe("analyzeWordFrequency", () => {
  it("counts words and filters Italian stop-words", () => {
    const text = "Il gatto nero è un gatto molto bello. Il gatto dorme.";
    const result = analyzeWordFrequency(text, "it");

    expect(result.totalWords).toBeGreaterThan(0);
    expect(result.entries[0].word).toBe("gatto");
    expect(result.entries[0].count).toBe(3);

    // "il", "è", "un", "molto" should be filtered
    const words = result.entries.map((e) => e.word);
    expect(words).not.toContain("il");
    expect(words).not.toContain("è");
    expect(words).not.toContain("un");
    expect(words).not.toContain("molto");
  });

  it("counts words and filters English stop-words", () => {
    const text = "The cat is a very good cat and the dog is also a good dog.";
    const result = analyzeWordFrequency(text, "en");

    expect(result.entries[0].word).toBe("cat");
    expect(result.entries[0].count).toBe(2);

    const words = result.entries.map((e) => e.word);
    expect(words).not.toContain("the");
    expect(words).not.toContain("is");
    expect(words).not.toContain("and");
  });

  it("returns empty entries for empty text", () => {
    const result = analyzeWordFrequency("", "it");
    expect(result.entries).toHaveLength(0);
    expect(result.totalWords).toBe(0);
  });

  it("handles typographic quotes in text", () => {
    const text = "«Ciao» disse il gatto. —Ciao— disse il gatto.";
    const result = analyzeWordFrequency(text, "it");

    const words = result.entries.map((e) => e.word);
    expect(words).toContain("ciao");
    expect(words).toContain("disse");
    expect(words).toContain("gatto");
  });

  it("la punteggiatura separa le parole, apostrofi compresi", () => {
    const result = analyzeWordFrequency("C'era l'acqua dell'oceano, nord-est: caffe\u0300 fred\u00addo, 12.345 (Don't)", "it");

    expect(result.entries.map((e) => e.word)).toEqual(["acqua", "oceano", "nord", "est", "caffe\u0300", "freddo", "12.345"]);
    expect(result.totalWords).toBe(10);
  });

  it("due capoversi e un a capo non fanno una parola sola", () => {
    const schema = new Schema({
      nodes: {
        doc: { content: "paragraph+" },
        paragraph: { content: "(text | hardBreak)*" },
        text: {},
        hardBreak: { inline: true },
      },
    });
    const paragraph = (...content: object[]) => ({ type: "paragraph", content });
    const text = (value: string) => ({ type: "text", text: value });
    const doc = schema.nodeFromJSON({
      type: "doc",
      content: [paragraph(text("lunedì")), paragraph(text("tram"), { type: "hardBreak" }, text("sette"))],
    });

    expect(analyzeWordFrequency(extractPlainText({ state: { doc } })).entries.map((e) => e.word)).toEqual(["lunedì", "tram", "sette"]);
  });

  it("computes correct percentages", () => {
    const text = "alfa beta alfa gamma alfa";
    const result = analyzeWordFrequency(text, "it");

    expect(result.entries[0].word).toBe("alfa");
    expect(result.entries[0].count).toBe(3);
    expect(result.entries[0].percent).toBeCloseTo(60, 0);
  });
});
