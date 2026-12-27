import { Node, mergeAttributes } from "@tiptap/core";
import type { Node as ProsemirrorNode } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import i18n from "@/i18n";

export interface FootnoteOptions {
  HTMLAttributes: Record<string, unknown>;
}

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    footnote: {
      addFootnote: () => ReturnType;
    };
  }
}

// Inline footnote reference (superscript number in text)
export const FootnoteRef = Node.create({
  name: "footnoteRef",
  group: "inline",
  inline: true,
  atom: true,

  addAttributes() {
    return {
      id: { default: null },
      index: { default: 1 },
    };
  },

  parseHTML() {
    return [
      {
        tag: "sup[data-footnote-ref]",
        // Above the default 50 of the Superscript mark's plain `sup` rule:
        // ProseMirror tries mark rules before node rules on a tie, so without
        // this every reference loaded from disk became a bare superscript
        // number and was saved back as `^1^` instead of `[^1]`.
        priority: 100,
        getAttrs: (el: HTMLElement) => ({
          id: el.getAttribute("data-footnote-id"),
          index: parseInt(el.textContent || "1", 10),
        }),
      },
    ];
  },

  renderHTML({ HTMLAttributes }) {
    return [
      "sup",
      mergeAttributes(HTMLAttributes, {
        "data-footnote-ref": "",
        // What parseHTML reads: without it, a document reopened from its HTML
        // has every citation without a note, and numbers them all 1.
        ...(HTMLAttributes.id ? { "data-footnote-id": HTMLAttributes.id as string } : {}),
        class: "lettera-footnote-ref",
        title: `Go to footnote ${HTMLAttributes.index as number}`,
      }),
      `${HTMLAttributes.index as number}`,
    ];
  },

  addNodeView() {
    return ({ node }) => {
      const sup = document.createElement("sup");
      sup.classList.add("lettera-footnote-ref");
      sup.setAttribute("data-footnote-ref", "");
      sup.setAttribute("data-footnote-id", node.attrs.id as string);
      sup.textContent = String(node.attrs.index);
      sup.title = `Go to footnote ${node.attrs.index as number}`;

      sup.addEventListener("click", (e) => {
        e.preventDefault();
        const target = document.querySelector(
          `.lettera-footnote-content[data-footnote-id="${node.attrs.id as string}"]`
        );
        target?.scrollIntoView({ behavior: "smooth", block: "center" });
        target?.classList.add("is-highlighted");
        setTimeout(() => target?.classList.remove("is-highlighted"), 2000);
      });

      return { dom: sup };
    };
  },
});

// Footnote content block (at bottom of document)
export const FootnoteContent = Node.create<FootnoteOptions>({
  name: "footnoteContent",
  group: "block",
  content: "inline*",
  defining: true,

  addOptions() {
    return {
      HTMLAttributes: {},
    };
  },

  addAttributes() {
    return {
      id: { default: null },
      index: { default: 1 },
    };
  },

  parseHTML() {
    return [
      {
        tag: "div[data-footnote-content]",
        contentElement: ".lettera-footnote-text",
        getAttrs: (el: HTMLElement) => {
          const id = el.getAttribute("data-footnote-id");
          const backRef = el.querySelector(".lettera-footnote-back");
          const indexText = backRef?.textContent?.replace(/\.\s*$/, "").trim();
          return {
            id,
            index: indexText ? parseInt(indexText, 10) : 1,
          };
        },
      },
    ];
  },

  renderHTML({ HTMLAttributes }) {
    return [
      "div",
      mergeAttributes(this.options.HTMLAttributes, HTMLAttributes, {
        "data-footnote-content": "",
        "data-footnote-id": HTMLAttributes.id as string,
        class: "lettera-footnote-content",
      }),
      [
        "span",
        { class: "lettera-footnote-back", "data-footnote-back": "" },
        `${HTMLAttributes.index as number}. `,
      ],
      ["span", { class: "lettera-footnote-text" }, 0],
    ];
  },

  addNodeView() {
    return ({ node }) => {
      const wrapper = document.createElement("div");
      wrapper.classList.add("lettera-footnote-content");
      wrapper.setAttribute("data-footnote-content", "");
      wrapper.setAttribute("data-footnote-id", node.attrs.id as string);

      const backRef = document.createElement("span");
      backRef.classList.add("lettera-footnote-back");
      backRef.textContent = `${node.attrs.index as number}. `;
      backRef.title = "Back to reference";
      backRef.addEventListener("click", (e) => {
        e.preventDefault();
        const target = document.querySelector(
          `sup[data-footnote-id="${node.attrs.id as string}"]`
        );
        if (target) {
          target.scrollIntoView({ behavior: "smooth", block: "center" });
          target.classList.add("is-highlighted");
          setTimeout(() => target.classList.remove("is-highlighted"), 2000);
        }
      });

      const content = document.createElement("span");
      content.classList.add("lettera-footnote-text");

      wrapper.appendChild(backRef);
      wrapper.appendChild(content);

      return {
        dom: wrapper,
        contentDOM: content,
        update: (updatedNode) => {
          if (updatedNode.type.name !== "footnoteContent") return false;
          backRef.textContent = `${updatedNode.attrs.index as number}. `;
          wrapper.setAttribute("data-footnote-id", updatedNode.attrs.id as string);
          return true;
        },
      };
    };
  },

  addCommands() {
    return {
      addFootnote:
        () =>
        ({ editor, chain }) => {
          const id = `fn-${Date.now()}-${Math.random().toString(36).slice(2, 6)}`;

          // The number comes from FootnoteRenumber, in the same dispatch.
          // Insert the reference at cursor
          const refInserted = chain()
            .insertContent({
              type: "footnoteRef",
              attrs: { id },
            })
            .run();

          if (!refInserted) return false;

          // Append footnote content at the end
          const endPos = editor.state.doc.content.size;
          return chain()
            .insertContentAt(endPos, {
              type: "footnoteContent",
              attrs: { id },
              content: [{ type: "text", text: i18n.t("footnote.newText") }],
            })
            .focus(endPos + 2)
            .run();
        },
    };
  },

  addKeyboardShortcuts() {
    return {
      "Mod-Shift-f": () => this.editor.commands.addFootnote(),
    };
  },
});

// Plugin to renumber footnotes when they change
const footnotePluginKey = new PluginKey("footnoteRenumber");

export const FootnoteRenumber = Node.create({
  name: "footnoteRenumber",
  // This is a "virtual" extension just to inject the plugin
  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: footnotePluginKey,
        appendTransaction: (transactions, _oldState, newState) => {
          const docChanged = transactions.some((tr) => tr.docChanged);
          if (!docChanged) return null;

          const notes: { pos: number; node: ProsemirrorNode }[] = [];
          newState.doc.descendants((node, pos) => {
            const type = node.type.name;
            if (type === "footnoteRef" || type === "footnoteContent") notes.push({ pos, node });
          });

          // A note is numbered by its first citation: citing it again reuses
          // that number, so the saved Markdown keeps one [^n] per definition.
          const numberOf = new Map<string, number>();
          for (const { node } of notes) {
            const id = node.attrs.id as string;
            if (node.type.name === "footnoteRef" && !numberOf.has(id)) numberOf.set(id, numberOf.size + 1);
          }

          const { tr } = newState;
          for (const { pos, node } of notes) {
            const index = numberOf.get(node.attrs.id as string) ?? (node.attrs.index as number);
            if (index !== node.attrs.index) tr.setNodeMarkup(pos, undefined, { ...node.attrs, index });
          }
          return tr.docChanged ? tr : null;
        },
      }),
    ];
  },
});
