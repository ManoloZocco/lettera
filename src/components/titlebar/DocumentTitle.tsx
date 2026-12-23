import { useTranslation } from "react-i18next";
import { useAppStore } from "@/stores/app-store";
import { tabLabel } from "@/lib/path-utils";

export function DocumentTitle() {
  const { t } = useTranslation();
  // The store proxies panes[activePaneIndex] onto top-level `tabs`/`activeTabId`,
  // so this single selector is the correct source of truth in both split and
  // non-split modes.
  const activeTab = useAppStore((s) => {
    const id = s.activeTabId;
    return id ? s.tabs.find((t) => t.id === id) ?? null : null;
  });

  if (!activeTab) {
    return (
      <span
        className="text-sm text-muted-foreground"
        style={{ fontFamily: "Literata, Georgia, serif" }}
      >
        Lettera
      </span>
    );
  }

  const displayName = tabLabel(activeTab, t("editor.untitled"));

  return (
    <span
      className="text-sm text-muted-foreground"
      style={{ fontFamily: "Literata, Georgia, serif" }}
      title={activeTab.path ?? "Lettera"}
    >
      {activeTab.isUnsaved && <span aria-hidden="true">• </span>}
      {displayName}
      {activeTab.isUnsaved && <span className="sr-only"> ({t("tabs.unsaved")})</span>}
    </span>
  );
}
