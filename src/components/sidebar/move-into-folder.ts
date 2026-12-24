import { useAppStore } from "@/stores/app-store";
import { renamePath, readDirectory } from "@/lib/tauri";
import { getFileName, joinPath } from "@/lib/path-utils";

export async function refreshTree() {
  const { currentFolder, setFileTree } = useAppStore.getState();
  if (currentFolder) {
    const tree = await readDirectory(currentFolder);
    setFileTree(tree);
  }
}

async function moveFailed(err: unknown) {
  const [{ toast }, { default: i18n }] = await Promise.all([import("sonner"), import("@/i18n")]);
  toast.error(i18n.t("fileMenu.moveFailed"), {
    description: err instanceof Error ? err.message : String(err),
  });
}

/**
 * Physically moves a file/folder into a directory, with an "Undo" toast —
 * a stray drag & drop should never be a one-way operation.
 */
export async function moveIntoFolder(sourcePath: string, targetDirPath: string) {
  const fileName = getFileName(sourcePath);
  const newPath = joinPath(targetDirPath, fileName);
  try {
    await renamePath(sourcePath, newPath);
    useAppStore.getState().renameTabPath(sourcePath, newPath);
    await refreshTree();
    const [{ toast }, { default: i18n }] = await Promise.all([
      import("sonner"),
      import("@/i18n"),
    ]);
    toast.success(
      i18n.t("fileMenu.moved", { defaultValue: "Moved \u201c{{name}}\u201d", name: fileName }),
      {
        description: getFileName(targetDirPath),
        action: {
          label: i18n.t("common.undo", "Undo"),
          onClick: async () => {
            try {
              await renamePath(newPath, sourcePath);
              useAppStore.getState().renameTabPath(newPath, sourcePath);
              await refreshTree();
            } catch (err) {
              console.error("Undo move failed:", err);
              void moveFailed(err);
            }
          },
        },
        duration: 20000,
      },
    );
  } catch (err) {
    console.error("Move failed:", err);
    void moveFailed(err);
  }
}
