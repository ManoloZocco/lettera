import type { Editor } from "@tiptap/core";
import type { Node } from "@tiptap/pm/model";
import type { Transaction } from "@tiptap/pm/state";

export type TurnIntoTarget =
  | { kind: "paragraph" }
  | { kind: "heading"; level: 1 | 2 | 3 }
  | { kind: "bulletList" }
  | { kind: "orderedList" }
  | { kind: "taskList" }
  | { kind: "blockquote" }
  | { kind: "codeBlock" };

const LISTS = new Set(["bulletList", "orderedList", "taskList"]);

export type CurrentBlockType = TurnIntoTarget | { kind: "mixed" } | { kind: "unknown" };

/**
 * Converts the block(s) covered by the current selection into the target type.
 * Preserves inline content and marks. Multi-block selections are converted in a
 * single transaction so the operation is atomic for undo/redo.
 *
 * Strategy: clearNodes() first to unwrap any list/blockquote/codeBlock context,
 * then apply the target. This makes the operation idempotent: applying the same
 * target twice yields the same result regardless of starting state.
 *
 * Blocks already in a list of the target type stay as they are: taking an
 * item out and putting it back would lose its nesting and split its list.
 */
export interface TurnIntoOptions {
  /** Apply the conversion to this explicit range instead of the current
   * selection. Use this when the caller targets a specific block (e.g. the
   * one hovered by a UI handle) so the operation survives focus changes
   * from intervening popovers — the range is included in the same chain
   * transaction as the conversion itself, so editor.commands.focus() etc.
   * cannot stomp on it. */
  range?: { from: number; to: number };
}

export function turnInto(
  editor: Editor,
  target: TurnIntoTarget,
  options?: TurnIntoOptions,
): boolean {
  if (alreadyInList(editor, target, options?.range)) return true;
  let chain = editor.chain();
  if (options?.range) chain = chain.setTextSelection(options.range);
  if (target.kind !== "codeBlock") chain = chain.command(({ tr }) => codeToParagraphs(tr));
  chain = chain.clearNodes();
  switch (target.kind) {
    case "paragraph":   return chain.setParagraph().run();
    case "heading":     return chain.setNode("heading", { level: target.level }).run();
    case "bulletList":  return chain.toggleBulletList().run();
    case "orderedList": return chain.toggleOrderedList().run();
    case "taskList":    return chain.toggleTaskList().run();
    case "blockquote":  return chain.setBlockquote().run();
    case "codeBlock":   return chain.setCodeBlock().run();
  }
}

/**
 * Turns the selected code into paragraphs, its line breaks into real ones.
 * clearNodes() would leave them in the text as newlines, which a paragraph
 * loses when the document is saved.
 */
function codeToParagraphs(tr: Transaction): boolean {
  const paragraph = tr.doc.type.schema.nodes.paragraph!;
  const steps = tr.steps.length;
  for (const { $from, $to } of tr.selection.ranges) {
    tr.doc.nodesBetween($from.pos, $to.pos, (node, pos) => {
      if (!node.isTextblock || !node.type.spec.code) return;
      const start = tr.mapping.slice(steps).map(pos + 1);
      tr.setBlockType(start, start, paragraph);
    });
  }
  return true;
}

/** Whether the innermost list around the whole range is of the target type. */
function alreadyInList(editor: Editor, target: TurnIntoTarget, range?: { from: number; to: number }): boolean {
  if (!LISTS.has(target.kind)) return false;
  const { doc, selection } = editor.state;
  const { from, to } = range ?? selection;
  const list = doc.resolve(from).blockRange(doc.resolve(to), (node) => LISTS.has(node.type.name));
  return list?.parent.type.name === target.kind;
}

/**
 * Returns the block type of the current selection.
 * - Single homogeneous selection → that type.
 * - Multi-block selection with mixed types → { kind: "mixed" }.
 * - Anything else (e.g. inside a node we don't model) → { kind: "unknown" }.
 *
 * Order matters: list/blockquote contexts are checked before paragraph because
 * a paragraph inside a bulletList should report as "bulletList", not "paragraph".
 */
export function getCurrentBlockType(editor: Editor): CurrentBlockType {
  // Fast path: heterogeneous selections short-circuit to "mixed" before any
  // isActive lookup, so a selection covering an h1 + a paragraph reports
  // mixed instead of falling through to "unknown".
  if (selectionSpansMultipleBlockTypes(editor)) return { kind: "mixed" };

  if (editor.isActive("codeBlock")) return { kind: "codeBlock" };
  if (editor.isActive("blockquote")) return { kind: "blockquote" };
  if (editor.isActive("taskList")) return { kind: "taskList" };
  if (editor.isActive("orderedList")) return { kind: "orderedList" };
  if (editor.isActive("bulletList")) return { kind: "bulletList" };
  if (editor.isActive("heading", { level: 1 })) return { kind: "heading", level: 1 };
  if (editor.isActive("heading", { level: 2 })) return { kind: "heading", level: 2 };
  if (editor.isActive("heading", { level: 3 })) return { kind: "heading", level: 3 };
  if (editor.isActive("paragraph")) return { kind: "paragraph" };
  return { kind: "unknown" };
}

/**
 * Checks whether the current selection spans more than one top-level block type.
 * Used to disambiguate "all paragraphs" from "paragraphs + headings": isActive
 * returns true for paragraph in both cases, but we want to show "mixed" when
 * the selection is heterogeneous.
 */
function selectionSpansMultipleBlockTypes(editor: Editor): boolean {
  const { from, to, empty } = editor.state.selection;
  if (empty) return false;

  const seenTypes = new Set<string>();
  editor.state.doc.nodesBetween(from, to, (node) => {
    if (node.isTextblock) {
      const key = node.type.name === "heading"
        ? `heading:${node.attrs.level}`
        : node.type.name;
      seenTypes.add(key);
    }
    return true;
  });

  return seenTypes.size > 1;
}

/**
 * Returns the block type of a specific ProseMirror node, ignoring the editor's
 * current selection. Use this when the caller knows which block to inspect
 * (e.g. the block hovered by the BlockHandle), so the menu's checkmark
 * matches the targeted block instead of wherever the cursor happens to be.
 */
export function getBlockTypeFromNode(node: Node): CurrentBlockType {
  const name = node.type.name;
  if (name === "codeBlock") return { kind: "codeBlock" };
  if (name === "heading") {
    const level = node.attrs.level as number;
    if (level === 1 || level === 2 || level === 3) {
      return { kind: "heading", level };
    }
    return { kind: "unknown" };
  }
  if (name === "blockquote") return { kind: "blockquote" };
  if (name === "bulletList") return { kind: "bulletList" };
  if (name === "orderedList") return { kind: "orderedList" };
  if (name === "taskList") return { kind: "taskList" };
  if (name === "paragraph") return { kind: "paragraph" };
  return { kind: "unknown" };
}

/** Stable equality check for two CurrentBlockType values, for menu highlighting. */
export function isSameBlockType(a: CurrentBlockType, b: TurnIntoTarget): boolean {
  if (a.kind !== b.kind) return false;
  if (a.kind === "heading" && b.kind === "heading") return a.level === b.level;
  return true;
}
