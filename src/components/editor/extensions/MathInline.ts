import { Node, mergeAttributes, nodePasteRule } from "@tiptap/core";
import { isDisplayEquation } from "@/lib/bare-latex";
import { bareLatexPasteRule, skipMarked } from "./paste-rules";
import { keepsOwnEvents, replaceNodeText } from "./source-field";

let katexInstance: typeof import("katex")["default"] | null = null;
async function getKatex() {
  if (!katexInstance) {
    katexInstance = await import("katex").then((m) => m.default);
  }
  return katexInstance!;
}

export interface MathInlineOptions {
  HTMLAttributes: Record<string, unknown>;
}

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    mathInline: {
      setMathInline: () => ReturnType;
    };
  }
}

export const MathInline = Node.create<MathInlineOptions>({
  name: "mathInline",
  group: "inline",
  inline: true,
  atom: true,
  content: "text*",
  marks: "",
  code: true,

  addOptions() {
    return {
      HTMLAttributes: {
        class: "lettera-math-inline",
      },
    };
  },

  parseHTML() {
    return [
      {
        tag: "span[data-type='math-inline']",
      },
    ];
  },

  renderHTML({ HTMLAttributes }) {
    return [
      "span",
      mergeAttributes(this.options.HTMLAttributes, HTMLAttributes, {
        "data-type": "math-inline",
      }),
      0,
    ];
  },

  addCommands() {
    return {
      // An inline atom cannot replace its text block the way setNode does:
      // the formula is inserted at the selection, which becomes its source.
      setMathInline:
        () =>
        ({ state, commands }) => {
          const { from, to } = state.selection;
          const text = state.doc.textBetween(from, to, " ");
          return commands.insertContentAt(
            { from, to },
            { type: this.name, content: text ? [{ type: "text", text }] : [] },
          );
        },
    };
  },

  addNodeView() {
    return ({ node, editor, getPos }) => {
      const container = document.createElement("span");
      container.classList.add("lettera-math-inline");
      container.setAttribute("data-type", "math-inline");

      const preview = document.createElement("span");
      preview.classList.add("lettera-math-inline-preview");

      const input = document.createElement("span");
      input.classList.add("lettera-math-inline-input");
      input.setAttribute("contenteditable", "true");
      input.setAttribute("spellcheck", "false");

      const renderMath = async (latex: string) => {
        if (!latex.trim()) {
          preview.innerHTML =
            '<span class="lettera-math-placeholder">$…$</span>';
          preview.classList.add("is-empty");
          return;
        }
        try {
          const katex = await getKatex();
          preview.innerHTML = katex.renderToString(latex, {
            displayMode: false,
            throwOnError: false,
            strict: false,
          });
          preview.classList.remove("is-empty");
        } catch {
          preview.innerHTML = `<span class="lettera-math-error">${latex}</span>`;
          preview.classList.remove("is-empty");
        }
      };

      const latex = node.textContent;
      renderMath(latex);
      input.textContent = latex;

      // Toggle between preview and edit modes
      let isEditing = false;

      const showEdit = () => {
        if (isEditing) return;
        isEditing = true;
        container.classList.add("is-editing");
        input.style.display = "inline";
        preview.style.display = "none";
        // Place cursor at end
        requestAnimationFrame(() => {
          input.focus();
          const range = document.createRange();
          const sel = window.getSelection();
          range.selectNodeContents(input);
          range.collapse(false);
          sel?.removeAllRanges();
          sel?.addRange(range);
        });
      };

      const showPreview = () => {
        if (!isEditing) return;
        isEditing = false;
        container.classList.remove("is-editing");
        input.style.display = "none";
        preview.style.display = "inline";
        renderMath(input.textContent || "");
      };

      preview.addEventListener("click", () => {
        if (!editor.isEditable) return;
        showEdit();
      });

      input.addEventListener("blur", showPreview);

      input.addEventListener("input", () => {
        replaceNodeText(editor, getPos, input.textContent || "");
      });

      input.addEventListener("keydown", (e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          showPreview();
          editor.commands.focus();
        }
        if (e.key === "Enter") {
          e.preventDefault();
          showPreview();
          editor.commands.focus();
        }
      });

      // Start in preview mode
      input.style.display = "none";

      container.appendChild(preview);
      container.appendChild(input);

      // A new, empty formula opens ready to type its source.
      if (!latex && editor.isEditable) showEdit();

      return {
        dom: container,
        contentDOM: undefined,
        stopEvent: (event: Event) => keepsOwnEvents(input, event),
        update: (updatedNode) => {
          if (updatedNode.type.name !== this.name) return false;
          const newLatex = updatedNode.textContent;
          if (!isEditing) {
            // Undo and redo change the source from outside the field.
            if (input.textContent !== newLatex) input.textContent = newLatex;
            renderMath(newLatex);
          }
          return true;
        },
        destroy: () => {
          // Cleanup
        },
      };
    };
  },

  addInputRules() {
    return [];
  },

  addPasteRules() {
    return [
      skipMarked(nodePasteRule({
        // The same rule as opening a file (markdown.ts, mathInline): as in
        // Pandoc, the opening $ is followed by a non-space and the closing
        // one preceded by a non-space and not followed by a digit, so a price
        // like "5$ oggi e 10$ domani" stays text.
        find: /(?<![\\$])\$(?=[^\s$])([^$\n]*?[^\s\\])\$(?![\d$])/g,
        type: this.type,
        getAttributes: (match) => ({ latex: match[1] }),
        getContent: (attrs) =>
          attrs?.latex ? [{ type: "text", text: attrs.latex as string }] : [],
      }), ["code"]),
      // Bare LaTeX with no $ delimiters at all — happens when pasting text
      // copied via "copy all" from tools that strip the original $...$
      // wrapping but leave the raw TeX commands (\times, subscripts, ...).
      // Full equations (containing "=") are excluded here — MathBlock's own
      // paste rule promotes those to a centered display line instead.
      bareLatexPasteRule(this.type, (latex) => !isDisplayEquation(latex)),
    ];
  },
});
