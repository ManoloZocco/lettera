import { describe, expect, it } from "vitest";
import { findBareLatexRuns } from "./bare-latex";

function latexOf(text: string): string[] {
  return findBareLatexRuns(text).map((r) => r.latex);
}

describe("findBareLatexRuns", () => {
  it("finds a simple equation embedded after a colon", () => {
    const text =
      "Il calcolo delle emissioni (E) si basa sul prodotto tra il dato di attività e il fattore di emissione: E = AD \\times FE";
    expect(latexOf(text)).toEqual(["E = AD \\times FE"]);
  });

  it("does not swallow the following capitalized sentence", () => {
    const text =
      "il modello di decadimento di primo ordine (IPCC Waste Model): DDOC_m = DDOC_m(0) \\cdot e^{-kt} Il 2019 Refinement ha aggiornato i parametri";
    expect(latexOf(text)).toEqual(["DDOC_m = DDOC_m(0) \\cdot e^{-kt}"]);
  });

  it("finds a Delta equation bounded by colon and newline", () => {
    const text =
      "Assorbimento Forestale (Metodo Gain-Loss): \\Delta C_B = \\Delta C_G - \\Delta C_L\nDove...";
    expect(latexOf(text)).toEqual(["\\Delta C_B = \\Delta C_G - \\Delta C_L"]);
  });

  it("groups a comma-separated list of subscripted variables", () => {
    const text =
      "considera l'incremento di biomassa (G_{total}, I_v, BCEF_I, R, CF) e";
    expect(latexOf(text)).toEqual(["(G_{total}, I_v, BCEF_I, R, CF)"]);
  });

  it("finds an inline Delta variable at the end of a sentence", () => {
    const text =
      "variazioni di stock di carbonio dovute alla conversione del suolo (\\Delta C_{CONVERSION}).";
    expect(latexOf(text)[0]).toContain("\\Delta C_{CONVERSION}");
  });

  it("does not take a name with an underscore for a subscript", () => {
    for (const name of ["nome_file.txt", "file_1", "IMG_2023.jpg", "MY_CONST", "www.a.it/foo_bar"]) {
      expect(latexOf(`vedi ${name} qui`)).toEqual([]);
    }
    for (const variable of ["a_x", "DDOC_m", "CO_2e", "x_1", "x^2y"]) {
      expect(latexOf(`vedi ${variable} qui`)).toEqual([variable]);
    }
  });

  it("ignores plain prose with no math markers", () => {
    const text = "National Carbon Intensity (NCI): Basato sull'intensità carbonica (g = E/PIL).";
    expect(latexOf(text)).toEqual([]);
  });

  it("does not touch years or plain numbers", () => {
    const text = "fino all'AR6 del 2021 per un orizzonte temporale di 100 anni";
    expect(latexOf(text)).toEqual([]);
  });

  it("skips content already wrapped in $...$", () => {
    const text = "formula: $E/anno = A \\times FE$ (Dato dell'attività)";
    expect(latexOf(text)).toEqual([]);
  });

  it("finds an atomic Unicode equation from Firefox selection-copy (no spaces)", () => {
    const text =
      "Il calcolo delle emissioni (E) si basa sul prodotto tra il dato di attività e il fattore di emissione: E=AD×FE";
    expect(latexOf(text)).toEqual(["E=AD×FE"]);
  });

  it("finds a Delta/minus equation from Unicode copy without swallowing the next sentence", () => {
    const text = "Gain-Loss): ΔCB=ΔCG−ΔCL Dove ΔCG (Guadagno) considera";
    // Both the main equation and the standalone "ΔCG" back-reference are
    // legitimate bare-LaTeX fragments — neither swallows the surrounding
    // Italian prose ("Dove", "Guadagno").
    expect(latexOf(text)).toEqual(["ΔCB=ΔCG−ΔCL", "ΔCG"]);
  });

  it("finds a middle-dot equation from Unicode copy", () => {
    const text = "primo ordine (IPCC Waste Model): DDOCm=DDOCm(0)·e−kt Il 2019 Refinement";
    expect(latexOf(text)).toEqual(["DDOCm=DDOCm(0)·e−kt"]);
  });

  it("finds a subscript variable immediately followed by a colon", () => {
    const text =
      "L'evoluzione dei valori IPCC per un orizzonte temporale di 100 anni (GWP100) è essenziale per la conversione in CO2 equivalente (CO_{2}e):";
    expect(latexOf(text)).toEqual(["(CO_{2}e)"]);
  });

  it("does not treat a plain hyphen or accented Italian prose as a marker", () => {
    const text = "così è, però la società non cambia - davvero.";
    expect(latexOf(text)).toEqual([]);
  });
});
