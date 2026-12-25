import { invoke } from "@tauri-apps/api/core";
import { message } from "@tauri-apps/plugin-dialog";
import i18n from "@/i18n";
import { useAppStore } from "@/stores/app-store";
import { isInSpace, useSyncStore } from "@/stores/sync-store";

/**
 * Makes `folder` the vault. In a space, the files of the two vaults would be
 * together on every device: the user says if that is what they want.
 */
export async function changeVault(folder: string): Promise<void> {
  if (await mayChangeVault(folder)) useAppStore.getState().setVaultFolder(folder);
}

async function mayChangeVault(folder: string): Promise<boolean> {
  const hasAnother = await invoke<boolean>("sync_has_another_vault", { folder }).catch(() => false);
  if (!hasAnother) return true;

  if (isInSpace()) {
    const merge = i18n.t("sync.otherVault.merge");
    const leave = i18n.t("sync.otherVault.leave");
    const choice = await message(i18n.t("sync.otherVault.message"), {
      title: "Lettera",
      kind: "warning",
      buttons: { yes: merge, no: leave, cancel: i18n.t("common.cancel") },
    });
    if (choice === merge || choice === "Yes") return true;
    if (choice !== leave && choice !== "No") return false;
    await useSyncStore.getState().stopSpace();
    // Still in the space: the settings say why.
    if (isInSpace()) return false;
  }
  // The files stay. Kept, these documents would come out in the new vault at the next connection.
  await invoke("sync_forget_vault");
  return true;
}
