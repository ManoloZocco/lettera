import type { KeyboardShortcutCommand } from "@tiptap/core";
import { CodeBlock } from "@tiptap/extension-code-block";
import i18n from "@/i18n";
import { CodeHighlightPlugin } from "./code-highlight";

export const CodeBlockWithCopy = CodeBlock.extend({
  /**
   * Tab with a selection that goes on past the block does nothing: the
   * original one replaced it all with code, paragraphs included.
   */
  addKeyboardShortcuts() {
    const keys = this.parent?.() ?? {};
    const withinBlock = (run?: KeyboardShortcutCommand): KeyboardShortcutCommand => (props) => {
      const { $from, $to } = this.editor.state.selection;
      return ($from.parent.type === this.type && !$from.sameParent($to)) || (run?.(props) ?? false);
    };
    return { ...keys, Tab: withinBlock(keys.Tab), "Shift-Tab": withinBlock(keys["Shift-Tab"]) };
  },

  addProseMirrorPlugins() {
    return [
      ...(this.parent?.() ?? []),
      CodeHighlightPlugin({ name: this.name, defaultLanguage: this.options.defaultLanguage ?? null }),
    ];
  },

  addNodeView() {
    return ({ node, HTMLAttributes }) => {
      const container = document.createElement("div");
      container.classList.add("lettera-code-block-container");
      container.style.position = "relative";

      const button = document.createElement("button");
      button.className = "copy-code-button";
      button.type = "button";
      button.setAttribute("contenteditable", "false");
      button.setAttribute("aria-label", i18n.t("code.copy"));
      button.title = i18n.t("code.copy");

      // Announces the copy to a screen reader; the icon swap alone says nothing.
      const status = document.createElement("span");
      status.className = "sr-only";
      status.setAttribute("role", "status");
      status.setAttribute("contenteditable", "false");
      
      // Default icon: copy
      button.innerHTML = `
        <svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-copy" aria-hidden="true"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>
      `;

      button.addEventListener("click", async () => {
        const text = node.textContent;
        try {
          await navigator.clipboard.writeText(text);
          
          // Check icon
          button.innerHTML = `
            <svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-check" aria-hidden="true"><path d="M20 6 9 17l-5-5"/></svg>
          `;
          button.classList.add("copied");
          status.textContent = i18n.t("code.copied");
          
          setTimeout(() => {
            button.innerHTML = `
              <svg xmlns="http://www.w3.org/2000/svg" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" class="lucide lucide-copy" aria-hidden="true"><rect width="14" height="14" x="8" y="8" rx="2" ry="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/></svg>
            `;
            button.classList.remove("copied");
            status.textContent = "";
          }, 2000);
        } catch (err) {
          console.error("Failed to copy code block content: ", err);
        }
      });

      const pre = document.createElement("pre");
      Object.entries(HTMLAttributes).forEach(([key, val]) => {
        pre.setAttribute(key, val);
      });
      pre.classList.add("lettera-code-block");

      const code = document.createElement("code");
      if (node.attrs.language) {
        code.classList.add(`language-${node.attrs.language}`);
      }

      pre.appendChild(code);
      container.appendChild(button);
      container.appendChild(status);
      container.appendChild(pre);

      return {
        dom: container,
        contentDOM: code,
        update: (updatedNode) => {
          if (updatedNode.type.name !== this.name) return false;
          
          // Update language class on code element if it changed
          if (updatedNode.attrs.language !== node.attrs.language) {
            code.className = "";
            if (updatedNode.attrs.language) {
              code.classList.add(`language-${updatedNode.attrs.language}`);
            }
          }
          return true;
        },
      };
    };
  },
});
