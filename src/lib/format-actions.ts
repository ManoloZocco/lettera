import type { ChainedCommands, Editor } from "@tiptap/core";
import { Fragment, Slice } from "@tiptap/pm/model";
import { CellSelection } from "@tiptap/pm/tables";
import { isStillOn } from "@/lib/late-edit";
import { shownTabId } from "@/lib/shown-tab";
import { readClipboardText } from "@/lib/tauri";

/** The editor command behind each format menu/keybinding action id, shared by the native menu and the editor. */
const FORMAT_COMMANDS: Record<string, (chain: ChainedCommands) => ChainedCommands> = {
  "format.bold": (c) => c.toggleBold(),
  "format.italic": (c) => c.toggleItalic(),
  "format.underline": (c) => c.toggleUnderline(),
  "format.strikethrough": (c) => c.toggleStrike(),
  "format.code": (c) => c.toggleCode(),
  "format.highlight": (c) => c.toggleHighlight(),
  "format.paragraph": (c) => c.setParagraph(),
  "format.h1": (c) => c.toggleHeading({ level: 1 }),
  "format.h2": (c) => c.toggleHeading({ level: 2 }),
  "format.h3": (c) => c.toggleHeading({ level: 3 }),
  "format.bulletList": (c) => c.toggleBulletList(),
  "format.orderedList": (c) => c.toggleOrderedList(),
  "format.blockquote": (c) => c.toggleBlockquote(),
  "format.codeBlock": (c) => c.toggleCodeBlock(),
  "format.alignLeft": (c) => c.setTextAlign("left"),
  "format.alignCenter": (c) => c.setTextAlign("center"),
  "format.alignRight": (c) => c.setTextAlign("right"),
  "format.alignJustify": (c) => c.setTextAlign("justify"),
};

/** Runs a format action on `editor`. False when `id` is not one. */
export function runFormatAction(editor: Editor, id: string): boolean {
  const command = FORMAT_COMMANDS[id];
  if (!command) return false;
  command(editor.chain().focus()).run();
  return true;
}

/**
 * Inserts `text` exactly as written: nothing in it is read as HTML or
 * Markdown. Each line becomes a paragraph, blank lines only separate, and the
 * first and last lines join the paragraph around the cursor and all take the
 * format of the text there, which is how ProseMirror pastes plain text.
 */
export function insertPlainText(editor: Editor, text: string): void {
  if (editor.state.selection.$from.parent.type.spec.code) {
    // In code the text keeps its line breaks, as in ProseMirror's own paste.
    editor.view.dispatch(editor.state.tr.insertText(text.replace(/\r\n?/g, "\n")).scrollIntoView());
    editor.commands.focus();
    return;
  }
  const { schema, selection } = editor.state;
  const marks = selection.$from.marks();
  const paragraph = schema.nodes.paragraph;
  if (!paragraph) return;
  const lines = text.split(/(?:\r\n?|\n)+/);
  const paragraphs = lines.map((line) => paragraph.create(null, line ? schema.text(line, marks) : undefined));
  const slice = new Slice(Fragment.from(paragraphs), 1, 1);
  editor.view.dispatch(editor.state.tr.replaceSelection(slice).scrollIntoView());
  editor.commands.focus();
}

/** Inserts the clipboard as plain text, unless the user has gone to another tab before it could be read. */
export async function pastePlainText(editor: Editor): Promise<void> {
  const tabId = shownTabId(editor);
  const text = await readClipboardText();
  if (text && isStillOn(editor, tabId)) insertPlainText(editor, text);
}

/**
 * Puts a copy of the selection right after it, with its formatting and
 * blocks. A selection of table cells is left alone: its copy is a smaller
 * table, which pasted inside the table would change its shape.
 */
export function duplicateSelection(editor: Editor): void {
  const { selection, tr } = editor.state;
  if (selection.empty || selection instanceof CellSelection) return;
  editor.view.dispatch(tr.replaceRange(selection.to, selection.to, selection.content()).scrollIntoView());
  editor.commands.focus();
}
