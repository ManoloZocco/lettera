import type { Extensions } from "@tiptap/core";
import Placeholder from "@tiptap/extension-placeholder";
import Underline from "@tiptap/extension-underline";
import { LetteraLink } from "./extensions/LetteraLink";
import { ImageWithRelativeSrc } from "./extensions/ImageWithRelativeSrc";
import { LetteraStarterKit, LetteraHighlight } from "./extensions/MarkNesting";
import Superscript from "@tiptap/extension-superscript";
import Subscript from "@tiptap/extension-subscript";
import TextAlign from "@tiptap/extension-text-align";
import TaskList from "@tiptap/extension-task-list";
import { LetteraTaskItem } from "./extensions/TaskItem";
import CharacterCount from "@tiptap/extension-character-count";
import { TextStyle } from "@tiptap/extension-text-style";
import { Color } from "@tiptap/extension-color";
import { PasteColorCleaner } from "@/components/editor/extensions/PasteColorCleaner";
import { Table } from "./extensions/Table";
import { TableRow } from "@tiptap/extension-table-row";
import { TableCell } from "./extensions/TableCell";
import { TableHeader } from "./extensions/TableHeader";
import { Plugin } from "@tiptap/pm/state";
import { Extension } from "@tiptap/core";
import { CodeBlockWithCopy } from "./extensions/CodeBlockWithCopy";
import { AutoCloseBrackets, SmartTypography } from "./extensions/EditorPreferences";
import { MathBlock } from "./extensions/MathBlock";
import { MathInline } from "./extensions/MathInline";
import { MermaidDiagram } from "./extensions/MermaidDiagram";
import { Callout } from "./extensions/Callout";
import { BlockExit, DEFAULT_EXIT_HINTS } from "./extensions/BlockExit";
import { FootnoteRef, FootnoteContent, FootnoteRenumber } from "./extensions/Footnote";
import { ImageDrop } from "./extensions/ImageDrop";
import { SnippetExpander } from "./extensions/SnippetExpander";
import { TabKey } from "./extensions/TabKey";
import { ReadOnlyLock } from "./extensions/ReadOnlyLock";
import { Variable } from "./extensions/Variable";
import { LayoutRow } from "./extensions/LayoutRow";
import { LayoutColumn } from "./extensions/LayoutColumn";
import { DialogueFocus } from "./extensions/DialogueFocus";
import { FocusScope } from "./extensions/FocusScope";
import { FocusedBlock } from "./extensions/FocusedBlock";
import { useAppStore } from "@/stores/app-store";

/**
 * The extensions of the rich-text document editor. Order matters: TipTapEditor
 * passes them to `useEditor` as they are.
 *
 * With `readOnly`, only the schema and the rendering are kept: the extensions
 * that type, edit or follow the cursor are left out (the Markdown preview).
 */
export function createDocumentExtensions(options: {
  placeholder: string;
  /** Shown on the empty last line of a callout or a quote, where Enter leaves it. */
  exitHints?: typeof DEFAULT_EXIT_HINTS;
  readOnly?: boolean;
}): Extensions {
  const editing = options.readOnly !== true;
  return [
  LetteraStarterKit.configure({
    codeBlock: false,
    // Disabled here because we add our own custom-configured versions below.
    // StarterKit v3 includes both by default — omitting these flags causes
    // duplicate extension warnings and double schema/parse overhead.
    link: false,
    underline: false,
    horizontalRule: {
      HTMLAttributes: {
        class: "lettera-hr",
      },
    },
  }),
  ...(editing
    ? [
        Placeholder.configure({
          placeholder: options.placeholder,
          emptyEditorClass: "is-editor-empty",
        }),
        SmartTypography,
        AutoCloseBrackets,
      ]
    : []),
  Underline,
  LetteraHighlight.configure({ multicolor: true }),
  LetteraLink.configure({
    openOnClick: false,
    HTMLAttributes: {
      class: "lettera-link",
    },
  }),
  ...(editing
    ? [
        Extension.create({
          name: "linkStoredMarksCleaner",
          addProseMirrorPlugins() {
            return [
              new Plugin({
                appendTransaction(_transactions, _oldState, newState) {
                  const { selection, storedMarks } = newState;
                  if (!selection.empty || !storedMarks?.length) return null;
                  const linkMark = newState.schema.marks.link;
                  if (!linkMark) return null;
                  const hasStoredLink = storedMarks.some(m => m.type === linkMark);
                  if (!hasStoredLink) return null;
                  const { $from } = selection;
                  const nodeBeforeHasLink = $from.nodeBefore && linkMark.isInSet($from.nodeBefore.marks);
                  const nodeAfterHasLink = $from.nodeAfter && linkMark.isInSet($from.nodeAfter.marks);
                  if (!nodeBeforeHasLink && !nodeAfterHasLink) {
                    return newState.tr.removeStoredMark(linkMark);
                  }
                  return null;
                },
              }),
            ];
          },
        }),
      ]
    : []),
  ImageWithRelativeSrc.configure({
    inline: false,
    allowBase64: true,
  }),
  Superscript.extend({
    addKeyboardShortcuts() {
      return {};
    },
  }),
  Subscript.extend({
    addKeyboardShortcuts() {
      return {};
    },
  }),
  TextAlign.configure({
    types: ["heading", "paragraph"],
  }),
  TaskList,
  LetteraTaskItem.configure({ nested: true }),
  ...(editing ? [CharacterCount] : []),
  TextStyle,
  Color,
  PasteColorCleaner,
  Table.configure({
    resizable: true,
    // Default 25px is too narrow for new columns under table-layout: fixed (colgroup sets column width).
    cellMinWidth: 80,
    HTMLAttributes: {
      class: "lettera-table",
    },
  }),
  TableRow,
  TableCell,
  TableHeader,
  CodeBlockWithCopy.configure({
    // Tab indents the line with spaces, Shift-Tab takes them back.
    enableTabIndentation: true,
    HTMLAttributes: {
      class: "lettera-code-block",
    },
  }),
  MathBlock,
  MathInline,
  // The store is read here, not imported by the extension, which would
  // close an import cycle (the store imports editor code).
  MermaidDiagram.configure({
    isSplitView: () => useAppStore.getState().settings.mermaidSplitView ?? false,
  }),
  Callout,
  FootnoteRef,
  FootnoteContent,
  FootnoteRenumber,
  ...(editing
    ? [ReadOnlyLock, ImageDrop, SnippetExpander, TabKey, BlockExit.configure({ hints: options.exitHints ?? DEFAULT_EXIT_HINTS })]
    : []),
  Variable,
  LayoutRow,
  LayoutColumn,
  ...(editing
    ? [
        DialogueFocus.configure({
          getWritingLanguage: () => useAppStore.getState().settings.spellcheckLanguage,
        }),
        FocusScope.configure({
          getScope: () => {
            const s = useAppStore.getState();
            return s.focusMode ? s.settings.focusModeScope : "off";
          },
        }),
        FocusedBlock,
      ]
    : []),

  ];
}
