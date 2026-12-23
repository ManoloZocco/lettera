import { Extension, mergeAttributes, type Editor, type Node } from "@tiptap/core";
import { Plugin, PluginKey, TextSelection } from "@tiptap/pm/state";
import type { ResolvedPos } from "@tiptap/pm/model";
import { TAB_PRESERVING_STYLE } from "@/lib/tab-characters";

/** The blocks where Tab writes a tab character. */
const TAB_BLOCKS = new Set(["paragraph", "heading"]);

/**
 * Where Tab has a meaning of its own (nesting an item, the next cell): when
 * that can't be done, as on the first item of a list, Tab does nothing rather
 * than write a tab there.
 */
const OWN_TAB_CONTAINERS = new Set(["listItem", "taskItem", "tableCell", "tableHeader"]);

const MODIFIER_KEYS = new Set(["Shift", "Control", "Alt", "Meta", "CapsLock"]);

function insideOwnTabContainer($pos: ResolvedPos): boolean {
  for (let depth = $pos.depth; depth > 0; depth--) {
    if (OWN_TAB_CONTAINERS.has($pos.node(depth).type.name)) return true;
  }
  return false;
}

/** The cursor's text block when Tab may write in it, otherwise null. */
function tabBlock(editor: Editor): ResolvedPos | null {
  const { selection } = editor.state;
  if (!(selection instanceof TextSelection)) return null;
  const { $from, $to } = selection;
  if (!$from.sameParent($to) || !TAB_BLOCKS.has($from.parent.type.name)) return null;
  return insideOwnTabContainer($from) ? null : $from;
}

function insertTab(editor: Editor): boolean {
  if (tabBlock(editor)) {
    editor.commands.command(({ tr }) => {
      tr.insertText("\t").scrollIntoView();
      return true;
    });
  }
  return true;
}

/** Removes the tab right before the cursor or, failing that, the one the line starts with. */
function removeTab(editor: Editor): boolean {
  const $from = tabBlock(editor);
  if (!$from) return true;
  const before = $from.nodeBefore;
  let at = -1;
  if (editor.state.selection.empty && before?.isText && before.text!.endsWith("\t")) at = $from.pos - 1;
  else if ($from.parent.firstChild?.text?.startsWith("\t")) at = $from.start();
  if (at >= 0) {
    editor.commands.command(({ tr }) => {
      tr.delete(at, at + 1);
      return true;
    });
  }
  return true;
}

/**
 * Tab writes a tab character, as in any text editor, instead of moving the
 * focus to the next button. Shift-Tab takes it back. Lists, tables and code
 * blocks keep their own Tab, which runs first (this extension's priority is
 * lower).
 *
 * The keyboard still has a way out: Escape and then Tab (or Shift-Tab) moves
 * the focus on, as in CodeMirror, so the editor is no keyboard trap.
 */
export const TabKey = Extension.create({
  name: "tabKey",
  priority: 10,

  addKeyboardShortcuts() {
    return {
      Tab: () => insertTab(this.editor),
      "Shift-Tab": () => removeTab(this.editor),
    };
  },

  addProseMirrorPlugins() {
    let escaped = false;
    return [
      new Plugin({
        key: new PluginKey("tabKeyEscape"),
        props: {
          handleDOMEvents: {
            keydown: (_view, event) => {
              if (event.key === "Escape") {
                escaped = true;
                return false;
              }
              if (event.key === "Tab" && escaped && !event.altKey && !event.ctrlKey && !event.metaKey) {
                escaped = false;
                // Handled for ProseMirror, which leaves the key to the browser.
                return true;
              }
              if (!MODIFIER_KEYS.has(event.key)) escaped = false;
              return false;
            },
            mousedown: () => {
              escaped = false;
              return false;
            },
            blur: () => {
              escaped = false;
              return false;
            },
          },
        },
      }),
    ];
  },
});

/**
 * Paragraphs and headings holding a tab are written with
 * `white-space: pre-wrap`, and read back keeping their white space, tabs at
 * the end of the line included, so that their HTML keeps the tab when the
 * editor loads it again (a split pane, the history, a tab switch): see
 * lib/tab-characters.ts.
 */
export function keepTabsWhenRendered(extension: Node): Node {
  return extension.extend({
    parseHTML() {
      const rules = this.parent?.() ?? [];
      const keepingTabs = rules
        .filter((rule) => rule.tag)
        .map((rule) => ({
          ...rule,
          tag: `${rule.tag}[style*="pre-wrap"]`,
          preserveWhitespace: true,
          priority: (rule.priority ?? 50) + 1,
        }));
      return [...keepingTabs, ...rules];
    },
    renderHTML({ node, HTMLAttributes }) {
      const attributes = node.textContent.includes("\t")
        ? mergeAttributes(HTMLAttributes, { style: TAB_PRESERVING_STYLE })
        : HTMLAttributes;
      return this.parent!({ node, HTMLAttributes: attributes });
    },
  });
}
