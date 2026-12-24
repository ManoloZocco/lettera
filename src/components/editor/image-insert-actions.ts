import { commands, type CommandProps, type Editor } from "@tiptap/core";
import type { Node as ProseMirrorNode } from "@tiptap/pm/model";
import { useAppStore } from "@/stores/app-store";
import { documentPathOf, editWhenReady, type Range } from "@/lib/late-edit";

export interface ImageApplyAttrs {
  src: string;
  relativeSrc: string | null;
  placeholder?: boolean;
  phWidth?: number | null;
  phHeight?: number | null;
}

/** What the image dialog was opened for. */
interface ImageRequest {
  /** The file of the document the picture is for. */
  documentPath: string | null;
  answer: (attrs: ImageApplyAttrs | null) => void;
}

let request: ImageRequest | null = null;

export function imageRequest(): ImageRequest | null {
  return request;
}

/** Closes the image dialog with its answer: null when the user cancelled. */
export function answerImageRequest(attrs: ImageApplyAttrs | null): void {
  const { answer } = request ?? {};
  request = null;
  useAppStore.getState().setImageInsertDialogMode(null);
  answer?.(attrs);
}

/** Opens the image dialog for the document of `editor`. */
export function askForImage(editor: Editor, mode: "url" | "placeholder"): Promise<ImageApplyAttrs | null> {
  request?.answer(null);
  return new Promise((answer) => {
    request = { documentPath: documentPathOf(editor), answer };
    useAppStore.getState().setImageInsertDialogMode(mode);
  });
}

const IMAGE_FILE_EXTENSIONS = ["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "avif", "ico"];

/** Opens a native file picker and copies the chosen image into the assets/ of
 *  the document of `editor`. Returns null if the user cancelled. */
export async function pickImageFile(editor: Editor): Promise<ImageApplyAttrs | null> {
  const documentPath = documentPathOf(editor);
  const { open } = await import("@tauri-apps/plugin-dialog");
  const selected = await open({
    multiple: false,
    filters: [{ name: "Images", extensions: IMAGE_FILE_EXTENSIONS }],
  });
  if (typeof selected !== "string") return null;

  const { saveImagePathToAssets } = await import("@/lib/image-assets");
  return saveImagePathToAssets(selected, documentPath);
}

/**
 * Puts a picture in the document `editor` shows now, once it is ready: at
 * `range`, or in place of the selection.
 */
export async function insertImageWhenReady(
  editor: Editor,
  image: Promise<ImageApplyAttrs | null>,
  range: Range = editor.state.selection,
): Promise<void> {
  const added = image.catch(async (err: unknown) => {
    const [{ toast }, { default: i18n }] = await Promise.all([import("sonner"), import("@/i18n")]);
    toast.error(i18n.t("image.addFailed"), { description: err instanceof Error ? err.message : String(err) });
    return null;
  });
  const onScreen = await editWhenReady(editor, { from: range.from, to: range.to }, added, (tr, attrs, place) => {
    const insert = commands.insertContentAt(place, { type: "image", attrs });
    insert({ tr, editor, dispatch: () => undefined } as unknown as CommandProps);
  });
  if (onScreen) editor.commands.focus();
}

/** Changes the picture at `pos` of the document `editor` shows now, once the new attributes are ready. */
export async function updateImageWhenReady(
  editor: Editor,
  pos: number,
  attrs: Promise<Partial<ProseMirrorNode["attrs"]> | null>,
): Promise<void> {
  await editWhenReady(editor, { from: pos, to: pos }, attrs, (tr, changes, { from }) => {
    const node = tr.doc.nodeAt(from);
    if (node?.type.name === "image") tr.setNodeMarkup(from, undefined, { ...node.attrs, ...changes });
  });
}
