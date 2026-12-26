import i18next from "i18next";
import { describe, expect, it } from "vitest";

import en from "./en.json";
import itTexts from "./it.json";

describe("one thing alone", () => {
  const texts = i18next.createInstance();
  void texts.init({
    lng: "it",
    keySeparator: false,
    resources: { it: { translation: itTexts }, en: { translation: en } },
    interpolation: { escapeValue: false },
  });

  it.each([
    ["command.resultsCount", "1 risultato", "2 risultati"],
    ["start.resultsCount", "1 file trovato", "2 file trovati"],
    ["start.timeAgo.hoursAgo", "1 ora fa", "2 ore fa"],
    ["workspaceSearch.matches", "1 risultato in 1 file", "2 risultati in 1 file"],
    ["fileMenu.deleteSomeFailed", "1 elemento non è stato spostato nel Cestino", "2 elementi non sono stati spostati nel Cestino"],
  ])("is in the singular in %s", (key, one, two) => {
    expect(texts.t(key, { count: 1, files: 1 })).toBe(one);
    expect(texts.t(key, { count: 2, files: 1 })).toBe(two);
  });
});
