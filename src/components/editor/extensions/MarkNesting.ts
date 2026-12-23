import type { AnyExtension, Node } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import Highlight from "@tiptap/extension-highlight";
import { listKeymaps, ListLift } from "./ListKeys";
import { keepTabsWhenRendered } from "./TabKey";

/**
 * How inline marks nest. ProseMirror wraps marks in schema order, outermost
 * first, and the order follows extension priority (Link is 1000, the rest
 * 100 in registration order).
 *
 * Highlight goes right after Link: otherwise an italic word inside a
 * highlighted phrase splits the <mark> in three, each piece with its own
 * padding and rounded corners, and the highlight shows gaps.
 */
export const LetteraHighlight = Highlight.extend({ priority: 101 });

/**
 * Inline code keeps out the formatting marks, as before, but no longer the
 * link: with `excludes: "_"` a `code` span inside a link was pushed out of
 * it, so part of the link text lost its target.
 */
const CODE_EXCLUDES = "bold italic strike underline highlight superscript subscript textStyle";

/** Paragraphs and headings keep their tab characters in their HTML. */
const KEEPS_TABS = new Set(["paragraph", "heading"]);

export const LetteraStarterKit = StarterKit.extend({
  addExtensions() {
    return (this.parent?.() ?? []).flatMap((extension): AnyExtension | AnyExtension[] => {
      if (extension.name === "listKeymap") return [...listKeymaps, ListLift];
      if (extension.name === "code") return extension.extend({ excludes: CODE_EXCLUDES });
      if (KEEPS_TABS.has(extension.name)) return keepTabsWhenRendered(extension as Node);
      return extension;
    });
  },
});
