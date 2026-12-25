/**
 * The single door a saved document goes through.
 *
 * Autosave, Ctrl+S, save-all, Card Mode: they all write the file their own
 * way, and then say so here. What happens next — mirroring the document to the
 * other devices, keeping a version of it — lives behind this one call, so a
 * new save path cannot quietly skip half of it.
 */

import { pushSavedFile } from "@/lib/vault-sync-bridge";
import { recordVersion } from "@/lib/history-store";

/**
 * Note that `filePath` now holds `content` on disk.
 *
 * Best-effort: a failure in sync or history must not look like a failed save.
 * It ends when the synced document has the text: until then a change of
 * another device must not be written over the file.
 */
export async function noteDocumentSaved(filePath: string, content: string): Promise<void> {
  void recordVersion(filePath, content);
  await pushSavedFile(filePath, content);
}
