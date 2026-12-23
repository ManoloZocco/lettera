import { useId, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Search, RotateCcw, Download, Upload } from "lucide-react";
import { toast } from "sonner";
import { useAppStore, type AppSettings } from "@/stores/app-store";
import { FieldContext } from "@/components/ui/field-context";
import { Button } from "@/components/ui/Button";
import { SettingsSearchContext, useMatchesSearch } from "./settings-search";

export function SettingsSearchProvider({
  query,
  children,
}: {
  query: string;
  children: ReactNode;
}) {
  return (
    <SettingsSearchContext.Provider value={{ query: query.trim().toLowerCase() }}>
      {children}
    </SettingsSearchContext.Provider>
  );
}

export function SettingRow({
  label,
  description,
  children,
}: {
  label: string;
  description?: string;
  children: ReactNode;
}) {
  const matches = useMatchesSearch(label, description);
  const id = useId();
  if (!matches) return null;

  const labelId = `${id}-label`;
  const descriptionId = description ? `${id}-desc` : undefined;

  return (
    <FieldContext.Provider value={{ labelId, descriptionId }}>
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0 flex-1">
          <div id={labelId} className="text-sm text-foreground">
            {label}
          </div>
          {description && (
            <p id={descriptionId} className="mt-0.5 text-caption text-muted-foreground">
              {description}
            </p>
          )}
        </div>
        <div className="shrink-0">{children}</div>
      </div>
    </FieldContext.Provider>
  );
}

/**
 * Wrapper for a block of content (header + free-form UI) that should hide
 * itself when the search query doesn't match any of the provided terms.
 */
export function SearchableBlock({
  terms,
  children,
}: {
  terms: Array<string | undefined>;
  children: ReactNode;
}) {
  const matches = useMatchesSearch(...terms);
  if (!matches) return null;
  return <>{children}</>;
}

export function SettingsSearchInput({
  value,
  onChange,
}: {
  value: string;
  onChange: (v: string) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="relative">
      <Search
        size={12}
        aria-hidden="true"
        className="absolute left-2 top-1/2 -translate-y-1/2 text-muted-foreground pointer-events-none"
      />
      <input
        type="text"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        placeholder={t("settings.search.placeholder", "Search settings…")}
        className="w-full h-7 pl-7 pr-2 text-xs rounded-md border border-control bg-background text-foreground outline-hidden focus:border-primary placeholder:text-muted-foreground"
        aria-label={t("settings.search.placeholder", "Search settings…")}
      />
    </div>
  );
}

/**
 * Footer actions: Reset / Export / Import. Shared between the inline dialog
 * and the standalone Settings window.
 */
export function SettingsFooter() {
  const { t } = useTranslation();
  const settings = useAppStore((s) => s.settings);
  const resetSettings = useAppStore((s) => s.resetSettings);
  const importSettings = useAppStore((s) => s.importSettings);

  const handleReset = async () => {
    const message = t(
      "settings.reset.confirm",
      "Reset all settings to defaults? The vault and your recent and pinned files will be kept.",
    );
    let ok = false;
    try {
      const { ask } = await import("@tauri-apps/plugin-dialog");
      ok = await ask(message, { title: "Lettera" });
    } catch {
      ok = window.confirm(message);
    }
    if (!ok) return;
    resetSettings();
    toast.success(t("settings.reset.success", "Settings reset to defaults"));
  };

  const handleExport = async () => {
    const json = JSON.stringify(settings, null, 2);
    try {
      const { pickSavePath, writeFile } = await import("@/lib/tauri");
      const path = await pickSavePath({
        defaultPath: "lettera-settings.json",
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!path) return;
      await writeFile(path, json);
      toast.success(t("settings.export.success", "Settings exported"));
    } catch {
      // Web / non-Tauri fallback
      try {
        const blob = new Blob([json], { type: "application/json" });
        const url = URL.createObjectURL(blob);
        const a = document.createElement("a");
        a.href = url;
        a.download = "lettera-settings.json";
        document.body.appendChild(a);
        a.click();
        document.body.removeChild(a);
        URL.revokeObjectURL(url);
        toast.success(t("settings.export.success", "Settings exported"));
      } catch (err) {
        console.error("Export settings failed:", err);
        toast.error(t("settings.export.error", "Could not export settings"));
      }
    }
  };

  const applyImportedText = (text: string) => {
    try {
      const parsed = JSON.parse(text);
      if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
        throw new Error("not an object");
      }
      // Minimal shape check: must look like a settings payload.
      const knownKeys: Array<keyof AppSettings> = [
        "themeMode",
        "fontFamily",
        "language",
        "fontSize",
      ];
      const hasKnownKey = knownKeys.some((k) => k in (parsed as Record<string, unknown>));
      if (!hasKnownKey) throw new Error("missing known keys");
      importSettings(parsed as Partial<AppSettings>);
      toast.success(t("settings.import.success", "Settings imported"));
    } catch (err) {
      console.error("Import settings failed:", err);
      toast.error(t("settings.import.error", "Invalid settings file"));
    }
  };

  const handleImport = async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const picked = await open({
        multiple: false,
        filters: [{ name: "JSON", extensions: ["json"] }],
      });
      if (!picked) return;
      const { readFile } = await import("@/lib/tauri");
      const text = await readFile(picked as string);
      applyImportedText(text);
    } catch {
      // Web / non-Tauri fallback: hidden <input type=file>
      try {
        const input = document.createElement("input");
        input.type = "file";
        input.accept = "application/json,.json";
        input.addEventListener("change", () => {
          const file = input.files?.[0];
          if (!file) return;
          const reader = new FileReader();
          reader.onload = () => applyImportedText(String(reader.result ?? ""));
          reader.onerror = () =>
            toast.error(t("settings.import.error", "Invalid settings file"));
          reader.readAsText(file);
        });
        input.click();
      } catch (err) {
        console.error("Import fallback failed:", err);
        toast.error(t("settings.import.error", "Invalid settings file"));
      }
    }
  };

  return (
    <div
      className="flex items-center justify-between gap-2 px-4 py-2 shrink-0"
      style={{
        borderTop: "1px solid var(--border)",
        backgroundColor: "rgba(0,0,0,0.02)",
      }}
    >
      <Button variant="destructive" size="md"
        onClick={handleReset}
        className="gap-1.5"
      >
        <RotateCcw size={12} aria-hidden="true" />
        {t("settings.reset.action", "Reset to defaults")}
      </Button>
      <div className="flex items-center gap-2">
        <Button variant="outline" size="md"
          onClick={handleImport}
          className="gap-1.5"
        >
          <Upload size={12} aria-hidden="true" />
          {t("settings.import.action", "Import settings")}
        </Button>
        <Button variant="outline" size="md"
          onClick={handleExport}
          className="gap-1.5"
        >
          <Download size={12} aria-hidden="true" />
          {t("settings.export.action", "Export settings")}
        </Button>
      </div>
    </div>
  );
}

/** Small uppercase heading that opens a group of settings inside a tab. */
export function SettingsGroupTitle({ children }: { children: ReactNode }) {
  return (
    <h3 className="text-xs font-medium text-muted-foreground uppercase tracking-wider">
      {children}
    </h3>
  );
}
