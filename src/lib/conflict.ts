import i18n from "@/i18n";
import { keepVersion } from "@/lib/history-store";
import { getFileMtime, readFile } from "@/lib/tauri";
import { useAppStore, type Tab } from "@/stores/app-store";

/**
 * Goes on with the text of the tab: the next save writes over what is on disk.
 * That can be the work of another device, so it stays among the versions.
 */
export async function keepMine(path: string): Promise<void> {
  await keepWhatIsThere(path);
  await useAppStore.getState().refreshTabMtime(path);
}

async function keepWhatIsThere(path: string): Promise<void> {
  try {
    await keepVersion(path, await readFile(path));
  } catch (err) {
    console.warn("[History] No version was kept of what is written over:", err);
  }
}

/**
 * Before a tab is saved: if the file is not the one it was read from (a copy
 * can also bring an older date), someone else wrote it, and the user is asked.
 * Returns the date of the file to write over, `null` where there is none to
 * compare, or `undefined` if nothing is to be written now.
 */
export async function dateToWriteOver(tab: Tab): Promise<number | null | undefined> {
  const { path } = tab;
  if (!tab.lastKnownMtime) return null;
  const onDisk = (await getFileMtime(path)) ?? null;
  if (onDisk === null || onDisk === tab.lastKnownMtime) return onDisk;

  await keepWhatIsThere(path);
  const { ask } = await import("@tauri-apps/plugin-dialog");
  const overwrite = await ask(
    i18n.t("conflict.overwritePrompt", "This file was changed outside Lettera. Overwrite it with your version?"),
    {
      title: "Lettera",
      kind: "warning",
      okLabel: i18n.t("conflict.overwrite", "Overwrite"),
      cancelLabel: i18n.t("common.cancel", "Cancel"),
    },
  );
  if (overwrite) return onDisk;

  // Acknowledge the disk version so the prompt doesn't repeat on
  // every auto-save tick (the user chose to keep their edits), and
  // offer the opposite resolution — reload the external version.
  await useAppStore.getState().refreshTabMtime(path);
  const { toast } = await import("sonner");
  toast.warning(i18n.t("conflict.keptLocal", "Keeping your version"), {
    description: i18n.t("conflict.keptLocalDesc", "The next save will overwrite the external changes."),
    action: {
      label: i18n.t("conflict.reload", "Reload from disk"),
      onClick: () => void useAppStore.getState().reloadTabFromDisk(path),
    },
    duration: 20000,
  });
  return undefined;
}
