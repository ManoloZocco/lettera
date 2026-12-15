import { useTranslation } from "react-i18next";
import { useAppStore } from "@/stores/app-store";
import { useCursorStore } from "@/stores/cursor-store";
import { codeLanguageLabel } from "@/lib/code-languages";

const ENCODING_LABELS: Record<string, string> = {
  "utf-16le": "UTF-16 LE",
  "utf-16be": "UTF-16 BE",
  "windows-1252": "Windows-1252",
};

/** The status bar of a code tab: language, cursor position and, when it isn't UTF-8, the encoding. */
export function CodeStatusBar({ paneIndex }: { paneIndex: 0 | 1 }) {
  const { t } = useTranslation();
  const tab = useAppStore((s) => {
    const pane = s.panes[paneIndex];
    return pane.tabs.find((x) => x.id === pane.activeTabId);
  });
  const cursor = useCursorStore((s) => s.positions[paneIndex]);
  if (tab?.kind !== "code") return null;

  const encoding = tab.textEncoding?.encoding;
  const encodingLabel = encoding && encoding !== "utf-8" ? ENCODING_LABELS[encoding] : null;

  return (
    <div
      role="group"
      aria-label={t("statusBar.label")}
      className="statusbar-container flex items-center justify-between px-chrome-inset py-1.5 text-caption text-muted-foreground select-none shrink-0 overflow-x-auto"
      style={{ backgroundColor: "rgba(0, 0, 0, 0.02)" }}
    >
      <span title={t("code.status.language")}>{codeLanguageLabel(tab.codeLanguage ?? "plain")}</span>
      <div className="flex items-center gap-3 shrink-0">
        {encodingLabel && <span>{encodingLabel}</span>}
        <span>{t("code.status.position", { line: cursor.line, col: cursor.col })}</span>
      </div>
    </div>
  );
}
