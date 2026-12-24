import type { Node as PMNode } from "@tiptap/pm/model";
import type { Transaction } from "@tiptap/pm/state";

export interface FindQuery {
  text: string;
  caseSensitive: boolean;
  wholeWord: boolean;
  regex: boolean;
}

export interface FindResult {
  from: number;
  to: number;
}

/** Stands for what is not text: one for each position, so that an offset in the text is one in the block. */
const OBJECT = "\uFFFC";

/** The text of a block, with as many characters as its content has positions. */
function blockText(block: PMNode): string {
  let text = "";
  block.forEach((node) => {
    if (node.isText) text += node.text;
    else if (node.type.name === "hardBreak") text += "\n";
    else if (node.isLeaf) text += OBJECT;
    else text += OBJECT + blockText(node) + OBJECT;
  });
  return text;
}

const LETTERS = "\\p{L}\\p{M}\\p{N}_";

/** \w and \b only know the letters of English: here they know all of them. */
function withAllLetters(source: string): string {
  const letter = `[${LETTERS}]`;
  let inClass = false;
  return source.replace(/\\[\s\S]|[[\]]/g, (token) => {
    if (token === "[" || token === "]") inClass = token === "[";
    if (token === "\\w") return inClass ? LETTERS : letter;
    if (inClass) return token;
    if (token === "\\W") return `[^${LETTERS}]`;
    if (token === "\\b") return `(?:(?<=${letter})(?!${letter})|(?<!${letter})(?=${letter}))`;
    if (token === "\\B") return `(?:(?<=${letter})(?=${letter})|(?<!${letter})(?!${letter}))`;
    return token;
  });
}

function patternOf({ text, caseSensitive, wholeWord, regex }: FindQuery): RegExp | null {
  if (!text.trim()) return null;
  const flags = caseSensitive ? "gm" : "gim";
  try {
    if (regex) {
      try {
        return new RegExp(withAllLetters(text), `${flags}u`);
      } catch {
        return new RegExp(text, flags); // Without `u` more is allowed, such as «\-».
      }
    }
    const escaped = text.replace(/[.*+?^${}()|[\]\\/]/g, "\\$&");
    // Not \b: «perché» would contain the word «perch».
    const letter = `[${LETTERS}]`;
    return new RegExp(wholeWord ? `(?<!${letter})${escaped}(?!${letter})` : escaped, `${flags}u`);
  } catch {
    return null; // An expression that is not finished yet.
  }
}

/** Where a document contains a text. A result never goes from a paragraph to the next one. */
export function findInDocument(doc: PMNode, query: FindQuery): FindResult[] {
  const pattern = patternOf(query);
  const found: FindResult[] = [];
  if (!pattern) return found;
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    // matchAll goes on after an empty match, where exec would find the same one for ever.
    for (const match of blockText(node).matchAll(pattern)) {
      if (match[0]) found.push({ from: pos + 1 + match.index, to: pos + 1 + match.index + match[0].length });
    }
    return false;
  });
  return found;
}

/** How many characters two texts have in common, from the start. */
function sameStart(a: string, b: string): number {
  let same = 0;
  while (same < Math.min(a.length, b.length) && a[same] === b[same]) same++;
  return same;
}

const reversed = (text: string) => [...text].reverse().join("");

/** Without the signs that the format has only in the file, and the ellipsis of a cut. */
const withoutSigns = (text: string) => text.replace(/[*_~`=[\]\\…]/g, "");

/**
 * Of the places where a document contains a text, the one with nearest the text `before` and `after`: a result
 * of the search in the folder, where the file also has the signs of the format, brought to the document. Of
 * those that are as good, the one after `skip` others.
 */
export function findNear(
  doc: PMNode,
  query: FindQuery,
  before: string,
  after: string,
  skip = 0,
): FindResult | undefined {
  const near = { before: reversed(withoutSigns(before)), after: withoutSigns(after) };
  let best = -1;
  let places: FindResult[] = [];
  for (const place of findInDocument(doc, query)) {
    const at = doc.resolve(place.from);
    const left = withoutSigns(doc.textBetween(at.start(), place.from));
    const right = withoutSigns(doc.textBetween(place.to, Math.max(at.end(), place.to)));
    const score = sameStart(reversed(left), near.before) + sameStart(right, near.after);
    if (score > best) [best, places] = [score, []];
    if (score === best) places.push(place);
  }
  return places[skip] ?? places[places.length - 1];
}

/** Puts a text, as it is written, in place of each result. It takes the style of what was there. */
export function replaceResults(tr: Transaction, results: FindResult[], text: string): Transaction {
  // From the end, so that the positions of the others stay good.
  for (const { from, to } of [...results].reverse()) {
    if (text) tr.insertText(text, from, to);
    else tr.delete(from, to);
  }
  return tr;
}
