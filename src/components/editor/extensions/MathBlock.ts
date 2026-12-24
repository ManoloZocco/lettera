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

export interface MathBlockOptions {
  HTMLAttributes: Record<string, unknown>;
}

declare module "@tiptap/core" {
  interface Commands<ReturnType> {
    mathBlock: {
      setMathBlock: () => ReturnType;
    };
  }
}

export const MathBlock = Node.create<MathBlockOptions>({
  name: "mathBlock",
  group: "block",
  content: "text*",
  marks: "",
  code: true,
  defining: true,

  addOptions() {
    return {
      HTMLAttributes: {
        class: "lettera-math-block",
      },
    };
  },

  parseHTML() {
    return [
      {
        tag: "div[data-type='math-block']",
      },
    ];
  },

  renderHTML({ HTMLAttributes }) {
    return [
      "div",
      mergeAttributes(this.options.HTMLAttributes, HTMLAttributes, {
        "data-type": "math-block",
      }),
      0,
    ];
  },

  addCommands() {
    return {
      setMathBlock:
        () =>
        ({ commands }) => {
          return commands.setNode(this.name);
        },
    };
  },

  addNodeView() {
    return ({ node, editor, getPos }) => {
      const container = document.createElement("div");
      container.classList.add("lettera-math-block");
      container.setAttribute("data-type", "math-block");

      const preview = document.createElement("div");
      preview.classList.add("lettera-math-preview");

      const input = document.createElement("pre");
      input.classList.add("lettera-math-input");
      input.setAttribute("contenteditable", "true");
      input.setAttribute("spellcheck", "false");

      const renderMath = async (latex: string) => {
        if (!latex.trim()) {
          preview.innerHTML =
            '<span class="lettera-math-placeholder">Enter LaTeX formula...</span>';
          preview.classList.add("is-empty");
          return;
        }
        try {
          const katex = await getKatex();
          preview.innerHTML = katex.renderToString(latex, {
            displayMode: true,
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
        input.focus();
      };

      const showPreview = () => {
        if (!isEditing) return;
        isEditing = false;
        container.classList.remove("is-editing");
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
          showPreview();
          editor.commands.focus();
        }
        if (e.key === "Enter" && !e.shiftKey) {
          e.preventDefault();
          showPreview();
          editor.commands.focus();
        }
      });

      // The stylesheet shows the preview or, with `is-editing`, the source.
      container.appendChild(preview);
      container.appendChild(input);

      // A new, empty formula opens ready to type its source.
      if (!latex && editor.isEditable) requestAnimationFrame(showEdit);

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
        find: /\$\$\s*\n?([\s\S]*?)\n?\s*\$\$/g,
        type: this.type,
        getAttributes: (match) => ({ latex: match[1]!.trim() }),
        getContent: (attrs) =>
          attrs?.latex ? [{ type: "text", text: attrs.latex as string }] : [],
      }), ["code"]),
      // Bare (undelimited) full equations — e.g. pasted "E = AD \times FE"
      // with no $$...$$ wrapping. Promoted to a centered display block,
      // matching how these read in the original source and in scientific
      // writing generally; inserting a block node mid-paragraph makes
      // ProseMirror split the surrounding text into its own paragraphs.
      bareLatexPasteRule(this.type, (latex) => isDisplayEquation(latex)),
    ];
  },

  addKeyboardShortcuts() {
    return {
      "Mod-Shift-m": () => this.editor.commands.setMathBlock(),
    };
  },
});
