/**
 * Scrive in Rust i colori dei temi, da `globals.css` e `themes.ts`. Si lancia con `bun run modello:temi`.
 */
import { readFileSync, writeFileSync } from "node:fs";
import { it } from "vitest";
import { PRIMARY_COLORS } from "@/lib/themes";

const TEMI = ["light", "dark", "sepia", "paper", "nord", "dracula", "solarized-dark", "high-contrast-light", "high-contrast-dark"];
const SINTASSI = ["keyword", "string", "number", "builtin", "function", "variable", "meta", "comment"];
const css = readFileSync("src/styles/globals.css", "utf8");

/** Le variabili che un tema dichiara da sé, in tutti i suoi blocchi. */
function variabili(tema: string): Map<string, string> {
  const trovate = new Map<string, string>();
  for (const [, blocco] of css.matchAll(new RegExp(`(?:^|\\n)(?::root,\\n)?\\[data-theme="${tema}"\\]\\s*\\{([^}]*)\\}`, "g"))) {
    for (const [, nome, valore] of blocco!.matchAll(/^\s*--([a-z-]+):\s*([^;]+);/gm)) trovate.set(nome!, valore!.trim());
  }
  return trovate;
}

function colore(valore: string): string | null {
  if (valore === "transparent") return "Color::TRANSPARENT";
  const esa = valore.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i);
  if (esa) return `Color::new(${esa.slice(1).map((c) => parseInt(c, 16)).join(", ")}, 1.0)`;
  const rgba = valore.match(/^rgba?\((\d+), (\d+), (\d+)(?:, ([\d.]+))?\)$/);
  if (!rgba) return null;
  const [, r, g, b, a = "1"] = rgba;
  return `Color::new(${r}, ${g}, ${b}, ${Number(a) % 1 ? Number(a) : `${Number(a)}.0`})`;
}

const maiuscolo = (nome: string) => nome.split("-").map((p) => p[0]!.toUpperCase() + p.slice(1)).join("");

it("scrive palettes_generated.rs", () => {
  const nomi = [...variabili("light")].filter(([nome, v]) => nome === "ring" || colore(v)).map(([nome]) => nome);
  const righe = TEMI.map((tema) => {
    const v = variabili(tema);
    const campi = nomi.map((nome) => {
      let valore = v.get(nome);
      // I temi ad alto contrasto non colorano il codice: resta il colore del testo, più tenue nei commenti.
      if (!valore && SINTASSI.some((s) => nome === `syn-${s}`)) valore = v.get(nome === "syn-comment" ? "muted-foreground" : "foreground");
      const rimando = valore?.match(/^var\(--([a-z-]+)\)$/)?.[1];
      const scritto = colore((rimando ? v.get(rimando) : valore) ?? "");
      if (!scritto) throw new Error(`${tema}: --${nome} = ${valore}`);
      return `                ${nome.replaceAll("-", "_")}: ${scritto},`;
    });
    return `            Theme::${maiuscolo(tema)} => Palette {\n${campi.join("\n")}\n            },`;
  });
  const accenti = PRIMARY_COLORS.flatMap((a) => [
    `        (AccentColor::${maiuscolo(a.id)}, false) => (${colore(a.value)}, ${colore(a.foreground)}),`,
    `        (AccentColor::${maiuscolo(a.id)}, true) => (${colore(a.darkValue)}, ${colore(a.darkForeground)}),`,
  ]);
  writeFileSync("crates/lettera-theme/src/palettes_generated.rs", `//! The colors of the themes. Written by \`bun run modello:temi\`: do not edit.

use lettera_config::settings::AccentColor;

use crate::{Color, Theme};

/// The colors of a theme, with the names that they have in the stylesheet of the app.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
${nomi.map((n) => `    pub ${n.replaceAll("-", "_")}: Color,`).join("\n")}
}

#[rustfmt::skip]
impl Theme {
    /// The colors that the theme has without an accent.
    pub(crate) fn base_palette(self) -> Palette {
        match self {
${righe.join("\n")}
        }
    }
}

#[rustfmt::skip]
pub(crate) fn accent(accent: AccentColor, dark: bool) -> (Color, Color) {
    match (accent, dark) {
${accenti.join("\n")}
    }
}
`);
});
