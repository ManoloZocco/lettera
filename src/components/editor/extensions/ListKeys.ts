import { Extension, getNodeType } from "@tiptap/core";
import { ListKeymap } from "@tiptap/extension-list";
import { liftListItem } from "@tiptap/pm/schema-list";
import { EditorState } from "@tiptap/pm/state";

/**
 * TipTap's list keys, one extension per kind of list. Its single one runs the
 * keys for bullets and then again for tasks: with a bullet list right after a
 * task list, one Backspace took the first bullet out and then merged it into
 * the last task. Of two extensions, the first that answers takes the key.
 *
 * The last in the list runs first.
 */
export const listKeymaps = [
  ListKeymap.extend({ name: "taskListKeymap" }).configure({
    listTypes: [{ itemName: "taskItem", wrapperNames: ["taskList"] }],
  }),
  ListKeymap.configure({
    listTypes: [{ itemName: "listItem", wrapperNames: ["bulletList", "orderedList"] }],
  }),
];

/**
 * Lifting an item first nests the items after it, then moves it out: when it
 * can't move out (its list is followed by a formula, inside another item),
 * the command answered no but the items after it stayed nested. Here it is
 * tried on a copy of the state first.
 */
export const ListLift = Extension.create({
  name: "listLift",

  addCommands() {
    return {
      liftListItem:
        (typeOrName) =>
        ({ state, tr, dispatch }) => {
          const lift = liftListItem(getNodeType(typeOrName, state.schema));
          const copy = EditorState.create({ doc: tr.doc, selection: tr.selection });
          return lift(copy, () => {}) && lift(state, dispatch);
        },
    };
  },
});
