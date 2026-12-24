// @vitest-environment jsdom
/**
 * I mazzi di schede scritti dall'app di oggi, per le prove di `lettera-cards`. Si rigenerano con `bun run oracolo:schede`.
 */
import { writeFileSync } from "node:fs";
import { it } from "vitest";
import { serializeCardDocument } from "@/components/card-mode/useCardDocument";
import { DEFAULT_CARD_SETTINGS as BASE, DEFAULT_MARGINS, type CardSettings, type SlideOverrides } from "@/components/card-mode/types";

const scheda = (id: string, content: string, overrides?: SlideOverrides) => ({ id, content, ...(overrides ? { overrides } : {}) });

const MAZZI = {
  semplice: { settings: BASE, slides: [scheda("1", "<p>Una scheda.</p>")] },
  completo: {
    settings: {
      ...BASE,
      aspectRatio: "4:5",
      background: { type: "gradient", color: "#1a1a1a", gradient: { from: "#000000", to: "#e8f0fe", direction: "to bottom-right" } },
      fonts: { title: "Special Elite", body: "JetBrains Mono", footer: "Inter" },
      fontSize: 22,
      fontSizeMin: 9,
      spacing: { lineHeight: "wide", paragraphGap: "compact" },
      alignment: "justify",
      pageNumber: { enabled: true, format: "current", position: "top-left" },
      header: { enabled: true, text: "Diario di bordo", font: "Special Elite" },
      footer: { enabled: true, text: "12", font: "Inter" },
      safeMargins: DEFAULT_MARGINS["4:5"],
      exportOptions: { ...BASE.exportOptions, format: "jpeg", scope: "all", zip: true, jpegQuality: 0.7, watermark: { enabled: true, text: "true", position: "center", opacity: 0.35 } },
    } satisfies CardSettings,
    slides: [
      scheda("1", "<h1>Prima</h1><p>Un <strong>testo</strong> con <em>stile</em> e «virgolette».</p>", { fontSize: 14.5, hideHeader: true }),
      scheda("2", "<ul><li><p>uno</p></li><li><p>due</p></li></ul><p style=\"text-align: center\">al centro</p>", { title: "Titolo \"suo\"", alignment: "right" }),
      scheda("3", ""),
      scheda("4", "<blockquote><p>Una citazione.</p></blockquote><p>Con un <a href=\"https://example.com\">indirizzo</a>.</p>", { bodyFont: "Inter", hideFooter: true, fontSize: 7 }),
    ],
  },
};

it("scrive i mazzi", () => {
  for (const [nome, mazzo] of Object.entries(MAZZI)) {
    writeFileSync(`crates/lettera-cards/tests/data/${nome}.md`, serializeCardDocument(mazzo));
  }
});
