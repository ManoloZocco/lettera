import { Extension } from "@tiptap/core";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import type { Node as PMNode } from "@tiptap/pm/model";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { textblockText } from "./DialogueFocus";

/**
 * Focus scope extension.
 *
 * When the host app enables focus mode with `sentence` or `line` granularity,
 * this extension paints an inline `.focus-sentence-active` / `.focus-line-active`
 * decoration over the range around the caret. CSS in `globals.css` dims the
 * rest of the active block and keeps the decorated range bright.
 *
 * The `paragraph` scope is handled purely via CSS (the Focus extension adds
 * `.has-focus` on the active block) and is ignored here. The extension also
 * ignores `"off"`, returning an empty decoration set.
 */

export type FocusScopeValue = "sentence" | "paragraph" | "line" | "off";

export interface FocusScopeOptions {
  /**
   * Live getter for the current scope. Read on every transaction so toggling
   * at runtime (via a dummy dispatch from the host) just works.
   */
  getScope: () => FocusScopeValue;
}

const FocusScopeKey = new PluginKey<DecorationSet>("focus-scope");

// Sentence terminator: one or more of .!?… optionally followed by closing
// quotes/brackets, then whitespace or end-of-block.
const SENTENCE_BOUNDARY = /[.!?\u2026]+["'\u201D\u2019)\]]*(\s+|$)/g;

function resolveTextblock(doc: PMNode, pos: number) {
  const $pos = doc.resolve(pos);
  for (let depth = $pos.depth; depth >= 0; depth--) {
    if ($pos.node(depth).isTextblock) {
      return {
        block: $pos.node(depth),
        start: $pos.start(depth),
        caret: pos - $pos.start(depth),
      };
    }
  }
  return null;
}

export function computeSentenceRange(
  block: PMNode,
  blockStart: number,
  caretOffset: number,
): { from: number; to: number } | null {
  const text = textblockText(block);
  if (!text) return null;

  let prevEnd = 0;
  let nextEnd = text.length;
  SENTENCE_BOUNDARY.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = SENTENCE_BOUNDARY.exec(text)) !== null) {
    const end = match.index + match[0].length;
    // A sentence ends before the caret once the caret is past the space that
    // follows it. Right after a final full stop, with no space yet, the caret
    // still belongs to the sentence it just finished.
    if (end < caretOffset || (end === caretOffset && match[1] !== "")) {
      prevEnd = end;
    } else {
      nextEnd = end;
      break;
    }
  }

  if (nextEnd <= prevEnd) return null;
  return { from: blockStart + prevEnd, to: blockStart + nextEnd };
}

function computeLineRange(
  block: PMNode,
  blockStart: number,
  caretOffset: number,
): { from: number; to: number } | null {
  // Walk the block's inline content tracking ProseMirror offsets. Treat
  // hardBreak nodes and literal "\n" characters (rare) as line boundaries.
  let offset = 0;
  let lineStart = 0;
  let lineEnd = block.content.size;
  let done = false;

  const pushBoundary = (boundaryOffset: number, boundarySize: number) => {
    if (done) return;
    if (caretOffset <= boundaryOffset) {
      lineEnd = boundaryOffset;
      done = true;
    } else {
      lineStart = boundaryOffset + boundarySize;
    }
  };

  block.content.forEach((child) => {
    if (done) return;
    if (child.type.name === "hardBreak") {
      pushBoundary(offset, child.nodeSize);
    } else if (child.isText && typeof child.text === "string" && child.text.includes("\n")) {
      const text = child.text;
      for (let i = 0; i < text.length; i++) {
        if (text[i] === "\n") {
          pushBoundary(offset + i, 1);
          if (done) break;
        }
      }
    }
    offset += child.nodeSize;
  });

  if (lineEnd <= lineStart) return null;
  return { from: blockStart + lineStart, to: blockStart + lineEnd };
}

function buildDecorations(
  doc: PMNode,
  selectionFrom: number,
  scope: FocusScopeValue,
): DecorationSet {
  if (scope !== "sentence" && scope !== "line") return DecorationSet.empty;

  const resolved = resolveTextblock(doc, selectionFrom);
  if (!resolved) return DecorationSet.empty;

  const { block, start, caret } = resolved;
  const range =
    scope === "sentence"
      ? computeSentenceRange(block, start, caret)
      : computeLineRange(block, start, caret);
  if (!range) return DecorationSet.empty;

  const className =
    scope === "sentence" ? "focus-sentence-active" : "focus-line-active";

  return DecorationSet.create(doc, [
    Decoration.inline(range.from, range.to, { class: className }),
  ]);
}

export const FocusScope = Extension.create<FocusScopeOptions>({
  name: "focusScope",

  addOptions() {
    return {
      getScope: () => "off",
    };
  },

  addProseMirrorPlugins() {
    const getScope = this.options.getScope;
    return [
      new Plugin<DecorationSet>({
        key: FocusScopeKey,
        state: {
          init(_, { doc, selection }) {
            return buildDecorations(doc, selection.from, getScope());
          },
          apply(_tr, _old, _oldState, newState) {
            return buildDecorations(newState.doc, newState.selection.from, getScope());
          },
        },
        props: {
          decorations(state) {
            return FocusScopeKey.getState(state) ?? DecorationSet.empty;
          },
        },
      }),
    ];
  },
});
