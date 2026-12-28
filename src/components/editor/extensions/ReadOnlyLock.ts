import { Extension } from "@tiptap/core";
import { Plugin } from "@tiptap/pm/state";

/**
 * Keeps the text of a read-only editor as it is. `setEditable(false)` stops typing, but not the commands of the
 * palette, the menus and the toolbars. What the app itself loads (another tab, a file changed on disk) passes: it
 * carries `preventUpdate`, and so does what other extensions append to a change that passed.
 */
export const ReadOnlyLock = Extension.create({
  name: "readOnlyLock",

  addProseMirrorPlugins() {
    const { editor } = this;
    return [
      new Plugin({
        filterTransaction: (tr) =>
          !tr.docChanged ||
          editor.options.editable !== false ||
          tr.getMeta("preventUpdate") === true ||
          tr.getMeta("appendedTransaction") !== undefined,
      }),
    ];
  },
});
