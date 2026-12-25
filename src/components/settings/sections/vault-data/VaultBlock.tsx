import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen } from "lucide-react";
import { useAppStore } from "@/stores/app-store";
import { changeVault } from "@/lib/change-vault";
import { ConfigLocationChoice } from "./ConfigLocationChoice";
import { Button } from "@/components/ui/Button";

export function VaultBlock() {
  const { t } = useTranslation();
  const vaultFolder = useAppStore((s) => s.settings.vaultFolder);
  const setVaultFolder = useAppStore((s) => s.setVaultFolder);

  const handlePickVault = async () => {
    try {
      const selected = await open({ directory: true, multiple: false });
      if (selected) await changeVault(selected as string);
    } catch (err) {
      console.error("Vault folder picker failed:", err);
    }
  };

  return (
    <div className="space-y-2">
      <h3 className="text-xs font-medium text-muted-foreground uppercase tracking-wider">
        {t("settings.vaultData.vault")}
      </h3>
      <p className="text-caption text-muted-foreground">
        {t("settings.vaultData.vaultDesc")}
      </p>

      <div className="flex items-center gap-2">
        <input
          type="text"
          value={vaultFolder}
          aria-label={t("settings.vaultData.vault")}
          placeholder={t("settings.vaultData.noVault")}
          className="flex-1 h-8 px-2 text-xs rounded-md border border-control bg-background text-foreground outline-hidden focus:border-primary"
          readOnly
        />
        <Button variant="outline" size="lg"
          onClick={handlePickVault}
          aria-label={`${t("common.browse")} — ${t("settings.vaultData.vault")}`}
          className="gap-1"
        >
          <FolderOpen aria-hidden="true" size={12} />
          {t("common.browse")}
        </Button>
      </div>

      {vaultFolder && (
        <button
          type="button"
          onClick={() => setVaultFolder("")}
          className="inline-flex h-6 items-center text-caption text-muted-foreground underline underline-offset-2 hover:text-foreground transition-colors"
        >
          {t("settings.vaultData.clearVault")}
        </button>
      )}

      <div className="pt-2">
        <ConfigLocationChoice />
      </div>
    </div>
  );
}
