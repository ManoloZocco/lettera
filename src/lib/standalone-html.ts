/** What an HTML page needs to be read outside the app: its pictures inside it, and its language. */
import { useAppStore } from "@/stores/app-store";
import { fromLocalFileUrl } from "@/lib/local-file-url";
import { readImageBase64 } from "@/lib/tauri";

/** Puts in the page the pictures whose address only the app can open. One that cannot be read keeps its relative path. */
export async function embedLocalImages(html: string): Promise<string> {
  // An inert document: in the app's own, the images would start loading.
  const page = document.implementation.createHTMLDocument().body;
  page.innerHTML = html;
  const read = new Map<string, Promise<string | null>>();
  await Promise.all(
    Array.from(page.querySelectorAll("img"), async (img) => {
      const path = fromLocalFileUrl(img.getAttribute("src") ?? "");
      if (!path) return;
      if (!read.has(path)) read.set(path, readImageBase64(path).catch(() => null));
      const src = (await read.get(path)) ?? img.getAttribute("data-relative-src");
      if (src) img.setAttribute("src", src);
    }),
  );
  return page.innerHTML;
}

/** The language of what the user writes: that of the spelling, or of the app if the spelling is off. */
export function writingLanguage(): string {
  const { spellcheckLanguage, language } = useAppStore.getState().settings;
  return spellcheckLanguage === "disabled" ? language : spellcheckLanguage;
}
