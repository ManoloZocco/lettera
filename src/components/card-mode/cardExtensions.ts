/**
 * Shared TipTap extension list for card editors in Card Mode.
 *
 * INCLUDED:
 * - StarterKit          — base editing (horizontalRule: false to avoid --- conflicts with slide
 *                         separators; codeBlock: false because CodeBlockLowlight is excluded)
 * - Underline           — underline formatting
 * - SmartTypography     — smart quotes, dashes, etc. (follows the Editor setting)
 * - Highlight           — multicolor text highlighting
 * - Link                — inline links (openOnClick: false for safety)
 * - Superscript         — superscript text
 * - Subscript           — subscript text
 * - TextAlign           — alignment for headings and paragraphs
 * - CharacterCount      — word/character count (used by card status bar)
 * - TextStyle           — required peer for Color
 * - Color               — inline text color
 * - PasteColorCleaner   — drops colors pasted from web pages
 * - Placeholder         — empty-editor placeholder text
 *
 * EXCLUDED (not appropriate for cards):
 * - ImageWithRelativeSrc / ImageDrop   — no image embeds in cards
 * - Table / TableRow / TableCell / TableHeader — no tables in cards
 * - CodeBlockLowlight   — no syntax-highlighted code blocks in cards
 * - MathBlock           — no LaTeX/math in cards
 * - Callout             — no callout blocks in cards
 * - FootnoteRef / FootnoteContent / FootnoteRenumber — no footnotes in cards
 * - SnippetExpander     — snippet expansion not needed in card context
 * - TaskList / TaskItem — task lists not appropriate for card content
 * - HorizontalRule (via StarterKit) — conflicts with --- slide separator syntax
 */

import StarterKit from "@tiptap/starter-kit";
import Underline from "@tiptap/extension-underline";
import Highlight from "@tiptap/extension-highlight";
import { LetteraLink } from "@/components/editor/extensions/LetteraLink";
import Superscript from "@tiptap/extension-superscript";
import Subscript from "@tiptap/extension-subscript";
import TextAlign from "@tiptap/extension-text-align";
import CharacterCount from "@tiptap/extension-character-count";
import { TextStyle } from "@tiptap/extension-text-style";
import { Color } from "@tiptap/extension-color";
import { PasteColorCleaner } from "@/components/editor/extensions/PasteColorCleaner";
import Placeholder from "@tiptap/extension-placeholder";
import { Extension } from "@tiptap/core";
import type { Extensions } from "@tiptap/core";
import { Plugin } from "@tiptap/pm/state";
import { SmartTypography } from "@/components/editor/extensions/EditorPreferences";
import { ReadOnlyLock } from "@/components/editor/extensions/ReadOnlyLock";

/**
 * Returns the TipTap extension list for a card editor.
 *
 * @param placeholderText - Placeholder string shown when the card is empty.
 */
export function getCardExtensions(placeholderText: string): Extensions {
  return [
    StarterKit.configure({
      // CRITICAL: prevents --- from being parsed as a horizontal rule,
      // which would conflict with the card/slide separator syntax.
      horizontalRule: false,
      // Disabled because CodeBlockLowlight is excluded from card editors.
      codeBlock: false,
      // Disabled here because we add our own custom-configured versions below.
      link: false,
      underline: false,
    }),
    Underline,
    SmartTypography,
    Highlight.configure({ multicolor: true }),
    LetteraLink.configure({
      openOnClick: false,
      HTMLAttributes: {
        class: "lettera-link",
      },
    }),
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
    CharacterCount,
    TextStyle,
    Color,
    PasteColorCleaner,
    ReadOnlyLock,
    Placeholder.configure({
      placeholder: placeholderText,
      emptyEditorClass: "is-editor-empty",
    }),
  ];
}
