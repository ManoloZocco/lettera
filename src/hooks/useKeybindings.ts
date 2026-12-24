import { useEffect } from "react";
import { useAppStore } from "@/stores/app-store";
import { ACTIONS, resolveKeybindings, eventToKeyCombo, isHandledByNativeMenu } from "@/lib/keybindings";
import type { ActionId } from "@/lib/keybindings";
import { isTauriDesktop } from "@/lib/tauri";
import type { Editor } from "@tiptap/react";

interface UseKeybindingsOptions {
  editor: Editor | null;
  onAction: (actionId: ActionId, e: KeyboardEvent) => void;
  /**
   * Whether this editor takes keys now. One that doesn't leaves them alone, so
   * the editor of the active pane, or the native menu, still gets them.
   */
  isActive?: () => boolean;
}

/**
 * Listens for keydown events and dispatches actions based on the
 * user's keybinding configuration. Replaces all hardcoded shortcut handlers.
 */
export function useKeybindings({ editor, onAction, isActive }: UseKeybindingsOptions) {
  const keybindings = useAppStore((s) => s.keybindings);

  useEffect(() => {
    if (!editor) return;

    const resolved = resolveKeybindings(keybindings);

    const handleKeyDown = (e: KeyboardEvent) => {
      // Skip if user is in an input/textarea (e.g. settings dialog)
      const target = e.target as HTMLElement;
      if (
        target.tagName === "INPUT" ||
        target.tagName === "TEXTAREA" ||
        target.tagName === "SELECT"
      ) {
        return;
      }

      // Something closer to the target already handled this key: typically
      // the editor's own keymap (Mod+B, Mod+Z, Mod+Shift+S…). Acting on it
      // again would undo the first toggle.
      if (e.defaultPrevented) return;
      if (isActive && !isActive()) return;

      // Compute once per event, compare by string equality
      const pressed = eventToKeyCombo(e);
      if (!pressed) return;

      for (const [actionId, combo] of Object.entries(resolved)) {
        if (combo && pressed === combo) {
          // On desktop the native menu accelerator runs the action for its
          // default combo; only a remapped combo is ours to handle. The key
          // must not be prevented then: WKWebView hands the menu only the
          // key equivalents the page left alone.
          if (isTauriDesktop() && isHandledByNativeMenu(actionId as ActionId, combo)) return;
          e.preventDefault();
          onAction(actionId as ActionId, e);
          return;
        }
      }
    };

    // The editor's own keymap knows only the first keys and comes before the
    // listener above: with Bold and the palette exchanged, Mod+B would still be
    // bold. What the user changed is looked at before the editor.
    const handleChanged = (e: KeyboardEvent) => {
      if (!(e.target as HTMLElement).closest?.(".ProseMirror")) return;
      if (isActive && !isActive()) return;
      const pressed = eventToKeyCombo(e);
      if (!pressed) return;
      const inMenu = (id: ActionId) => isTauriDesktop() && isHandledByNativeMenu(id, pressed);
      const mine = ACTIONS.find(({ id }) => id in keybindings && resolved[id] === pressed && !inMenu(id));
      const isFreed =
        !Object.values(resolved).includes(pressed) &&
        ACTIONS.some(({ id, defaultKey }) => defaultKey === pressed && !inMenu(id));
      if (!mine && !isFreed) return;
      e.preventDefault();
      e.stopPropagation();
      if (mine) onAction(mine.id, e);
    };

    window.addEventListener("keydown", handleKeyDown);
    window.addEventListener("keydown", handleChanged, true);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      window.removeEventListener("keydown", handleChanged, true);
    };
  }, [editor, keybindings, onAction, isActive]);
}
