import { PasteRule } from "@tiptap/core";
import type { NodeType } from "@tiptap/pm/model";
import { findBareLatexRuns } from "@/lib/bare-latex";

/**
 * A paste rule that leaves alone the text with one of these marks: code is
 * kept as it is, and a pasted link already leads somewhere. The handler gives
 * back nothing, not null: with null TipTap drops the rule's other matches too.
 */
export function skipMarked(rule: PasteRule, marks: string[]): PasteRule {
  return new PasteRule({
    find: rule.find,
    handler(props) {
      const { doc, schema } = props.state;
      const { from, to } = props.range;
      const marked = marks.some((name) => {
        const type = schema.marks[name];
        return type && doc.rangeHasMark(from, to, type);
      });
      if (!marked) rule.handler(props);
    },
  });
}

// Shared by MathInline/MathBlock's bare-LaTeX paste rules. Built as a raw
// PasteRule (rather than tiptap's nodePasteRule helper) because of a subtle
// tiptap-core position-mapping issue: once one paste rule has turned
// "$CO_2$" into a mathInline node, ProseMirror's nodesBetween traversal
// still walks that node's inner text ("CO_2") for every *other* registered
// paste rule too (a "code"-flagged node only stops it from being matched at
// its own level, not from its children being visited). Because mathInline
// has real text content (not a zero-width leaf), textBetween's flattened
// string doesn't reserve a character slot for the node's own open/close
// boundary — so a match found in that flattened string maps to a document
// range that straddles into the middle of the existing node instead of
// lining up with real text. Deleting+inserting at that bogus range corrupts
// the node (observed: a second, truncated math node getting split off).
// The fix is a defensive check: before acting on a match, confirm the doc
// actually contains that exact text at the computed range. If it doesn't,
// the match came from a flattening artifact — skip it rather than corrupt
// the document.
export function bareLatexPasteRule(
  type: NodeType,
  filter: (latex: string) => boolean
) {
  return skipMarked(new PasteRule({
    find: (text) =>
      findBareLatexRuns(text)
        .filter((r) => filter(r.latex))
        .map((r) => ({ index: r.index, text: r.text, data: { latex: r.latex } })),
    handler({ state, range, match, chain }) {
      const actualText = state.doc.textBetween(range.from, range.to, "\uFFFC", "\uFFFC");
      if (actualText !== match[0]) {
        return;
      }
      const latex = (match as unknown as { data?: { latex: string } }).data?.latex;
      if (!latex) return;
      chain()
        .deleteRange(range)
        .insertContentAt(range.from, {
          type: type.name,
          content: [{ type: "text", text: latex }],
        });
    },
  }), ["code", "link"]);
}
