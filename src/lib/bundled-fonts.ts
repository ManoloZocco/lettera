// The fonts that come with the app, for a page drawn outside of it (the
// manuscript PDF, printed by Chrome from a file): there they are not
// installed, and the page would fall back to Georgia.

/** Where the app keeps its own fonts (public/fonts). */
const OWN_FONT = /url\(["']?([^"')]*\/fonts\/[^"')]+)["']?\)/;

async function dataUrl(address: string): Promise<string> {
  const response = await fetch(address);
  if (!response.ok) throw new Error(`${address}: ${response.status}`);
  const blob = await response.blob();
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(reader.result as string);
    reader.onerror = () => reject(reader.error);
    reader.readAsDataURL(blob);
  });
}

async function readFonts(): Promise<string> {
  const rules = [...document.styleSheets].flatMap((sheet) => {
    try {
      return [...sheet.cssRules].filter((rule) => rule.cssText.startsWith("@font-face"));
    } catch {
      // The rules of a stylesheet from elsewhere cannot be read.
      return [];
    }
  });
  const faces = await Promise.all(
    rules.map(async ({ cssText }) => {
      const address = OWN_FONT.exec(cssText)?.[1];
      if (!address) return "";
      try {
        const font = await dataUrl(address);
        return cssText.replace(OWN_FONT, () => `url("${font}")`);
      } catch (err) {
        console.warn("Could not read a font of the app:", err);
        return "";
      }
    }),
  );
  return faces.filter(Boolean).join("\n");
}

let fonts: Promise<string> | undefined;

/** The `@font-face` rules of the app's fonts, with the fonts inside them. */
export function bundledFontsCss(): Promise<string> {
  fonts ??= readFonts();
  return fonts;
}
