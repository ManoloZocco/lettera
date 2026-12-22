import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { detectWritingLanguage, isManualLanguageOverrideActive, markManualLanguageOverride } from "./language-detect";

const TEXTS = {
  it: "Il vecchio pescatore guardava il mare ogni mattina, prima che il paese si svegliasse, e contava le barche che tornavano verso il porto.",
  en: "The old fisherman looked at the sea every morning, before the village woke up, and counted the boats that were coming back to the harbour.",
  fr: "Le vieux pêcheur regardait la mer chaque matin, avant que le village ne se réveille, et comptait les bateaux qui revenaient vers le port.",
  es: "El viejo pescador miraba el mar todas las mañanas, antes de que el pueblo se despertara, y contaba los barcos que volvían hacia el puerto.",
  de: "Der alte Fischer schaute jeden Morgen auf das Meer, bevor das Dorf erwachte, und zählte die Boote, die in den Hafen zurückkehrten.",
  pt: "O velho pescador olhava para o mar todas as manhãs, antes de a aldeia acordar, e contava os barcos que voltavam para o porto.",
};

describe("detectWritingLanguage", () => {
  it.each(Object.entries(TEXTS))("recognises a sentence in %s", async (code, text) => {
    expect(await detectWritingLanguage(text)).toBe(code);
  });

  it("says nothing of a text under 100 characters, spaces around it apart", async () => {
    expect(await detectWritingLanguage(TEXTS.it.slice(0, 99))).toBeNull();
    expect(await detectWritingLanguage(TEXTS.it.slice(0, 99).padEnd(300))).toBeNull();
    expect(await detectWritingLanguage(TEXTS.it.slice(0, 100))).toBe("it");
  });

  it("reads only the first 600 characters", async () => {
    const start = `${TEXTS.it} `.repeat(5).slice(0, 600);
    expect(await detectWritingLanguage(start + `${TEXTS.de} `.repeat(50))).toBe("it");
  });
});

describe("the language picked by hand", () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => vi.useRealTimers());

  it("is left alone for 30 minutes", () => {
    markManualLanguageOverride();
    vi.advanceTimersByTime(30 * 60 * 1000 - 1);
    expect(isManualLanguageOverrideActive()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(isManualLanguageOverrideActive()).toBe(false);
  });
});
