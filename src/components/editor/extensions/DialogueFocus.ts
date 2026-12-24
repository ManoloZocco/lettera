import { Extension } from "@tiptap/core";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";

/**
 * Dialogue Focus extension for TipTap.
 *
 * Finds dialogue in each paragraph, by the quotation marks and dashes each
 * supported language uses for it (see the notes on the two scanners below),
 * and adds inline decorations with class `dialogue-text` to highlight it.
 *
 * When the `enabled` storage flag is true, the CSS class `.dialogue-focus`
 * on the container will dim everything except `.dialogue-text` spans.
 */

interface DialogueFocusState {
  enabled: boolean;
  decorations: DecorationSet;
}

const DIALOGUE_FOCUS_KEY = new PluginKey<DialogueFocusState>("dialogueFocus");

export type WritingLanguage = "disabled" | "it" | "en" | "fr" | "es" | "de" | "pt";

export interface DialogueFocusOptions {
  /** Live getter for the current writing language. */
  getWritingLanguage: () => WritingLanguage;
}

const REPORTING_VERBS: Record<Exclude<WritingLanguage, "disabled">, string[]> = {
  it: [
    "disse",
    "rispose",
    "chiese",
    "replicò",
    "sussurrò",
    "mormorò",
    "sospirò",
    "aggiunse",
    "continuò",
    "osservò",
    "gridò",
    "domandò",
    "esclamò",
    "proseguì",
    "raccontò",
    "chiamò",
  ],
  en: [
    "said",
    "replied",
    "asked",
    "answered",
    "whispered",
    "murmured",
    "sighed",
    "muttered",
    "told",
    "added",
    "continued",
    "noted",
    "shouted",
    "cried",
    "called",
  ],
  fr: [
    "dit",
    "répondit",
    "demanda",
    "ajouta",
    "murmura",
    "chuchota",
    "soupira",
    "cria",
    "reprit",
    "observa",
  ],
  es: [
    "dijo",
    "respondió",
    "preguntó",
    "contestó",
    "añadió",
    "susurró",
    "murmuró",
    "suspiró",
    "gritó",
    "exclamó",
    "afirmó",
  ],
  de: [
    "sagte",
    "antwortete",
    "fragte",
    "erwiderte",
    "flüsterte",
    "murmelte",
    "hauchte",
    "rief",
    "fügte",
    "meinte",
  ],
  pt: [
    "disse",
    "respondeu",
    "perguntou",
    "retrucou",
    "acrescentou",
    "sussurrou",
    "murmurou",
    "suspirou",
    "gritou",
    "exclamou",
  ],
};

const ALL_REPORTING_VERBS = Object.values(REPORTING_VERBS).flat();

type Range = { from: number; to: number };
type Language = Exclude<WritingLanguage, "disabled">;

function normalizeWritingLanguage(language: string): Language | null {
  if (!language || language === "disabled") return null;
  const base = language.toLowerCase().split("-")[0];
  if (!base) return null;
  return base in REPORTING_VERBS ? (base as Language) : null;
}

function escapeRegExp(text: string): string {
  return text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
}

function createLanguageDialoguePattern(language: Language): RegExp | null {
  const verbs = REPORTING_VERBS[language];
  if (!verbs.length) return null;

  const alternation = verbs.map(escapeRegExp).join("|");
  return new RegExp(
    `(?<![\\p{L}\\p{N}])(?:${alternation})(?![\\p{L}\\p{N}])\\s*:\\s*([\\p{L}\\p{N}][^\\n]*?[.!?…])(?=(?:\\s+[-\\u2014\\u2013]\\s+)|$)`,
    "gimu",
  );
}

/**
 * ", disse" / ", dit-il" / ", dijo": where an unmarked attribution starts.
 * Every language's verbs, not just the writing language's: the setting
 * follows the spellchecker, which is easily left on another language, and
 * these verbs are distinctive enough not to turn up as speech.
 */
const ATTRIBUTION_PATTERN = new RegExp(
  `,\\s+(?:${ALL_REPORTING_VERBS.map(escapeRegExp).join("|")})(?![\\p{L}\\p{N}])`,
  "iu",
);

function addRange(ranges: Range[], from: number, to: number) {
  if (to <= from) return;
  ranges.push({ from, to });
}

function mergeRanges(ranges: Range[]) {
  if (ranges.length <= 1) return ranges;

  const sorted = [...ranges].sort((a, b) => a.from - b.from || a.to - b.to);
  const first = sorted[0];
  if (!first) return [];
  const merged: Range[] = [{ ...first }];

  for (let i = 1; i < sorted.length; i++) {
    const current = sorted[i];
    const last = merged[merged.length - 1];
    if (!current || !last) continue;
    if (current.from <= last.to) {
      last.to = Math.max(last.to, current.to);
    } else {
      merged.push({ ...current });
    }
  }

  return merged;
}

const isWordChar = (ch: string | undefined) => ch !== undefined && /[\p{L}\p{N}]/u.test(ch);
const isSpace = (ch: string | undefined) => ch !== undefined && /\s/u.test(ch);

// ── Quotation marks ──────────────────────────────────────
//
// Italian: «…» (most publishers), “…”, "…"; ‘…’ for a quote inside dialogue.
// English: “…” with ‘…’ nested (US), the reverse in British usage.
// French:  « … » with a no-break space inside.
// Spanish/Portuguese: «…» and “…” for quotations (dialogue itself uses dashes).
// German:  „…“ (low-high), »…« (chevrons pointing inward), ‚…‘ nested;
//          Swiss German uses «…» like French.
//
// A single left-to-right scan pairs each opener with its own closer, so the
// German closing “ is never mistaken for an English opening one. ’ doubles as
// the apostrophe (don’t, dov’è): it only closes a quote when no letter follows.

/** Closers for the quotation mark at `i`, or null when it doesn't open one there. */
function quoteClosersAt(text: string, i: number, language: Language | null): string[] | null {
  const ch = text[i];
  const next = text[i + 1];
  const opensWord = next !== undefined && !isSpace(next);
  switch (ch) {
    case "«":
      return ["»"];
    case "»":
      return language === "de" ? ["«"] : null;
    case "„":
      return ["“", "”"];
    case "‚":
      return ["‘", "’"];
    case "“":
      return opensWord ? ["”"] : null;
    case "‘":
      return opensWord && language !== "de" ? ["’"] : null;
    case '"':
      return opensWord ? ['"'] : null;
    case "'":
      return opensWord && !isWordChar(text[i - 1]) ? ["'"] : null;
    default:
      return null;
  }
}

function findQuoteCloser(text: string, from: number, closers: string[]): number {
  for (let k = from; k < text.length; k++) {
    const ch = text[k]!;
    if (!closers.includes(ch)) continue;
    // An apostrophe, not a closing quote: don’t, dov’è, it's.
    if ((ch === "’" || ch === "'") && isWordChar(text[k + 1])) continue;
    return k;
  }
  return -1;
}

function findQuotedRanges(text: string, language: Language | null, ranges: Range[]) {
  let i = 0;
  while (i < text.length) {
    const closers = quoteClosersAt(text, i, language);
    if (!closers) {
      i++;
      continue;
    }
    const close = findQuoteCloser(text, i + 1, closers);
    if (close !== -1) {
      addRange(ranges, i, close + 1);
      i = close + 1;
    } else if (text[i] === "'") {
      // A lone straight quote is far more likely an apostrophe or a typo.
      i++;
    } else {
      // Unclosed: a speech running on into the next paragraph (it reopens
      // with the same mark there), or one still being typed.
      addRange(ranges, i, text.length);
      return;
    }
  }
}

// ── Dash-led dialogue ────────────────────────────────────
//
// Italian/Portuguese: — Ciao — disse Marco. — Come stai?
//   (the narrator's aside sits between two spaced dashes; some editions use
//   the en dash –, and plain-text writers type a spaced hyphen)
// Spanish: —Hola —dijo Juan—. ¿Qué tal?
//   (the dash hugs the words: the aside opens with a dash after a space and
//   closes with one right after its last word)
// French: « … » around the exchange, — at each change of speaker, and the
//   attribution often without a dash: — Oui, répondit-elle.
//
// A turn only starts where dialogue can start: at the beginning of a line,
// after a colon, or after a full stop when a capital follows. A dash anywhere
// else is a parenthetical aside in the narration, not speech.

const DASHES = "—–";

function dashTurnStart(line: string): number {
  const first = line.search(/\S/u);
  if (first === -1) return -1;
  const ch = line[first]!;
  if (DASHES.includes(ch) || (ch === "-" && isSpace(line[first + 1]))) return first;

  const afterColon = /:\s*(?:[—–]|-(?=\s))/u.exec(line);
  const afterStop = /[.!?…]\s+(?:[—–]|-(?=\s))\s*(?=[\p{Lu}¿¡«“"'‘„»])/u.exec(line);
  const candidates = [afterColon, afterStop]
    .filter((m): m is RegExpExecArray => m !== null)
    .map((m) => m.index + m[0].search(/[—–-]/u));
  return candidates.length ? Math.min(...candidates) : -1;
}

function pushTrimmed(ranges: Range[], text: string, from: number, to: number) {
  while (to > from && isSpace(text[to - 1])) to--;
  addRange(ranges, from, to);
}

function findDashRangesInLine(
  text: string,
  lineStart: number,
  lineEnd: number,
  attribution: RegExp,
  ranges: Range[],
) {
  const startInLine = dashTurnStart(text.slice(lineStart, lineEnd));
  if (startInLine === -1) return;
  const start = lineStart + startInLine;
  const hyphenMode = text[start] === "-";
  const isToggle = (k: number) =>
    hyphenMode
      ? text[k] === "-" && isSpace(text[k - 1]) && isSpace(text[k + 1])
      : DASHES.includes(text[k]!);

  const pushSpeech = (from: number, to: number) => {
    // "— Oui, répondit-elle." : the speech ends at the comma before the verb.
    const cut = attribution.exec(text.slice(from, to));
    pushTrimmed(ranges, text, from, cut ? from + cut.index + 1 : to);
  };

  let inSpeech = true;
  let segmentStart = start;
  for (let k = start + 1; k < lineEnd; k++) {
    if (!isToggle(k)) continue;
    if (inSpeech) {
      // A dash glued to the word before it is a broken-off word ("Ehm— no"),
      // not the start of the narrator's aside.
      if (!isSpace(text[k - 1])) continue;
      pushSpeech(segmentStart, k);
      inSpeech = false;
    } else {
      // The aside ends here; speech resumes at the next word, if any.
      let resume = k + 1;
      while (resume < lineEnd && !/[\p{L}\p{N}¿¡«“"'‘„»]/u.test(text[resume]!)) resume++;
      if (resume >= lineEnd) return;
      inSpeech = true;
      segmentStart = resume;
      k = resume - 1;
    }
  }
  if (inSpeech) pushSpeech(segmentStart, lineEnd);
}

/**
 * Dialogue ranges, as character offsets, in the text of one paragraph.
 * Hard line breaks are expected as "\n"; other inline nodes as one
 * placeholder character each, so offsets map straight onto the document.
 */
export function findDialogueRangesInText(text: string, writingLanguage: WritingLanguage): Range[] {
  const language = normalizeWritingLanguage(writingLanguage);
  const ranges: Range[] = [];

  findQuotedRanges(text, language, ranges);

  let lineStart = 0;
  for (const line of text.split("\n")) {
    findDashRangesInLine(text, lineStart, lineStart + line.length, ATTRIBUTION_PATTERN, ranges);
    lineStart += line.length + 1;
  }

  const verbPattern = language ? createLanguageDialoguePattern(language) : null;
  if (verbPattern) {
    let match: RegExpExecArray | null;
    while ((match = verbPattern.exec(text)) !== null) {
      const capture = match[1];
      if (!capture) continue;
      const from = match.index + match[0].length - capture.length;
      addRange(ranges, from, from + capture.length);
    }
  }

  return mergeRanges(ranges);
}

/**
 * The text of a paragraph with one character per document position, so a
 * quote spanning italic or bold text (several text nodes) is still one quote.
 */
export function textblockText(block: import("@tiptap/pm/model").Node): string {
  let text = "";
  block.forEach((child) => {
    if (child.isText) text += child.text ?? "";
    else if (child.type.name === "hardBreak") text += "\n";
    else text += "￼".repeat(child.nodeSize);
  });
  return text;
}

export function findDialogueRanges(
  doc: import("@tiptap/pm/model").Node,
  writingLanguage: WritingLanguage,
): Range[] {
  const ranges: Range[] = [];
  doc.descendants((node, pos) => {
    if (!node.isTextblock) return true;
    if (!node.type.spec.code) {
      for (const { from, to } of findDialogueRangesInText(textblockText(node), writingLanguage)) {
        ranges.push({ from: pos + 1 + from, to: pos + 1 + to });
      }
    }
    return false;
  });
  return ranges;
}

function buildDecorations(
  doc: import("@tiptap/pm/model").Node,
  enabled: boolean,
  writingLanguage: WritingLanguage,
): DecorationSet {
  if (!enabled) return DecorationSet.empty;

  const ranges = findDialogueRanges(doc, writingLanguage);
  const decorations = ranges.map(({ from, to }) =>
    Decoration.inline(from, to, { class: "dialogue-text" }),
  );

  return DecorationSet.create(doc, decorations);
}

export const DialogueFocus = Extension.create<DialogueFocusOptions>({
  name: "dialogueFocus",

  addOptions() {
    return {
      getWritingLanguage: () => "disabled" as WritingLanguage,
    };
  },

  addProseMirrorPlugins() {
    const getWritingLanguage = this.options.getWritingLanguage;

    return [
      // Whether the mode is on lives in the plugin state, set by the meta of
      // setDialogueFocusEnabled. It used to live in the extension storage, but
      // TipTap 3 hands out a copy of it: the plugin never saw it turn on, and
      // the first keystroke rebuilt the decorations as if the mode were off.
      new Plugin<DialogueFocusState>({
        key: DIALOGUE_FOCUS_KEY,
        state: {
          init(_, { doc }) {
            return { enabled: false, decorations: buildDecorations(doc, false, getWritingLanguage()) };
          },
          apply(tr, old) {
            const meta = tr.getMeta(DIALOGUE_FOCUS_KEY) as { enabled: boolean } | undefined;
            if (meta === undefined && !tr.docChanged) return old;
            const enabled = meta?.enabled ?? old.enabled;
            return { enabled, decorations: buildDecorations(tr.doc, enabled, getWritingLanguage()) };
          },
        },
        props: {
          decorations(state) {
            return DIALOGUE_FOCUS_KEY.getState(state)?.decorations;
          },
        },
      }),
    ];
  },
});

/** Helper to toggle dialogue focus from outside the editor */
export function setDialogueFocusEnabled(
  editor: import("@tiptap/core").Editor,
  enabled: boolean,
) {
  editor.view.dispatch(
    editor.state.tr.setMeta(DIALOGUE_FOCUS_KEY, { enabled }),
  );
}
