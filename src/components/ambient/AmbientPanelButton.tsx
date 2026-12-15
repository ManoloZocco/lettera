import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { AnimatePresence, motion } from "@/lib/motion";
import { AudioLines } from "lucide-react";
import { cn } from "@/lib/utils";
import { STATUS_ITEM } from "@/components/editor/status-chrome";
import { anchorAbove } from "@/lib/anchor";
import { useAppStore } from "@/stores/app-store";
import { AmbientMixer } from "./AmbientMixer";

/**
 * The status bar's way into the ambient mixer: a button that shows how many
 * sounds are playing, and opens the mixer in a panel above it.
 *
 * The panel is portalled to the body and placed with `anchorAbove`: the
 * status bar scrolls horizontally, and a panel inside it would be clipped. It sits on the dialog layer so the dialog that names a
 * mix (raised layer) lands above it, while menus (popover layer) stay on top.
 */
const PANEL_WIDTH = 320;

export function AmbientPanelButton() {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const [position, setPosition] = useState<{ bottom: number; left: number } | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  const playing = useAppStore((s) => s.settings.ambientPlaying);
  const activeCount = useAppStore((s) => Object.values(s.settings.ambientMix).filter((c) => c.on).length);
  const sounding = playing && activeCount > 0;

  const place = useCallback(() => {
    const rect = buttonRef.current?.getBoundingClientRect();
    if (!rect) return;
    setPosition(anchorAbove(rect, PANEL_WIDTH, { width: window.innerWidth, height: window.innerHeight }, "right"));
  }, []);

  useEffect(() => {
    if (!open) return;
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [open, place]);

  const toggle = () => {
    if (!open) place();
    setOpen(!open);
  };

  // A dialog takes the focus when it opens: here, the play/pause button. Only
  // then: a later resize moves the panel, not the focus.
  useEffect(() => {
    if (open) panelRef.current?.querySelector<HTMLElement>("button")?.focus();
  }, [open]);

  const close = useCallback((returnFocus: boolean) => {
    setOpen(false);
    if (returnFocus) buttonRef.current?.focus();
  }, []);

  // A menu or the save dialog opened from the panel lives in its own portal:
  // clicks and Escape there belong to it, not to the panel.
  const somethingAbove = () =>
    !!document.querySelector("[data-radix-popper-content-wrapper]") ||
    [...document.querySelectorAll('[role="dialog"][data-state="open"]')].some((d) => d !== panelRef.current);

  useEffect(() => {
    if (!open) return;
    const onPointer = (e: MouseEvent) => {
      const target = e.target as Node;
      if (panelRef.current?.contains(target) || buttonRef.current?.contains(target) || somethingAbove()) return;
      close(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || somethingAbove()) return;
      e.stopPropagation();
      close(true);
    };
    document.addEventListener("mousedown", onPointer);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("mousedown", onPointer);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [open, close]);

  return (
    <>
      <button
        ref={buttonRef}
        type="button"
        onClick={toggle}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={sounding ? `${t("ambient.title")}, ${t("ambient.activeCount", { count: activeCount })}` : t("ambient.title")}
        title={t("ambient.openMixer")}
        className={cn(
          "flex items-center gap-1.5 transition-colors",
          STATUS_ITEM,
          sounding
            ? "text-primary bg-primary/5 hover:bg-primary/10"
            : "text-muted-foreground hover:text-foreground hover:bg-foreground/5",
        )}
      >
        <AudioLines size={10} aria-hidden="true" />
        <span className="font-medium">{t("ambient.statusButton")}</span>
        {sounding && <span className="tabular-nums border-l border-current pl-1.5">{activeCount}</span>}
      </button>

      {createPortal(
        <AnimatePresence>
          {open && position && (
            <motion.div
              ref={panelRef}
              role="dialog"
              aria-label={t("ambient.title")}
              initial={{ opacity: 0, y: 4, scale: 0.98 }}
              animate={{ opacity: 1, y: 0, scale: 1 }}
              exit={{ opacity: 0, y: 4, scale: 0.98 }}
              transition={{ duration: 0.12 }}
              style={{ bottom: position.bottom, left: position.left, width: PANEL_WIDTH }}
              className="fixed z-(--z-dialog) max-w-[calc(100vw-16px)] max-h-[min(36rem,calc(100vh-6rem))] overflow-y-auto scrollbar-auto-hide rounded-lg border border-border bg-background p-4 shadow-lg"
            >
              <h2 className="mb-3 text-xs font-medium uppercase tracking-wider text-muted-foreground">
                {t("ambient.title")}
              </h2>
              <AmbientMixer context="panel" />
            </motion.div>
          )}
        </AnimatePresence>,
        document.body,
      )}
    </>
  );
}
