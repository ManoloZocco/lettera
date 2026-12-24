import i18n from "@/i18n";
import { useAppStore } from "@/stores/app-store";
import { getFileName } from "@/lib/path-utils";

/**
 * Turn the current workspace folder into a Binder project (creating
 * `lettera.json`) and open the Compile dialog on success. If the folder is
 * already a project — or already contains a manifest on disk — it is opened
 * instead of being overwritten.
 */
export async function createProjectInCurrentFolder(): Promise<void> {
  const store = useAppStore.getState();
  const { toast } = await import("sonner");

  if (store.activeProjectDir) {
    store.setCompileDialogOpen(true);
    return;
  }

  const folder = store.currentFolder;
  if (!folder) {
    toast.message(i18n.t("project.create.noFolder"));
    return;
  }

  const { loadProjectManifest, createProjectFromFolder, ProjectExistsError } = await import("@/lib/binder");
  try {
    // A manifest may exist on disk without being loaded (e.g. created by hand).
    const existing = await loadProjectManifest(folder);
    if (existing) {
      await store.openProject(folder, existing);
      store.setCompileDialogOpen(true);
      return;
    }

    const title = getFileName(folder) || "Manuscript";
    const manifest = await createProjectFromFolder(folder, title);
    await store.openProject(folder, manifest);
    toast.success(i18n.t("project.create.success", { title }));
    store.setCompileDialogOpen(true);
  } catch (err) {
    console.error("Create project failed:", err);
    // A readable one was opened above: this one is damaged, and stays as it is.
    toast.error(i18n.t(err instanceof ProjectExistsError ? "project.unreadable" : "project.create.error"));
  }
}
