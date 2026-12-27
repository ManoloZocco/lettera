import { useState, useRef, useEffect, useId } from "react";
import { useTranslation } from "react-i18next";
import { motion, AnimatePresence } from "@/lib/motion";
import { Download, Check } from "lucide-react";
import { cn } from "@/lib/utils";
import type { ExportOptions, ExportFormat, ExportResolution } from "./types";
import { Slider } from "@/components/ui/Slider";
import { Button } from "@/components/ui/Button";

interface CardExportPopoverProps {
  options: ExportOptions;
  onChange: (options: ExportOptions) => void;
  onExport: () => void;
  isExporting: boolean;
}

export function CardExportPopover({ options, onChange, onExport, isExporting }: CardExportPopoverProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const panelId = useId();

  useEffect(() => {
    if (!open) return;
    function handleClick(e: MouseEvent) {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    // Esc closes the popover and gives the focus back to its button.
    function handleKey(e: KeyboardEvent) {
      if (e.key === "Escape") {
        e.stopPropagation();
        setOpen(false);
        buttonRef.current?.focus();
      }
    }
    document.addEventListener("mousedown", handleClick);
    document.addEventListener("keydown", handleKey, true);
    return () => {
      document.removeEventListener("mousedown", handleClick);
      document.removeEventListener("keydown", handleKey, true);
    };
  }, [open]);

  return (
    <div ref={ref} className="relative z-(--z-popover)">
      <button
        ref={buttonRef}
        onClick={() => setOpen(!open)}
        disabled={isExporting}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-controls={open ? panelId : undefined}
        className={cn(
          "flex items-center gap-1.5 px-3 py-1.5 text-xs text-primary-foreground rounded-md border cursor-pointer transition-colors font-medium",
          open || isExporting
            ? "bg-primary/80 border-primary/80"
            : "bg-primary border-primary hover:bg-primary/90"
        )}
      >
        <Download size={14} aria-hidden="true" />
        {isExporting ? t("cardMode.exporting", "Exporting...") : t("cardMode.exportButton", "Export")}
      </button>

      <AnimatePresence>
        {open && (
          <motion.div
            id={panelId}
            role="dialog"
            aria-label={t("cardMode.exportButton", "Export")}
            initial={{ opacity: 0, y: 4, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 4, scale: 0.98 }}
            transition={{ duration: 0.15 }}
            className="absolute top-full right-0 mt-2 w-64 bg-popover border border-border rounded-lg shadow-xl overflow-hidden p-3 space-y-4"
          >
            {/* Format */}
            <div className="space-y-1.5">
              <span className="text-xs text-muted-foreground">{t("cardSettings.exportFormat", "Format")}</span>
              <div role="group" aria-label={t("cardSettings.exportFormat", "Format")} className="flex bg-foreground/5 rounded-sm p-0.5">
                {(["png", "jpeg", "pdf"] as ExportFormat[]).map((fmt) => (
                  <button
                    key={fmt}
                    onClick={() => onChange({ ...options, format: fmt })}
                    aria-pressed={options.format === fmt}
                    className={cn(
                      "flex-1 px-2.5 py-1.5 text-xs rounded-sm transition-colors uppercase",
                      options.format === fmt
                        ? "bg-primary text-primary-foreground font-medium shadow-sm"
                        : "text-muted-foreground hover:text-foreground"
                    )}
                  >
                    {fmt}
                  </button>
                ))}
              </div>
            </div>

            {/* JPEG Quality */}
            {options.format === "jpeg" && (
              <div className="space-y-1.5">
                <span className="text-xs text-muted-foreground">{t("cardSettings.quality", "Quality")}</span>
                <div className="flex items-center gap-3">
                  <Slider
                    min={0.1}
                    max={1}
                    step={0.1}
                    value={options.jpegQuality}
                    label={t("cardSettings.quality", "Quality")}
                    valueText={`${Math.round(options.jpegQuality * 100)}%`}
                    onChange={(value) => onChange({ ...options, jpegQuality: value })}
                    className="flex-1"
                  />
                  <span className="text-xs text-muted-foreground tabular-nums w-8 text-right">
                    {Math.round(options.jpegQuality * 100)}%
                  </span>
                </div>
              </div>
            )}

            {/* Resolution: a PDF has none */}
            {options.format !== "pdf" && (
              <div className="space-y-1.5">
                <span className="text-xs text-muted-foreground">{t("cardSettings.resolution", "Resolution")}</span>
                <div role="group" aria-label={t("cardSettings.resolution", "Resolution")} className="flex bg-foreground/5 rounded-sm p-0.5">
                  {(["1x", "2x"] as ExportResolution[]).map((res) => (
                    <button
                      key={res}
                      onClick={() => onChange({ ...options, resolution: res })}
                      aria-pressed={options.resolution === res}
                      className={cn(
                        "flex-1 px-2.5 py-1.5 text-xs rounded-sm transition-colors",
                        options.resolution === res
                          ? "bg-primary text-primary-foreground font-medium shadow-sm"
                          : "text-muted-foreground hover:text-foreground"
                      )}
                    >
                      {res}
                    </button>
                  ))}
                </div>
              </div>
            )}

            {/* Scope */}
            <div className="space-y-1.5">
              <span className="text-xs text-muted-foreground">{t("cardSettings.scope", "Scope")}</span>
              <div role="group" aria-label={t("cardSettings.scope", "Scope")} className="flex bg-foreground/5 rounded-sm p-0.5">
                {[
                  { value: "current" as const, label: t("cardSettings.current", "Current") },
                  { value: "all" as const, label: t("cardSettings.all", "All") },
                ].map((opt) => (
                  <button
                    key={opt.value}
                    onClick={() => onChange({ ...options, scope: opt.value })}
                    aria-pressed={options.scope === opt.value}
                    className={cn(
                      "flex-1 px-2.5 py-1.5 text-xs rounded-sm transition-colors",
                      options.scope === opt.value
                        ? "bg-primary text-primary-foreground font-medium shadow-sm"
                        : "text-muted-foreground hover:text-foreground"
                    )}
                  >
                    {opt.label}
                  </button>
                ))}
              </div>
            </div>

            {/* ZIP option */}
            {options.scope === "all" && options.format !== "pdf" && (
              <div className="flex items-center justify-between pt-1">
                <span className="text-xs text-muted-foreground">{t("cardSettings.zip", "ZIP archive")}</span>
                <button
                  role="checkbox"
                  aria-checked={options.zip}
                  aria-label={t("cardSettings.zip", "ZIP archive")}
                  onClick={() => onChange({ ...options, zip: !options.zip })}
                  className={cn(
                    "w-6 h-6 rounded-sm border transition-colors flex items-center justify-center",
                    options.zip
                      ? "bg-primary border-primary"
                      : "border-foreground/40 bg-foreground/5 hover:border-foreground/60"
                  )}
                >
                  {options.zip && <Check size={12} aria-hidden="true" className="text-primary-foreground" />}
                </button>
              </div>
            )}

            <div className="pt-2">
              <Button variant="primary" size="md"
                onClick={() => {
                  setOpen(false);
                  onExport();
                }}
                className="w-full gap-1.5 py-2 text-xs font-medium"
                style={{ boxShadow: "0 2px 10px rgba(0,0,0,0.1)" }}
              >
                <Download size={14} aria-hidden="true" />
                {t("cardMode.exportConfirm", "Export Now")}
              </Button>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
