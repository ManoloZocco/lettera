import { InputRule } from "@tiptap/core";
import TaskItem from "@tiptap/extension-task-item";

/**
 * `- [ ] ` makes a task, as in Markdown. The dash has already made a list by
 * the time the brackets are typed, and a task cannot be the first thing of a
 * list item: the item itself has to become one. Only when it is alone: the others of its
 * list would become tasks too.
 */
export const LetteraTaskItem = TaskItem.extend({
  addInputRules() {
    return [
      ...(this.parent?.() ?? []),
      new InputRule({
        find: /^\s*\[([ x]?)\]\s$/,
        handler: ({ state, range, match, chain }) => {
          const { $from } = state.selection;
          if ($from.node(-1)?.type.name !== "listItem" || $from.index(-1) !== 0) return null;
          if ($from.node(-2).childCount !== 1) return null;
          const task = chain().deleteRange(range).toggleList("taskList", this.name);
          (match[1] === "x" ? task.updateAttributes(this.name, { checked: true }) : task).run();
        },
      }),
    ];
  },
});
