import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "@/stores/app-store";
import { Select } from "@/components/ui/Select";
import { SettingRow, SearchableBlock, SettingsGroupTitle } from "../shared";
import { Toggle } from "@/components/ui/Toggle";
import { SegmentedControl } from "@/components/ui/SegmentedControl";

/**
 * What happens when Lettera opens, and how the sidebar lists files: app
 * behaviour that belongs to no single writing surface.
 */
export function GeneralSection() {
  const { t } = useTranslation();
  const skipStartScreen = useAppStore((s) => s.settings.skipStartScreen);
  const setSkipStartScreen = useAppStore((s) => s.setSkipStartScreen);
  const restoreSession = useAppStore((s) => s.settings.restoreSession);
  const setRestoreSession = useAppStore((s) => s.setRestoreSession);
  const sidebarFileView = useAppStore((s) => s.settings.sidebarFileView);
  const setSidebarFileView = useAppStore((s) => s.setSidebarFileView);
  const recentFilesLimit = useAppStore((s) => s.settings.recentFilesLimit);
  const setRecentFilesLimit = useAppStore((s) => s.setRecentFilesLimit);

  const sidebarFileViewOptions = useMemo<{ value: "tree" | "card"; label: string }[]>(() => [
    { value: "tree", label: t("settings.editor.sidebarFileView.tree", "Tree") },
    { value: "card", label: t("settings.editor.sidebarFileView.card", "Previews") },
  ], [t]);

  return (
    <div className="space-y-8">
      <div className="space-y-4">
        <SettingsGroupTitle>{t("settings.general.startup", "Startup")}</SettingsGroupTitle>
        <SettingRow label={t("settings.about.startupMode")}>
          <div className="w-56">
            <Select
              label={t("settings.about.startupMode")}
              value={skipStartScreen ? "blank-sheet" : "start-screen"}
              onChange={(val) => setSkipStartScreen(val === "blank-sheet")}
              options={[
                { value: "start-screen", label: t("settings.about.startupMode.startScreen") },
                { value: "blank-sheet", label: t("settings.about.startupMode.blankSheet") },
              ]}
            />
          </div>
        </SettingRow>
        <SettingRow
          label={t("settings.saving.restoreSession", "Resume where you left off")}
          description={t(
            "settings.saving.restoreSessionDesc",
            "Reopen your tabs, split layout and workspace folder on launch.",
          )}
        >
          <Toggle checked={restoreSession} onChange={setRestoreSession} />
        </SettingRow>
      </div>

      <div className="space-y-4">
        <SettingsGroupTitle>{t("settings.general.sidebar", "Sidebar")}</SettingsGroupTitle>
        <SettingRow
          label={t("settings.editor.sidebarFileView", "Sidebar file view")}
          description={t("settings.editor.sidebarFileViewDesc", "How files appear in the sidebar panel.")}
        >
          <SegmentedControl
            options={sidebarFileViewOptions}
            value={sidebarFileView}
            onChange={setSidebarFileView}
          />
        </SettingRow>

        <SearchableBlock
          terms={[t("settings.editor.recentFilesLimit"), t("settings.editor.recentFilesLimitDesc")]}
        >
          <div className="space-y-1">
            <div className="flex items-center justify-between">
              <p className="text-sm text-foreground">
                {t("settings.editor.recentFilesLimit", "Recent files to keep")}
              </p>
              <span className="text-xs text-muted-foreground tabular-nums w-8 text-right">
                {recentFilesLimit}
              </span>
            </div>
            <p className="text-caption text-muted-foreground">
              {t("settings.editor.recentFilesLimitDesc", "Maximum number of entries kept in the Recent list.")}
            </p>
            <input
              type="range"
              min={1}
              max={20}
              step={1}
              value={recentFilesLimit}
              onChange={(e) => setRecentFilesLimit(Number(e.target.value))}
              aria-label={t("settings.editor.recentFilesLimit", "Recent files to keep")}
              className="w-full accent-primary"
            />
          </div>
        </SearchableBlock>
      </div>
    </div>
  );
}
