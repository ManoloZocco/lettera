import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { relativeDate } from "./date-utils";

describe("relativeDate", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 11, 26, 9, 0));
  });
  afterEach(() => vi.useRealTimers());

  const at = (...date: [number, number, number, number]) => new Date(...date).getTime() / 1000;

  it("conta i giorni del calendario, non le ventiquattro ore", () => {
    expect(relativeDate(at(2026, 11, 26, 1), "it")).toBe("Oggi");
    expect(relativeDate(at(2026, 11, 25, 23), "it")).toBe("Ieri");
    expect(relativeDate(at(2026, 11, 24, 10), "it")).toBe("2 giorni fa");
  });

  it("dopo una settimana scrive il giorno, con l'anno se è un altro", () => {
    expect(relativeDate(at(2026, 11, 19, 10), "it")).toBe("19 dic");
    expect(relativeDate(at(2025, 0, 3, 10), "en")).toBe("Jan 3, 2025");
  });
});
