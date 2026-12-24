import { Extension, InputRule } from "@tiptap/core";
import Typography from "@tiptap/extension-typography";
import { Plugin, PluginKey, TextSelection } from "@tiptap/pm/state";
import { useAppStore } from "@/stores/app-store";
import { afterLineBreaks } from "./after-line-breaks";

/** After these a quote always opens. */
const OPENS_AFTER = /(?:^|[\s{[(<'"\u2018\u201C«])$/;
/** After these it opens only if none is open: l'"arco", but "'ciao'". */
const MAY_OPEN_AFTER = /[\u2019*_~=/\u2014\u2013-]$/;

/** The double quote to write after `before`, the text of the block up to the cursor. */
export function doubleQuoteAfter(before: string): string {
  if (OPENS_AFTER.test(before)) return "“";
  if (!MAY_OPEN_AFTER.test(before)) return "”";
  return before.split("“").length > before.split("”").length ? "”" : "“";
}

/**
 * A quote becomes a curly one. The rules of Typography also take the character
 * before it, and so never match after a line break (Shift+Enter).
 */
function quoteRule(quote: string, curly: (before: string) => string) {
  return new InputRule({
    find: (text) => (text.endsWith(quote) ? { index: text.length - 1, text: quote } : null),
    handler: ({ state, range, match }) => {
      state.tr.insertText(curly(match.input!.slice(0, -1)), range.from, range.to);
    },
  });
}

/**
 * Smart quotes, dashes and ellipses, switched by Settings → Editor → Smart
 * typography. The setting is read on every keystroke rather than when the
 * editor is built, so toggling it applies at once without recreating the
 * editor (and losing its undo history).
 */
export const SmartTypography = Typography.extend({
  addOptions() {
    return {
      ...this.parent!(),
      openDoubleQuote: false,
      closeDoubleQuote: false,
      openSingleQuote: false,
      closeSingleQuote: false,
    };
  },

  addInputRules() {
    const rules = [
      quoteRule('"', doubleQuoteAfter),
      quoteRule("'", (before) => (OPENS_AFTER.test(before) ? "‘" : "’")),
      ...afterLineBreaks(this.parent?.()),
    ];
    return rules.map(
      (rule) =>
        new InputRule({
          find: rule.find,
          handler: (props) => {
            // Enter also runs the rules: 1/2 would keep the line break in the
            // paragraph instead of starting a new one.
            if (props.match[0].endsWith("\n")) return null;
            return useAppStore.getState().settings.smartTypography ? rule.handler(props) : null;
          },
        }),
    );
  },
});

const PAIRS: Record<string, string> = { "(": ")", "[": "]", "{": "}" };
const CLOSERS = new Set(Object.values(PAIRS));

/** A closer is only added when nothing word-like follows the cursor. */
function canOpenPairBefore(next: string): boolean {
  return next === "" || /[\s)\]}.,;:!?]/.test(next);
}

/**
 * Settings → Editor → Auto-close brackets. Typing ( [ or { adds the matching
 * closer, typing the closer steps over it, Backspace inside an empty pair
 * removes both, and with text selected the bracket wraps the selection.
 * Quotes are left alone: in prose they collide with apostrophes.
 */
export const AutoCloseBrackets = Extension.create({
  name: "autoCloseBrackets",

  addProseMirrorPlugins() {
    const enabled = () => useAppStore.getState().settings.autoCloseBrackets;

    return [
      new Plugin({
        key: new PluginKey("autoCloseBrackets"),
        props: {
          handleTextInput(view, from, to, text) {
            if (!enabled() || view.composing) return false;
            const { state } = view;
            const next = state.doc.textBetween(to, Math.min(to + 1, state.doc.content.size), "", "");

            if (CLOSERS.has(text) && from === to && next === text) {
              view.dispatch(state.tr.setSelection(TextSelection.create(state.doc, to + 1)));
              return true;
            }

            const closer = PAIRS[text];
            if (!closer) return false;

            if (from !== to) {
              const tr = state.tr.insertText(closer, to).insertText(text, from);
              view.dispatch(tr.setSelection(TextSelection.create(tr.doc, from + 1, to + 1)));
              return true;
            }

            if (!canOpenPairBefore(next)) return false;
            const tr = state.tr.insertText(text + closer, from, to);
            view.dispatch(tr.setSelection(TextSelection.create(tr.doc, from + 1)));
            return true;
          },

          handleKeyDown(view, event) {
            if (event.key !== "Backspace" || !enabled()) return false;
            const { state } = view;
            const { empty, from } = state.selection;
            if (!empty || from < 1) return false;
            const around = state.doc.textBetween(from - 1, Math.min(from + 1, state.doc.content.size), "", "");
            if (around.length !== 2 || PAIRS[around[0]!] !== around[1]) return false;
            view.dispatch(state.tr.delete(from - 1, from + 1));
            return true;
          },
        },
      }),
    ];
  },
});
