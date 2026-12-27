import { useState, useRef, useEffect } from "react";
import { useTranslation } from "react-i18next";
import { motion, AnimatePresence } from "@/lib/motion";
import { Check } from "lucide-react";
import { cn } from "@/lib/utils";

const PRESET_COLORS = [
  "#ffffff", "#f8fafc", "#f1f5f9", "#e2e8f0", "#cbd5e1", "#94a3b8",
  "#000000", "#0f172a", "#1e293b", "#334155", "#475569", "#64748b",
  "#ef4444", "#f97316", "#f59e0b", "#84cc16", "#22c55e", "#10b981",
  "#06b6d4", "#0ea5e9", "#3b82f6", "#6366f1", "#8b5cf6", "#d946ef",
  "#f43f5e", "#e11d48", "#ea580c", "#d97706", "#65a30d", "#16a34a",
];

interface ColorPickerProps {
  value: string;
  onChange: (color: string) => void;
  className?: string;
  /** What the color is for ("Background", "From"): becomes part of the button's name. */
  label?: string;
}

/**
 * A swatch that opens a panel of colors. The panel starts where the nearest
 * positioned ancestor does: in a narrow column that is the whole row, so the
 * panel is not cut by the edge of the column.
 */
export function ColorPicker({ value, onChange, className, label }: ColorPickerProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const [hexInput, setHexInput] = useState(value);
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) {
      // eslint-disable-next-line react-hooks/set-state-in-effect -- resets the hex input to match the committed value whenever the picker closes
      setHexInput(value);
      return;
    }

    function handleClick(e: MouseEvent) {
      if (ref.current && !ref.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    // Esc closes the picker and gives the focus back to its button.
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
  }, [open, value]);

  const handleHexChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const val = e.target.value;
    setHexInput(val);

    // Quick regex for a valid hex
    if (/^#[0-9A-Fa-f]{6}$/i.test(val) || /^#[0-9A-Fa-f]{3}$/i.test(val)) {
      onChange(val);
    }
  };

  return (
    <div ref={ref} className="flex">
      <button
        ref={buttonRef}
        type="button"
        onClick={() => setOpen(!open)}
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-label={`${t("colorPicker.open", { label: label ?? t("colorPicker.label") })} (${t("colorPicker.current", { color: value })})`}
        className={cn(
          "w-6 h-6 rounded-md cursor-pointer border border-border shrink-0 shadow-sm transition-transform hover:scale-105 focus:outline-none focus:ring-2 focus:ring-ring focus:ring-offset-1 focus:ring-offset-background",
          className
        )}
        style={{ backgroundColor: value }}
      />

      <AnimatePresence>
        {open && (
          <motion.div
            initial={{ opacity: 0, y: -4, scale: 0.98 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -4, scale: 0.98 }}
            transition={{ duration: 0.15, ease: "easeOut" }}
            role="dialog"
            aria-label={label ?? t("colorPicker.label")}
            className="absolute z-(--z-popover) left-0 top-full mt-2 p-3 bg-background border border-border rounded-lg shadow-xl w-[220px]"
          >
            {/* Hex Input */}
            <div className="flex items-center gap-2 mb-3">
              <span className="text-xs font-mono text-muted-foreground w-8">HEX</span>
              <input
                type="text"
                value={hexInput}
                onChange={handleHexChange}
                aria-label={t("colorPicker.hex")}
                className="flex-1 bg-foreground/5 border border-control rounded-md px-2 py-1 text-xs font-mono text-foreground focus:outline-none focus:border-primary"
                spellCheck={false}
              />
            </div>

            {/* Swatches Grid */}
            <div className="grid grid-cols-6 gap-1.5">
              {PRESET_COLORS.map((color) => (
                <button
                  key={color}
                  type="button"
                  aria-label={t("colorPicker.swatch", { color })}
                  aria-pressed={value.toLowerCase() === color.toLowerCase()}
                  title={color}
                  onClick={() => {
                    onChange(color);
                    setHexInput(color);
                  }}
                  className={cn(
                    "w-6 h-6 rounded-md border hover:border-foreground/30 transition-all flex items-center justify-center",
                    value.toLowerCase() === color.toLowerCase()
                      ? "border-primary scale-110 shadow-sm z-10"
                      : "border-border/50"
                  )}
                  style={{ backgroundColor: color }}
                >
                  {value.toLowerCase() === color.toLowerCase() && (
                    <Check
                      aria-hidden="true"
                      size={12}
                      className={color.toLowerCase() === "#ffffff" || color.toLowerCase() === "#f8fafc" ? "text-black" : "text-white"}
                      style={{ filter: "drop-shadow(0 1px 1px rgba(0,0,0,0.5))" }}
                    />
                  )}
                </button>
              ))}
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}
