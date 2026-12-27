import type { Editor } from "@tiptap/react";
import { NodeSelection } from "@tiptap/pm/state";
import { useEffect, useRef, useState, useCallback, useMemo, useReducer } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import {
  Bold,
  Italic,
  Underline,
  Strikethrough,
  Code,
  Highlighter,
  Link,
  Superscript,
  Subscript,
  Eraser,
  Pilcrow,
  Heading1,
  Heading2,
  Heading3,
  List,
  ListOrdered,
  CheckSquare,
  Quote,
  ChevronDown,
  AlignLeft,
  AlignCenter,
  AlignRight,
  AlignJustify,
  BookA,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { getThesaurusTarget } from "@/lib/thesaurus";
import { useAppStore } from "@/stores/app-store";
import { AnimatePresence, motion } from "@/lib/motion";
import { TurnIntoMenu } from "./TurnIntoMenu";
import { getCurrentBlockType } from "@/lib/turn-into";
import { Button } from "@/components/ui/Button";

interface BubbleToolbarProps {
  editor: Editor;
}

/**
 * Removes all inline marks from the current selection (or storedMarks if collapsed)
 * across the editor's schema, except for `link`. Leaves block nodes, node attributes,
 * and text alignment untouched.
 */
/* eslint-disable-next-line react-refresh/only-export-components */
export function clearInlineFormatting(editor: Editor): boolean {
  return editor
    .chain()
    .focus()
    .command(({ tr, state }) => {
      const { selection } = state;
      const { from, to, empty } = selection;

      for (const [name, markType] of Object.entries(editor.schema.marks)) {
        if (name === "link") continue;
        tr.removeMark(from, to, markType);
      }

      if (empty) {
        const currentMarks = state.storedMarks ?? selection.$from.marks();
        const linkMarks = currentMarks.filter((m) => m.type.name === "link");
        tr.setStoredMarks(linkMarks.length > 0 ? linkMarks : []);
      }

      return true;
    })
    .run();
}

/** If no text is selected: a picture, or a formula, has no bold and no alignment. */
function hasNoText({ state: { selection } }: Editor): boolean {
  return selection.empty || selection instanceof NodeSelection;
}

export function BubbleToolbar({ editor }: BubbleToolbarProps) {
  const { t } = useTranslation();
  const [, rerender] = useReducer((c: number) => c + 1, 0);
  const [visible, setVisible] = useState(false);

  // The active styles follow every transaction while the toolbar is shown.
  // Hidden, it renders nothing and does not listen: typing does not re-render
  // it, and showing it is a render of its own, with the state of that moment.
  useEffect(() => {
    if (!visible || editor.isDestroyed) return;
    editor.on("transaction", rerender);
    return () => {
      editor.off("transaction", rerender);
    };
  }, [editor, visible]);

  const [position, setPosition] = useState({ top: 0, left: 0 });
  const [showLinkInput, setShowLinkInput] = useState(false);
  const showLinkInputRef = useRef(false);
  const setShowLinkInputSync = useCallback((val: boolean) => {
    showLinkInputRef.current = val;
    setShowLinkInput(val);
  }, []);
  const [linkUrl, setLinkUrl] = useState("");
  const [toolbarSize, setToolbarSize] = useState({ width: 0, height: 0 });
  const [hoveredLink, setHoveredLink] = useState<HTMLAnchorElement | null>(null);
  const [linkRect, setLinkRect] = useState<DOMRect | null>(null);
  const [modifierPressed, setModifierPressed] = useState(false);
  const blurTimeoutRef = useRef<NodeJS.Timeout | null>(null);

  useEffect(() => {
    if (!hoveredLink) {
      setLinkRect(null);
      return;
    }

    const updateRect = () => {
      setLinkRect(hoveredLink.getBoundingClientRect());
    };

    updateRect();

    window.addEventListener("scroll", updateRect, { capture: true, passive: true });
    window.addEventListener("resize", updateRect, { passive: true });

    return () => {
      window.removeEventListener("scroll", updateRect, { capture: true });
      window.removeEventListener("resize", updateRect);
    };
  }, [hoveredLink]);

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      const isMac = navigator.platform.toUpperCase().indexOf("MAC") >= 0;
      const isMod = isMac ? e.metaKey : e.ctrlKey;
      if (isMod) {
        setModifierPressed(true);
      }
    };

    const handleKeyUp = (e: KeyboardEvent) => {
      const isMac = navigator.platform.toUpperCase().indexOf("MAC") >= 0;
      const isModKey = isMac ? e.key === "Meta" : e.key === "Control";
      if (isModKey || (!e.metaKey && !e.ctrlKey)) {
        setModifierPressed(false);
      }
    };

    const handleBlur = () => {
      setModifierPressed(false);
    };

    window.addEventListener("keydown", handleKeyDown, { capture: true });
    window.addEventListener("keyup", handleKeyUp, { capture: true });
    window.addEventListener("blur", handleBlur);

    return () => {
      window.removeEventListener("keydown", handleKeyDown, { capture: true });
      window.removeEventListener("keyup", handleKeyUp, { capture: true });
      window.removeEventListener("blur", handleBlur);
    };
  }, []);

  const toolbarRef = useRef<HTMLDivElement | null>(null);
  const observerRef = useRef<ResizeObserver | null>(null);
  const setToolbarRef = useCallback((node: HTMLDivElement | null) => {
    toolbarRef.current = node;
    if (observerRef.current) {
      observerRef.current.disconnect();
      observerRef.current = null;
    }
    if (node) {
      const observer = new ResizeObserver((entries) => {
        if (entries[0]) {
          const target = entries[0].target as HTMLElement;
          setToolbarSize({
            width: target.offsetWidth,
            height: target.offsetHeight,
          });
        }
      });
      observer.observe(node);
      observerRef.current = observer;
    }
  }, []);

  // Compute clamped position dynamically based on selection position and measured toolbar size.
  const EDGE_PADDING = 8; // px from viewport edge
  const clampedPosition = useMemo(() => {
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    const halfWidth = toolbarSize.width > 0 ? toolbarSize.width / 2 : 200;

    // Left coordinate of the toolbar (no longer using translateX(-50%))
    let clampedLeft = position.left - halfWidth;
    if (toolbarSize.width > 0) {
      if (clampedLeft < EDGE_PADDING) {
        clampedLeft = EDGE_PADDING;
      } else if (clampedLeft + toolbarSize.width > vw - EDGE_PADDING) {
        clampedLeft = vw - toolbarSize.width - EDGE_PADDING;
      }
    }

    // Clamp vertically: if the toolbar would go below the viewport, show it above the selection instead
    let clampedTop = position.top;
    if (toolbarSize.height > 0) {
      if (clampedTop + toolbarSize.height > vh - EDGE_PADDING) {
        clampedTop = position.top - 8 - toolbarSize.height - 8;
      }
      if (clampedTop < EDGE_PADDING) {
        clampedTop = EDGE_PADDING;
      }
    }

    return { top: clampedTop, left: clampedLeft };
  }, [position, toolbarSize]);
  // Tracks whether the current selection was initiated by mouse or keyboard
  const selectionSource = useRef<"mouse" | "keyboard" | "none">("none");
  // While a popover (e.g. Turn-into menu) inside the toolbar is open, the
  // editor blurs and selection updates can fire — both would normally hide
  // the toolbar. Pin it visible until the popover closes.
  const pinnedRef = useRef(false);

  const getEditorDom = useCallback(() => {
    if (editor.isDestroyed) return null;

    try {
      return editor.view.dom;
    } catch {
      return null;
    }
  }, [editor]);

  // Position for mouse selections: use DOM range bounding rect (accurate for mouse)
  const updatePositionMouse = useCallback(() => {
    const empty = hasNoText(editor);
    const isLink = editor.isActive("link");
    if (empty && !isLink) { if (!pinnedRef.current && !showLinkInputRef.current) setVisible(false); return; }

    const domSelection = window.getSelection();
    if (!domSelection || domSelection.rangeCount === 0) { if (!pinnedRef.current && !showLinkInputRef.current) setVisible(false); return; }

    let rect = domSelection.getRangeAt(0).getBoundingClientRect();
    if (rect.width === 0 && rect.height === 0) {
      if (isLink) {
        const linkElement = domSelection.anchorNode?.parentElement?.closest("a");
        if (linkElement) {
          rect = linkElement.getBoundingClientRect();
        } else {
          if (!pinnedRef.current && !showLinkInputRef.current) setVisible(false);
          return;
        }
      } else {
        if (!pinnedRef.current && !showLinkInputRef.current) setVisible(false);
        return;
      }
    }

    setVisible(true);
    setPosition({ top: rect.bottom + 8, left: rect.left + rect.width / 2 });
  }, [editor]);

  // Position for keyboard selections: use coordsAtPos on actual characters (not block rect)
  const updatePositionKeyboard = useCallback(() => {
    const { from, to } = editor.state.selection;
    const empty = hasNoText(editor);
    const isLink = editor.isActive("link");
    if (empty && !isLink) { if (!pinnedRef.current && !showLinkInputRef.current) setVisible(false); return; }

    try {
      // coordsAtPos(from) → viewport coords of first selected char
      // coordsAtPos(to, -1) → viewport coords of last selected char (bias -1 = look left of cursor)
      const startCoords = editor.view.coordsAtPos(from);
      const endCoords = editor.view.coordsAtPos(to, -1);
      const centerX = (startCoords.left + endCoords.right) / 2;
      const bottom = Math.max(startCoords.bottom, endCoords.bottom);
      setVisible(true);
      setPosition({ top: bottom + 8, left: centerX });
    } catch {
      if (!pinnedRef.current && !showLinkInputRef.current) setVisible(false);
    }
  }, [editor]);

  useEffect(() => {
    if (!showLinkInput) return;

    const handlePointerDown = (e: PointerEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest(".lettera-bubble-toolbar")) {
        return;
      }
      setShowLinkInputSync(false);
      setVisible(false);
    };

    const handleFocusIn = (e: FocusEvent) => {
      const target = e.target as HTMLElement;
      if (target.closest(".lettera-bubble-toolbar")) {
        return;
      }
      setShowLinkInputSync(false);
      setVisible(false);
    };

    document.addEventListener("pointerdown", handlePointerDown);
    document.addEventListener("focusin", handleFocusIn);
    return () => {
      document.removeEventListener("pointerdown", handlePointerDown);
      document.removeEventListener("focusin", handleFocusIn);
    };
  }, [showLinkInput, setShowLinkInputSync]);

  useEffect(() => {
    let dom: HTMLElement | null = null;

    // --- Mouse tracking ---
    const onMouseDown = () => { selectionSource.current = "mouse"; };
    const onMouseUp = () => {
      if (selectionSource.current === "mouse") {
        setTimeout(updatePositionMouse, 10);
      }
    };

    const onMouseMove = (e: MouseEvent) => {
      const target = e.target as HTMLElement;
      const linkElement = target.closest("a.lettera-link") || target.closest("a");
      if (linkElement) {
        setHoveredLink(linkElement as HTMLAnchorElement);
      } else {
        setHoveredLink(null);
      }
    };

    const onMouseLeave = () => {
      setHoveredLink(null);
    };

    const onClick = (e: MouseEvent) => {
      const target = e.target as HTMLElement;
      const linkElement = target.closest("a");
      if (linkElement) {
        const isMac = navigator.platform.toUpperCase().indexOf("MAC") >= 0;
        const isMod = isMac ? e.metaKey : e.ctrlKey;
        if (isMod) {
          e.preventDefault();
          e.stopPropagation();
          const url = linkElement.getAttribute("href") || "";
          if (url) {
            import("@tauri-apps/api/core").then(({ invoke }) => {
              invoke("open_external_url", { url }).catch((err) => {
                console.error("Failed to open URL:", err);
              });
            });
          }
        } else {
          e.preventDefault();
          const previousUrl = linkElement.getAttribute("href") ?? "";
          setLinkUrl(previousUrl);
          setShowLinkInputSync(true);
        }
      }
    };

    // --- Keyboard tracking ---
    // Keys that extend a selection (Shift+anything directional, Cmd+A)
    const isSelectionKey = (e: KeyboardEvent) =>
      (e.shiftKey && (
        e.key === "ArrowLeft" || e.key === "ArrowRight" ||
        e.key === "ArrowUp" || e.key === "ArrowDown" ||
        e.key === "Home" || e.key === "End" ||
        e.key === "PageUp" || e.key === "PageDown"
      )) ||
      ((e.metaKey || e.ctrlKey) && e.key === "a");

    // Keyboard routes to what the mouse does here: Alt+F10 moves the focus into
    // the toolbar, Mod+Enter follows the link under the cursor, Mod+Shift+K
    // opens the link field. Capture phase, so ProseMirror's own Mod+Enter
    // (a hard break) never sees them.
    const onShortcut = (e: KeyboardEvent) => {
      const isMac = navigator.platform.toUpperCase().indexOf("MAC") >= 0;
      const isMod = isMac ? e.metaKey : e.ctrlKey;
      if (e.altKey && e.key === "F10") {
        const first = toolbarRef.current?.querySelector<HTMLElement>("[data-toolbar-item]");
        if (first) {
          e.preventDefault();
          e.stopPropagation();
          first.focus();
        }
        return;
      }
      if (isMod && !e.shiftKey && !e.altKey && e.key === "Enter" && editor.isActive("link")) {
        const href = editor.getAttributes("link").href as string | undefined;
        if (href) {
          e.preventDefault();
          e.stopPropagation();
          import("@tauri-apps/api/core").then(({ invoke }) => {
            invoke("open_external_url", { url: href }).catch((err) => {
              console.error("Failed to open URL:", err);
            });
          });
        }
        return;
      }
      if (isMod && e.shiftKey && !e.altKey && e.key.toLowerCase() === "k") {
        e.preventDefault();
        e.stopPropagation();
        selectionSource.current = "keyboard";
        updatePositionKeyboard();
        setLinkUrl((editor.getAttributes("link").href as string | undefined) ?? "");
        setShowLinkInputSync(true);
        setVisible(true);
      }
    };

    const onKeyDown = (e: KeyboardEvent) => {
      if (isSelectionKey(e)) {
        selectionSource.current = "keyboard";
      } else if (!e.shiftKey) {
        // Any non-shift key resets source; selection will be empty → toolbar hides via selectionUpdate
        selectionSource.current = "none";
      }
    };

    // Fallback: Cmd+A may be caught at document level before reaching the editor DOM
    const onDocKeyDown = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key === "a") {
        // Only act if the editor has focus
        if (dom && (dom.contains(document.activeElement) || document.activeElement === dom)) {
          selectionSource.current = "keyboard";
        }
      }
    };

    const detachDomListeners = () => {
      if (!dom) return;
      dom.removeEventListener("mousedown", onMouseDown);
      dom.removeEventListener("mouseup", onMouseUp);
      dom.removeEventListener("keydown", onKeyDown);
      dom.removeEventListener("keydown", onShortcut, true);
      dom.removeEventListener("mousemove", onMouseMove);
      dom.removeEventListener("mouseleave", onMouseLeave);
      dom.removeEventListener("click", onClick);
      document.removeEventListener("keydown", onDocKeyDown);
      dom = null;
    };

    const attachDomListeners = () => {
      const nextDom = getEditorDom();
      if (!nextDom || nextDom === dom) return;

      detachDomListeners();
      dom = nextDom;
      dom.addEventListener("mousedown", onMouseDown);
      dom.addEventListener("mouseup", onMouseUp);
      dom.addEventListener("keydown", onKeyDown);
      dom.addEventListener("keydown", onShortcut, true);
      dom.addEventListener("mousemove", onMouseMove);
      dom.addEventListener("mouseleave", onMouseLeave);
      dom.addEventListener("click", onClick);
      document.addEventListener("keydown", onDocKeyDown);
    };

    const onSelectionUpdate = () => {
      // While pinned, the popover may be moving the selection (e.g. when
      // turnInto runs). Don't recompute position from the selection — it
      // would point at the converted block and could collapse the toolbar.
      if (pinnedRef.current) return;

      const { empty } = editor.state.selection;
      const isLink = editor.isActive("link");

      // Cursor inside a link with no selection: show toolbar at link position.
      // Link editor opens only via explicit click (handled in onClick).
      if (empty && isLink) {
        if (!showLinkInputRef.current) {
          if (selectionSource.current === "mouse") updatePositionMouse();
          else updatePositionKeyboard();
        }
        return;
      }

      if (showLinkInputRef.current) return;
 
      if (selectionSource.current === "mouse") updatePositionMouse();
      else if (selectionSource.current === "keyboard") updatePositionKeyboard();
      else {
        // Source unknown (e.g. Cmd+A intercepted before keydown fires) —
        // if there's a non-empty selection, treat it as keyboard.
        if (empty && !isLink) setVisible(false);
        else updatePositionKeyboard();
      }
    };
 
    const onBlur = () => {
      if (blurTimeoutRef.current) clearTimeout(blurTimeoutRef.current);
      blurTimeoutRef.current = setTimeout(() => {
        if (pinnedRef.current || showLinkInputRef.current) return;
        if (!toolbarRef.current?.contains(document.activeElement)) {
          setVisible(false);
          setShowLinkInputSync(false);
          selectionSource.current = "none";
        }
      }, 150);
    };
 
    const onEditorUnmount = () => {
      if (blurTimeoutRef.current) clearTimeout(blurTimeoutRef.current);
      detachDomListeners();
      setVisible(false);
      setShowLinkInputSync(false);
      selectionSource.current = "none";
    };
 
    attachDomListeners();
    editor.on("mount", attachDomListeners);
    editor.on("unmount", onEditorUnmount);
    editor.on("selectionUpdate", onSelectionUpdate);
    editor.on("blur", onBlur);
 
    return () => {
      if (blurTimeoutRef.current) clearTimeout(blurTimeoutRef.current);
      detachDomListeners();
      editor.off("mount", attachDomListeners);
      editor.off("unmount", onEditorUnmount);
      editor.off("selectionUpdate", onSelectionUpdate);
      editor.off("blur", onBlur);
    };
  }, [editor, getEditorDom, updatePositionMouse, updatePositionKeyboard, setShowLinkInputSync]);

  const handleSetLink = () => {
    if (linkUrl.trim()) {
      editor
        .chain()
        .focus()
        .extendMarkRange("link")
        .setLink({ href: linkUrl.trim() })
        .run();
    } else {
      editor.chain().focus().extendMarkRange("link").unsetLink().run();
    }
    setShowLinkInputSync(false);
    setLinkUrl("");
  };

  // Arrow keys move between the toolbar's controls; Esc gives the focus back to the text.
  const handleToolbarKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      editor.commands.focus();
      return;
    }
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(e.key)) return;
    const items = Array.from(e.currentTarget.querySelectorAll<HTMLElement>("[data-toolbar-item]"));
    const index = items.indexOf(document.activeElement as HTMLElement);
    if (index === -1) return;
    e.preventDefault();
    const next =
      e.key === "Home"
        ? 0
        : e.key === "End"
          ? items.length - 1
          : (index + (e.key === "ArrowRight" ? 1 : -1) + items.length) % items.length;
    items[next]?.focus();
  };

  // Platform form of a shortcut for aria-keyshortcuts, e.g. "Meta+B" or "Control+B".
  const modName = navigator.platform.toUpperCase().includes("MAC") ? "Meta" : "Control";
  const buttons = [
    {
      icon: Bold,
      action: () => editor.chain().focus().toggleBold().run(),
      isActive: editor.isActive("bold"),
      title: t("toolbar.bold"),
      keys: "B",
    },
    {
      icon: Italic,
      action: () => editor.chain().focus().toggleItalic().run(),
      isActive: editor.isActive("italic"),
      title: t("toolbar.italic"),
      keys: "I",
    },
    {
      icon: Underline,
      action: () => editor.chain().focus().toggleUnderline().run(),
      isActive: editor.isActive("underline"),
      title: t("toolbar.underline"),
      keys: "U",
    },
    {
      icon: Strikethrough,
      action: () => editor.chain().focus().toggleStrike().run(),
      isActive: editor.isActive("strike"),
      title: t("toolbar.strikethrough"),
      keys: "Shift+S",
    },
    {
      icon: Code,
      action: () => editor.chain().focus().toggleCode().run(),
      isActive: editor.isActive("code"),
      title: t("toolbar.code"),
      keys: "E",
    },
    {
      icon: Highlighter,
      action: () => editor.chain().focus().toggleHighlight().run(),
      isActive: editor.isActive("highlight"),
      title: t("toolbar.highlight"),
      keys: "Shift+H",
    },
    { type: "separator" as const },
    { type: "turnInto" as const },
    { type: "separator" as const },
    {
      icon: AlignLeft,
      action: () => editor.chain().focus().setTextAlign("left").run(),
      isActive: editor.isActive({ textAlign: "left" }),
      title: t("toolbar.alignLeft", "Align left"),
    },
    {
      icon: AlignCenter,
      action: () => editor.chain().focus().setTextAlign("center").run(),
      isActive: editor.isActive({ textAlign: "center" }),
      title: t("toolbar.alignCenter", "Align center"),
    },
    {
      icon: AlignRight,
      action: () => editor.chain().focus().setTextAlign("right").run(),
      isActive: editor.isActive({ textAlign: "right" }),
      title: t("toolbar.alignRight", "Align right"),
    },
    {
      icon: AlignJustify,
      action: () => editor.chain().focus().setTextAlign("justify").run(),
      isActive: editor.isActive({ textAlign: "justify" }),
      title: t("toolbar.alignJustify", "Justify"),
    },
    { type: "separator" as const },
    {
      icon: Superscript,
      action: () => editor.chain().focus().toggleSuperscript().run(),
      isActive: editor.isActive("superscript"),
      title: t("toolbar.superscript"),
    },
    {
      icon: Subscript,
      action: () => editor.chain().focus().toggleSubscript().run(),
      isActive: editor.isActive("subscript"),
      title: t("toolbar.subscript"),
    },
    {
      icon: Eraser,
      action: () => clearInlineFormatting(editor),
      title: t("toolbar.clearFormatting"),
    },
    {
      icon: Link,
      action: () => {
        const previousUrl = editor.getAttributes("link").href ?? "";
        setLinkUrl(previousUrl);
        setShowLinkInputSync(true);
      },
      isActive: editor.isActive("link"),
      title: t("toolbar.link"),
      keys: "Shift+K",
    },
    // Only when the selection is something the thesaurus can look up.
    ...(getThesaurusTarget(editor.state, null)
      ? [
          { type: "separator" as const },
          {
            icon: BookA,
            action: () => useAppStore.getState().requestThesaurus(),
            title: t("toolbar.thesaurus"),
            keys: "Shift+T",
          },
        ]
      : []),
  ];

  const isMac = navigator.platform.toUpperCase().indexOf("MAC") >= 0;
  const helperText = isMac ? t("toolbar.link.hintMac") : t("toolbar.link.hintOther");
  const tooltipText = modifierPressed ? t("toolbar.link.hintActive") : helperText;

  return (
    <>
      {createPortal(
        <AnimatePresence>
          {hoveredLink && linkRect && (
            <motion.div
              key="link-tooltip"
              initial={{ opacity: 0, y: 4, scale: 0.95 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 4, scale: 0.95 }}
              transition={{ duration: 0.1 }}
              className={cn(
                "fixed z-[calc(var(--z-floating)+10)] pointer-events-none select-none text-caption font-medium tracking-wide whitespace-nowrap",
                modifierPressed
                  ? "px-2 py-0.5 rounded-sm shadow-sm bg-foreground text-background border border-border/20"
                  : "text-primary px-1 py-0.5 drop-shadow-xs"
              )}
              style={{
                top: `${linkRect.top - 24}px`,
                left: `${linkRect.left + linkRect.width / 2}px`,
                // Not in `transform`: the animation writes its own there.
                x: "-50%",
              }}
            >
              {tooltipText}
            </motion.div>
          )}
        </AnimatePresence>,
        document.body
      )}
      {createPortal(
        <AnimatePresence>
          {visible && (
            <motion.div
              ref={setToolbarRef}
              role="toolbar"
              aria-label={t("toolbar.label")}
              onKeyDown={handleToolbarKeyDown}
              initial={{ opacity: 0, y: 4, scale: 0.95 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 4, scale: 0.95 }}
              transition={{ duration: 0.12 }}
              className="lettera-bubble-toolbar fixed z-(--z-floating) flex items-center gap-0.5 rounded-lg border border-border p-1"
              style={{
                top: `${clampedPosition.top}px`,
                left: `${clampedPosition.left}px`,
                visibility: toolbarSize.width > 0 ? "visible" : "hidden",
                backgroundColor: "color-mix(in srgb, var(--background) 95%, transparent)",
                backdropFilter: "blur(12px)",
                WebkitBackdropFilter: "blur(12px)",
                boxShadow: "var(--shadow-deep)",
              }}
            >
              {showLinkInput ? (
                <div className="flex items-center gap-1 px-1">
                  <input
                    type="url"
                    value={linkUrl}
                    onChange={(e) => setLinkUrl(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") handleSetLink();
                      if (e.key === "Escape") {
                        setShowLinkInputSync(false);
                        setLinkUrl("");
                      }
                    }}
                    placeholder="https://..."
                    aria-label={t("toolbar.linkUrl")}
                    className="h-6 w-48 px-2 text-xs rounded-sm border border-control bg-secondary text-foreground outline-hidden focus:border-primary"
                    // eslint-disable-next-line jsx-a11y/no-autofocus -- the link field opens on the user's own action
                    autoFocus
                  />
                  <Button variant="primary" size="sm"
                    onClick={handleSetLink}
                    className="text-xs"
                  >
                    {t("common.set")}
                  </Button>
                </div>
              ) : (
                buttons.map((btn, i) => {
                  if ("type" in btn && btn.type === "separator") {
                    return (
                      <div
                        key={`sep-${i}`}
                        className="w-px h-5 bg-border mx-0.5"
                      />
                    );
                  }
                  if ("type" in btn && btn.type === "turnInto") {
                    return (
                      <TurnIntoTrigger
                        key="turn-into"
                        editor={editor}
                        onOpenChange={(open) => { pinnedRef.current = open; }}
                      />
                    );
                  }
                  const b = btn as {
                    icon: React.ElementType;
                    action: () => void;
                    /** Absent on a plain action: it has no on/off state to report. */
                    isActive?: boolean;
                    title: string;
                    keys?: string;
                  };
                  return (
                    <button
                      key={b.title}
                      type="button"
                      data-toolbar-item
                      tabIndex={-1}
                      // Keeps the selection: pressing the button must not take the focus from the text.
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={b.action}
                      aria-pressed={b.isActive}
                      aria-label={b.title}
                      aria-keyshortcuts={b.keys ? `${modName}+${b.keys}` : undefined}
                      title={b.title}
                      className={cn(
                        "p-1.5 rounded-md transition-colors",
                        b.isActive
                          ? "bg-primary/10 text-primary"
                          : "text-muted-foreground hover:bg-foreground/5 hover:text-foreground"
                      )}
                    >
                      <b.icon size={14} aria-hidden="true" />
                    </button>
                  );
                })
              )}
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}

/** Compact "Turn into" trigger for the bubble toolbar.
 *
 * Shows the icon for the current block type plus a chevron, opening the
 * shared TurnIntoMenu. preventDefault on mousedown is critical: without it,
 * pressing the button would steal focus from the editor and collapse the
 * selection before the menu has a chance to act on it. */
function TurnIntoTrigger({
  editor,
  onOpenChange,
}: { editor: Editor; onOpenChange?: (open: boolean) => void }) {
  const { t } = useTranslation();
  // No subscription of its own: it renders inside BubbleToolbar, which re-renders on every transaction.
  const current = editor.isDestroyed
    ? { kind: "paragraph" as const }
    : getCurrentBlockType(editor);

  const Icon = (() => {
    switch (current.kind) {
      case "heading":     return current.level === 1 ? Heading1 : current.level === 2 ? Heading2 : Heading3;
      case "bulletList":  return List;
      case "orderedList": return ListOrdered;
      case "taskList":    return CheckSquare;
      case "blockquote":  return Quote;
      case "codeBlock":   return Code;
      default:            return Pilcrow;
    }
  })();

  return (
    <TurnIntoMenu
      editor={editor}
      side="bottom"
      align="center"
      onOpenChange={onOpenChange}
      trigger={
        <button
          type="button"
          data-toolbar-item
          tabIndex={-1}
          aria-label={t("turnInto.label", "Turn into")}
          onMouseDown={(e) => e.preventDefault()}
          title={t("turnInto.label", "Turn into")}
          className={cn(
            "flex items-center gap-0.5 px-1.5 py-1 rounded-md transition-colors",
            "text-muted-foreground hover:bg-foreground/5 hover:text-foreground",
            "data-[state=open]:bg-foreground/8 data-[state=open]:text-foreground",
          )}
        >
          <Icon size={14} aria-hidden="true" />
          <ChevronDown size={10} aria-hidden="true" />
        </button>
      }
    />
  );
}
