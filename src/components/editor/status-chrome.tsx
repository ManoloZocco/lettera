/**
 * Shared pieces of the status bar, so every item follows one spacing rule.
 *
 * An item's hover area is wider than its text: `STATUS_ITEM` pads it and
 * pulls the padding back with a negative margin of the same size. The text
 * then sits where the bar's gap puts it, whether the item is a button or
 * plain text, and the first and last items line up with `--chrome-inset`.
 */
export const STATUS_ITEM = "-mx-1.5 px-1.5 py-0.5 rounded-sm";

/** A thin vertical rule between groups of the status bar. */
export function StatusDivider() {
  return <span aria-hidden="true" className="h-3.5 w-px shrink-0 bg-border" />;
}
