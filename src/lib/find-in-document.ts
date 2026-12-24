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

function patternOf({ text, caseSensitive, wholeWord, regex }: FindQuery): RegExp | null {
  if (!text.trim()) return null;
  const flags = caseSensitive ? "gm" : "gim";
  try {
    if (regex) return new RegExp(text, flags);
    const escaped = text.replace(/[.*+?^${}()|[\]\\/]/g, "\\$&");
    // \b only knows the letters of English: «perché» would contain the word «perch».
    const letter = "[\\p{L}\\p{M}\\p{N}_]";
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

/** Puts a text, as it is written, in place of each result. It takes the style of what was there. */
export function replaceResults(tr: Transaction, results: FindResult[], text: string): Transaction {
  // From the end, so that the positions of the others stay good.
  for (const { from, to } of [...results].reverse()) {
    if (text) tr.insertText(text, from, to);
    else tr.delete(from, to);
  }
  return tr;
}
