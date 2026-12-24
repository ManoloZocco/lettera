/** Sentinel value for unsaved new documents */
export const NEW_FILE = "__new__";

/** The title of a new document that has no name yet. */
export const UNTITLED = "Untitled";

/** What a tab is called: a document that was never saved may still have a name, that of the file it was imported from. */
export function tabLabel(tab: { path: string; title: string }, untitled: string): string {
  return !tab.title || (tab.path === NEW_FILE && tab.title === UNTITLED) ? untitled : tab.title;
}

export function getFileName(path: string): string {
  return path.split(/[/\\]/).pop() ?? "Untitled";
}

export function getFolderPath(path: string): string {
  return path.replace(/[/\\][^/\\]+$/, "");
}

/** `.gitignore` is all name: it has no extension. */
export function stripExtension(name: string): string {
  return name.replace(/(.)\.[^.]+$/, "$1");
}

/** A name the user wrote, for a file that stays in its folder: «Cap. 1/2» is not a file «2» in the folder «Cap. 1». */
export function nameInFolder(name: string): string {
  return name.trim().replace(/[/\\]/g, "-");
}

/**
 * The path of a file after the user wrote `name` as its title. The extension
 * stays, and is not needed in the name: in «Capitolo 1.2» the dot is not one.
 */
export function renamedPath(path: string, name: string): string {
  const fileName = getFileName(path);
  const extension = fileName.slice(stripExtension(fileName).length);
  const clean = nameInFolder(name);
  const hasIt = extension !== "" && clean.toLowerCase().endsWith(extension.toLowerCase());
  return joinPath(getFolderPath(path), hasIt ? clean : clean + extension);
}

export function getExtension(path: string): string {
  const name = path.split(/[/\\]/).pop() ?? "";
  const dot = name.lastIndexOf(".");
  return dot > 0 ? name.slice(dot + 1).toLowerCase() : "";
}

export function getPathSeparator(path: string): string {
  return path.includes("/") ? "/" : "\\";
}

export function joinPath(base: string, ...segments: string[]): string {
  const sep = getPathSeparator(base);
  return [base, ...segments].join(sep);
}
