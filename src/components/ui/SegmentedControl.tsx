import { cn } from "@/lib/utils";
import { useField } from "./field-context";

/** A choice among a few options, shown side by side, the chosen one filled. */
export function SegmentedControl<T extends string>({
  options,
  value,
  onChange,
  label,
  fill = false,
}: {
  options: { value: T; label: string }[];
  /** `null` when none of them is the one in use. */
  value: T | null;
  onChange: (v: T) => void;
  /** Accessible name when the control is not inside a setting row. */
  label?: string;
  /** Stretch the options to share the full width, for narrow panels. */
  fill?: boolean;
}) {
  const row = useField();
  return (
    <div
      role="group"
      aria-label={label}
      aria-labelledby={label ? undefined : row?.labelId}
      className="flex bg-foreground/5 rounded-lg p-0.5"
    >
      {options.map((opt) => (
        <button
          key={opt.value}
          type="button"
          onClick={() => onChange(opt.value)}
          aria-pressed={value === opt.value}
          className={cn(
            "rounded-md py-1 transition-colors",
            fill ? "flex-1 px-2 text-caption" : "px-3 text-xs",
            value === opt.value
              ? "bg-primary text-primary-foreground font-medium"
              : "text-muted-foreground hover:text-foreground",
          )}
        >
          {opt.label}
        </button>
      ))}
    </div>
  );
}
