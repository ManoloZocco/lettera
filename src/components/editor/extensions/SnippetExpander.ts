import { createNodeFromContent, Extension } from "@tiptap/core";
import { Fragment, Slice, type Node } from "@tiptap/pm/model";
import { type EditorState, Plugin, PluginKey, Selection, type Transaction } from "@tiptap/pm/state";
import { useAppStore } from "@/stores/app-store";
import { markdownToHtml } from "@/lib/markdown";

const snippetExpanderKey = new PluginKey("snippetExpander");

/**
 * TipTap extension that watches for snippet triggers.
 *
 * When the user types a trigger and presses Tab → expand, no trailing char.
 * When the user types a trigger and presses Space → expand + trailing space.
 */
export const SnippetExpander = Extension.create({
  name: "snippetExpander",

  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: snippetExpanderKey,
        props: {
          handleKeyDown(view, event) {
            if (event.key !== "Tab" && event.key !== " ") return false;

            const snippets = useAppStore.getState().snippets;
            if (snippets.length === 0) return false;

            const { state } = view;
            const { $from } = state.selection;

            // Only in empty (collapsed) selections
            if (!state.selection.empty) return false;

            // Get text of the current text block up to cursor
            const textBefore = $from.parent.textBetween(
              0,
              $from.parentOffset,
              undefined,
              "\ufffc",
            );

            // Check each snippet trigger (longest match first to avoid prefix collisions)
            const sortedSnippets = [...snippets].sort(
              (a, b) => b.trigger.length - a.trigger.length,
            );

            for (const snippet of sortedSnippets) {
              if (!textBefore.endsWith(snippet.trigger)) continue;

              // Ensure trigger is at word boundary (start of line or preceded by whitespace)
              const charBefore =
                textBefore.length > snippet.trigger.length
                  ? textBefore[textBefore.length - snippet.trigger.length - 1]
                  : undefined;

              if (charBefore !== undefined && !/\s/.test(charBefore)) continue;

              event.preventDefault();

              // Calculate the range to replace (trigger text)
              const triggerStart = $from.pos - snippet.trigger.length;
              const triggerEnd = $from.pos;

              const suffix = event.key === " " ? " " : "";
              view.dispatch(expandSnippet(state, triggerStart, triggerEnd, snippet.content, suffix));

              return true;
            }

            return false;
          },
        },
      }),
    ];
  },
});

/** Puts the content of a snippet, and then `suffix`, in place of its trigger. In a code block it stays as written. */
function expandSnippet(state: EditorState, from: number, to: number, markdown: string, suffix: string): Transaction {
  const { schema } = state;
  if (state.doc.resolve(from).parent.type.spec.code) return state.tr.insertText(markdown + suffix, from, to).scrollIntoView();
  const content = Fragment.from(
    createNodeFromContent(markdownToHtml(markdown), schema, { parseOptions: { preserveWhitespace: "full" } }),
  );
  return insertBlocks(state, from, to, content, suffix);
}

/**
 * Puts `content`, and then `suffix`, between two positions, and the cursor
 * after them. Its first and last paragraphs join the line around it, as when
 * pasting: a snippet of a few words stays inside the sentence.
 */
export function insertBlocks(state: EditorState, from: number, to: number, content: Fragment, suffix: string): Transaction {
  const { schema, tr } = state;
  const open = (node: Node | null) => (node?.type === schema.nodes.paragraph ? 1 : 0);
  tr.replaceRange(from, to, new Slice(content, open(content.firstChild), open(content.lastChild)));
  let $end = tr.doc.resolve(tr.mapping.map(to));
  // After a list or a heading the rest of the line is a paragraph of its own: the cursor stays before it.
  if ($end.parent.isTextblock && $end.parentOffset === 0) $end = tr.doc.resolve($end.before());
  tr.setSelection(Selection.near($end, -1));
  if (suffix) tr.insertText(suffix);
  return tr.scrollIntoView();
}
