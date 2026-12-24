/**
 * Thesaurus: finding the word to look up, asking the Rust side for its
 * synonyms (src-tauri/src/commands/thesaurus) and putting one in its place.
 *
 * Everything happens on the machine: the data ships with the app and the
 * lookup is a Tauri command, so no text ever leaves it.
 */

import { invoke } from "@tauri-apps/api/core";
import type { Editor } from "@tiptap/core";
import { closeHistory } from "@tiptap/pm/history";
import type { EditorState } from "@tiptap/pm/state";
import { TextSelection } from "@tiptap/pm/state";
import type { SpellcheckLanguage } from "@/stores/app-store";

export type ThesaurusLanguage = "it" | "en";
export const THESAURUS_LANGUAGES: readonly ThesaurusLanguage[] = ["it", "en"];

/** How a synonym relates to the form of the word it replaces (see mod.rs). */
export type SynonymForm = "unchanged" | "adapted" | "base";

export interface SynonymItem {
  /** The synonym as the dictionary lists it. */
  word: string;
  /** What choosing it inserts, before capitals are restored. */
  insert: string;
  form: SynonymForm;
  /** A broader term rather than a synonym. */
  broader: boolean;
  /** A noun of the other gender: articles and adjectives may need changing. */
  genderDiffers: boolean;
}

export interface SynonymGroup {
  /** n noun, v verb, a adjective, r adverb, o other, - unknown. */
  pos: string;
  labels: string[];
  items: SynonymItem[];
}

export interface SynonymEntry {
  lemma: string;
  groups: SynonymGroup[];
}

export interface ThesaurusResult {
  lang: ThesaurusLanguage;
  entries: SynonymEntry[];
}

/** The text a synonym would replace. */
export interface ThesaurusTarget {
  from: number;
  to: number;
  text: string;
  /** The word right before it in the same block, used to tell "il calcio" from "io calcio". */
  before: string | null;
}

const MAX_WORDS = 4;
const MAX_CHARS = 64;
const WORD = /[\p{L}\p{M}]+(?:[-'’][\p{L}\p{M}]+)*/gu;
const HAS_LETTER = /\p{L}/u;
/** Up to six letters then an apostrophe: an elided article or preposition ("l'", "dell'", "quest'"). */
const ELIDED_PREFIX = /^[\p{L}]{1,6}['’]/u;

/**
 * The thesaurus language for a document: the language the spell checker
 * detected or was set to, else the interface language. `null` when that
 * language has no thesaurus.
 */
export function thesaurusLanguageFor(
  spellcheckLanguage: SpellcheckLanguage,
  uiLanguage: string,
): ThesaurusLanguage | null {
  const lang = spellcheckLanguage === "disabled" ? uiLanguage.slice(0, 2) : spellcheckLanguage;
  return (THESAURUS_LANGUAGES as readonly string[]).includes(lang) ? (lang as ThesaurusLanguage) : null;
}

/**
 * The selected text, or the word around the cursor. `null` when there is
 * nothing a thesaurus can look up: a selection across blocks or longer than
 * a short phrase, code, an empty spot.
 */
export function getThesaurusTarget(state: EditorState, lang: ThesaurusLanguage | null): ThesaurusTarget | null {
  const { selection, doc } = state;
  const { $from, $to } = selection;
  const parent = $from.parent;
  if (!parent.isTextblock || parent.type.spec.code || !$from.sameParent($to)) return null;
  if ($from.marks().some((m) => m.type.spec.code)) return null;

  const blockStart = $from.start();
  // One character per inline leaf, so offsets in this string are positions.
  const blockText = parent.textBetween(0, parent.content.size, undefined, "￼");

  let start: number;
  let end: number;
  if (!selection.empty) {
    start = $from.parentOffset;
    end = $to.parentOffset;
    // Spaces and punctuation at either end are not part of the word.
    while (start < end && !/[\p{L}\p{M}]/u.test(blockText[start]!)) start++;
    while (end > start && !/[\p{L}\p{M}]/u.test(blockText[end - 1]!)) end--;
  } else {
    const offset = $from.parentOffset;
    const match = [...blockText.matchAll(WORD)].find(
      (m) => m.index <= offset && offset <= m.index + m[0].length,
    );
    if (!match) return null;
    start = match.index;
    end = start + match[0].length;
  }

  let text = blockText.slice(start, end);
  // "l'amico": the word is "amico", and "l'" stays where it is.
  if (lang === "it") {
    const elided = ELIDED_PREFIX.exec(text);
    if (elided && elided[0].length < text.length && !text.includes(" ")) {
      start += elided[0].length;
      text = text.slice(elided[0].length);
    }
  }
  if (!text || !HAS_LETTER.test(text) || text.includes("￼")) return null;
  if (text.length > MAX_CHARS || text.split(/\s+/).length > MAX_WORDS) return null;

  const from = blockStart + start;
  const to = blockStart + end;
  // An inline node with content of its own would shift the offsets: only go
  // on when they still point at the text.
  if (doc.textBetween(from, to, " ") !== text) return null;

  return { from, to, text, before: wordBefore(blockText, start) };
}

/** The word that ends just before `index`, separated from it by spaces only. */
function wordBefore(blockText: string, index: number): string | null {
  const head = blockText.slice(0, index);
  const elided = /(?<!\p{L})(\p{L}{1,6}['’])$/u.exec(head);
  if (elided) return elided[1]!;
  const match = /([\p{L}\p{M}]+(?:['’][\p{L}\p{M}]+)*)\s+$/u.exec(head);
  return match ? match[1]! : null;
}

/** Gives `replacement` the capitals of `original`: "Bello" → "Carino", "BELLO" → "CARINO". */
export function matchCase(original: string, replacement: string, lang: ThesaurusLanguage): string {
  const letters = original.replace(/[^\p{L}]/gu, "");
  if (letters.length > 1 && letters === letters.toLocaleUpperCase(lang) && letters !== letters.toLocaleLowerCase(lang)) {
    return replacement.toLocaleUpperCase(lang);
  }
  const first = letters[0];
  if (first && first !== first.toLocaleLowerCase(lang)) {
    return replacement.charAt(0).toLocaleUpperCase(lang) + replacement.slice(1);
  }
  return replacement;
}

/**
 * Replaces the target with `replacement` as one undo step, keeping the marks
 * the word had (bold, italic, a link) and putting the cursor after it.
 * Returns false when the text changed meanwhile and no longer matches.
 */
export function replaceTarget(editor: Editor, target: ThesaurusTarget, replacement: string): boolean {
  const { state, view } = editor;
  if (target.to > state.doc.content.size || state.doc.textBetween(target.from, target.to, " ") !== target.text) {
    return false;
  }
  // closeHistory keeps the replacement apart from what was typed before it…
  const tr = closeHistory(state.tr.insertText(replacement, target.from, target.to));
  tr.setSelection(TextSelection.create(tr.doc, target.from + replacement.length));
  tr.scrollIntoView();
  view.dispatch(tr);
  // …and this empty one keeps what is typed next from joining it.
  view.dispatch(closeHistory(view.state.tr));
  return true;
}

export function lookupSynonyms(
  word: string,
  lang: ThesaurusLanguage,
  before: string | null,
  adapt: boolean,
): Promise<ThesaurusResult> {
  return invoke<ThesaurusResult>("thesaurus_lookup", {
    word: word.normalize("NFC"),
    lang,
    before: before?.normalize("NFC") ?? null,
    adapt,
  });
}
