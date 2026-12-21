import { useCallback, useRef, useState } from "react";
import { NodeViewWrapper } from "@tiptap/react";
import type { NodeViewProps } from "@tiptap/react";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import { MoreHorizontal, ImageOff, ImageIcon } from "lucide-react";
import { useTranslation } from "react-i18next";
import { CropOverlay } from "./CropOverlay";
import { joinPath } from "@/lib/path-utils";
import { assetsDirOf } from "@/lib/image-assets";
import { createDirectory, writeBinaryFile } from "@/lib/tauri";
import { toLocalFileUrl } from "@/lib/local-file-url";
import { documentPathOf } from "@/lib/late-edit";
import {
  askForImage,
  pickImageFile,
  updateImageWhenReady,
  type ImageApplyAttrs,
} from "@/components/editor/image-insert-actions";

export function ImageNodeView({ editor, getPos, node, updateAttributes, deleteNode, selected }: NodeViewProps) {
  const { t } = useTranslation();
  const { src, alt, width, widthPreset, caption, relativeSrc, placeholder, phWidth, phHeight } = node.attrs;
  const isPlaceholder = placeholder === true || placeholder === "true";
  const imgRef = useRef<HTMLImageElement>(null);
  const containerRef = useRef<HTMLDivElement>(null);
  const [imageError, setImageError] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [editingCaption, setEditingCaption] = useState(false);
  const [editingAlt, setEditingAlt] = useState(false);
  const [resizing, setResizing] = useState(false);
  const [cropping, setCropping] = useState(false);
  const captionRef = useRef<HTMLTextAreaElement>(null);
  const altRef = useRef<HTMLInputElement>(null);

  // Only show controls when the node is actually selected in ProseMirror
  const isSelected = selected;
  // Keep menu button and handles visible while menu is open
  const showControls = isSelected || menuOpen;

  // Compute width style
  const widthStyle = getWidthStyle(width, widthPreset, phWidth);

  const handleDelete = useCallback(() => {
    deleteNode();
  }, [deleteNode]);

  const handleEditCaption = useCallback(() => {
    setEditingCaption(true);
    setMenuOpen(false);
    setTimeout(() => captionRef.current?.focus(), 50);
  }, []);

  const handleEditAlt = useCallback(() => {
    setEditingAlt(true);
    setMenuOpen(false);
    setTimeout(() => altRef.current?.focus(), 50);
  }, []);

  const handleSetWidth = useCallback(
    (preset: "wide" | "full" | null) => {
      updateAttributes({ widthPreset: preset, width: null });
      setMenuOpen(false);
    },
    [updateAttributes]
  );

  const handleCaptionChange = useCallback(
    (value: string) => {
      updateAttributes({ caption: value || null });
    },
    [updateAttributes]
  );

  const handleCaptionBlur = useCallback(() => {
    setEditingCaption(false);
  }, []);

  const handleAltChange = useCallback(
    (value: string) => {
      updateAttributes({ alt: value });
    },
    [updateAttributes]
  );

  const handleAltBlur = useCallback(() => {
    setEditingAlt(false);
  }, []);

  const handleAltKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (e.key === "Escape") {
        setEditingAlt(false);
      }
    },
    []
  );

  const handleCaptionKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      if (e.key === "Escape") {
        setEditingCaption(false);
      }
      // Allow Enter for newlines in textarea (no special handling needed)
    },
    []
  );

  // Auto-resize textarea height
  const handleCaptionInput = useCallback(
    (e: React.ChangeEvent<HTMLTextAreaElement>) => {
      handleCaptionChange(e.target.value);
      // Auto-resize
      const el = e.target;
      el.style.height = "auto";
      el.style.height = `${el.scrollHeight}px`;
    },
    [handleCaptionChange]
  );

  // --- Resize drag logic ---
  const handleResizeStart = useCallback(
    (side: "left" | "right", e: React.MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();

      const wrapper = containerRef.current?.parentElement;
      if (!wrapper) return;

      const editorEl = wrapper.closest(".ProseMirror");
      if (!editorEl) return;

      const editorWidth = editorEl.clientWidth;
      const startX = e.clientX;
      const startWidthPx = containerRef.current!.offsetWidth;

      setResizing(true);

      const onMouseMove = (ev: MouseEvent) => {
        const dx = ev.clientX - startX;
        const delta = side === "right" ? dx : -dx;
        const newWidthPx = startWidthPx + delta * 2;
        const newPercent = Math.round(Math.min(150, Math.max(10, (newWidthPx / editorWidth) * 100)));
        updateAttributes({ width: newPercent, widthPreset: null });
      };

      const onMouseUp = () => {
        setResizing(false);
        document.removeEventListener("mousemove", onMouseMove);
        document.removeEventListener("mouseup", onMouseUp);
      };

      document.addEventListener("mousemove", onMouseMove);
      document.addEventListener("mouseup", onMouseUp);
    },
    [updateAttributes]
  );

  // Keyboard route to the resize handles: arrows change the width in steps of
  // 5% of the text width (20% with Shift), Home goes back to the natural width.
  const handleResizeKeyDown = useCallback(
    (e: React.KeyboardEvent) => {
      const container = containerRef.current;
      const editorEl = container?.closest(".ProseMirror");
      if (!container || !editorEl) return;
      const current = Math.round((container.offsetWidth / editorEl.clientWidth) * 100);
      const step = e.shiftKey ? 20 : 5;
      if (e.key === "ArrowLeft" || e.key === "ArrowRight") {
        e.preventDefault();
        e.stopPropagation();
        const next = Math.min(150, Math.max(10, current + (e.key === "ArrowRight" ? step : -step)));
        updateAttributes({ width: next, widthPreset: null });
      } else if (e.key === "Home") {
        e.preventDefault();
        e.stopPropagation();
        updateAttributes({ width: null, widthPreset: null });
      }
    },
    [updateAttributes],
  );

  const widthPercent = (() => {
    if (typeof width === "number") return width;
    if (widthPreset === "full") return 100;
    if (widthPreset === "wide") return 120;
    return 100;
  })();

  // --- Crop logic ---
  const handleStartCrop = useCallback(() => {
    setCropping(true);
    setMenuOpen(false);
  }, []);

  // --- Placeholder replacement ---
  // This view may show a picture of another document by the time the new one
  // is ready: ProseMirror reuses it on a tab switch. `updateAttributes` would
  // change that one.
  const updateWhenReady = useCallback(
    (attrs: Promise<NodeViewProps["node"]["attrs"] | null>) => {
      const pos = getPos();
      if (pos !== undefined) void updateImageWhenReady(editor, pos, attrs);
    },
    [editor, getPos]
  );

  const replacePlaceholder = useCallback(
    (image: Promise<ImageApplyAttrs | null>) => {
      setMenuOpen(false);
      updateWhenReady(image.then((attrs) => attrs && { ...attrs, placeholder: false, phWidth: null, phHeight: null }));
    },
    [updateWhenReady]
  );

  const handleReplaceFromFile = useCallback(
    () => replacePlaceholder(pickImageFile(editor)),
    [editor, replacePlaceholder]
  );

  const handleReplaceFromUrl = useCallback(
    () => replacePlaceholder(askForImage(editor, "url")),
    [editor, replacePlaceholder]
  );

  const handleCropApply = useCallback(
    (blob: Blob) => {
      setCropping(false);
      const assetsDir = assetsDirOf(documentPathOf(editor));
      // Can't save crop without a saved document
      if (!assetsDir) return;

      const saveCrop = async () => {
        await createDirectory(assetsDir);

        // Generate filename from original
        const originalName = (relativeSrc || "image.png").split("/").pop() || "image.png";
        const timestamp = Date.now();
        const fileName = `${timestamp}-cropped-${originalName}`;
        const filePath = joinPath(assetsDir, fileName);
        const relPath = `assets/${fileName}`;

        // Write cropped image to disk
        const buffer = new Uint8Array(await blob.arrayBuffer());
        await writeBinaryFile(filePath, buffer);

        return { src: toLocalFileUrl(filePath), relativeSrc: relPath };
      };
      updateWhenReady(
        saveCrop().catch((err) => {
          console.error("Crop failed:", err);
          return null;
        })
      );
    },
    [editor, relativeSrc, updateWhenReady]
  );

  const handleCropCancel = useCallback(() => {
    setCropping(false);
  }, []);

  return (
    <NodeViewWrapper
      className="relative my-4 flex flex-col items-center"
      data-drag-handle
    >
      {/* Crop mode — replaces normal image display */}
      {cropping && !imageError ? (
        <div style={widthStyle}>
          <CropOverlay
            imgSrc={src}
            onApply={handleCropApply}
            onCancel={handleCropCancel}
          />
        </div>
      ) : (
        <>
          {/* Image container */}
          <div
            ref={containerRef}
            className={`relative inline-block transition-all ${
              showControls
                ? "ring-2 ring-ring rounded-lg"
                : ""
            } ${resizing ? "select-none" : ""}`}
            style={widthStyle}
          >
            {/* The image, an empty-size placeholder, or a broken-image fallback */}
            {isPlaceholder ? (
              <div
                className="flex flex-col items-center justify-center gap-2 rounded-lg border-2 border-dashed border-border bg-muted/40 text-muted-foreground w-full"
                style={{ aspectRatio: phWidth && phHeight ? `${phWidth} / ${phHeight}` : "16 / 9" }}
              >
                <ImageIcon className="w-8 h-8" aria-hidden="true" />
                {phWidth && phHeight && (
                  <span className="text-xs">{phWidth} × {phHeight}</span>
                )}
                {alt && <span className="text-xs">{alt}</span>}
              </div>
            ) : imageError ? (
              <div role="img" aria-label={`${t("image.loadFailed")}${alt ? `: ${alt}` : ""}`} className="flex flex-col items-center justify-center gap-2 bg-muted rounded-lg min-h-[120px] w-full">
                <ImageOff className="w-10 h-10 text-muted-foreground" aria-hidden="true" />
                <span className="text-xs text-muted-foreground">{t("image.loadFailed")}</span>
              </div>
            ) : (
              <img
                ref={imgRef}
                src={src}
                alt={alt || ""}
                className="block w-full rounded-lg"
                draggable={false}
                onError={() => setImageError(true)}
              />
            )}

        {/* Selection controls — only when node is selected */}
        {showControls && !imageError && (
          <>
            {/* Resize handle left: mouse only; the right one carries the keyboard and screen reader route */}
            <div
              aria-hidden="true"
              className="absolute left-1.5 top-1/2 -translate-y-1/2 w-1.5 h-12 bg-primary/70 hover:bg-primary rounded-full cursor-col-resize transition-colors"
              onMouseDown={(e) => handleResizeStart("left", e)}
            />

            {/* Resize handle right */}
            <div
              role="slider"
              tabIndex={0}
              aria-label={t("image.widthSlider")}
              aria-orientation="horizontal"
              aria-valuemin={10}
              aria-valuemax={150}
              aria-valuenow={widthPercent}
              aria-valuetext={t("image.widthValue", { percent: widthPercent })}
              className="absolute right-1.5 top-1/2 -translate-y-1/2 w-1.5 h-12 bg-primary/70 hover:bg-primary rounded-full cursor-col-resize transition-colors"
              onMouseDown={(e) => handleResizeStart("right", e)}
              onKeyDown={handleResizeKeyDown}
            />
          </>
        )}

        {/* Menu button — only when node is selected */}
        {showControls && (
          <div className="absolute top-2 right-2 z-10">
            <DropdownMenu.Root open={menuOpen} onOpenChange={setMenuOpen}>
              <DropdownMenu.Trigger asChild>
                <button
                  aria-label={t("image.menu")}
                  title={t("image.menu")}
                  className="flex items-center justify-center w-8 h-8 rounded-md bg-black/70 hover:bg-black/85 text-white backdrop-blur-sm transition-colors"
                  onClick={(e) => e.stopPropagation()}
                >
                  <MoreHorizontal className="w-4 h-4" aria-hidden="true" />
                </button>
              </DropdownMenu.Trigger>

              <DropdownMenu.Portal>
                <DropdownMenu.Content
                  className="min-w-[180px] bg-popover text-popover-foreground rounded-lg shadow-lg border border-border py-1.5 z-(--z-popover)"
                  sideOffset={5}
                  align="end"
                >
                  {isPlaceholder ? (
                    <>
                      <DropdownMenu.Item
                        className="px-4 py-2.5 text-sm cursor-pointer hover:bg-accent data-[highlighted]:bg-accent outline-none"
                        onSelect={handleReplaceFromFile}
                      >
                        {t("image.replaceFromFile", "Replace from file…")}
                      </DropdownMenu.Item>
                      <DropdownMenu.Item
                        className="px-4 py-2.5 text-sm cursor-pointer hover:bg-accent data-[highlighted]:bg-accent outline-none"
                        onSelect={handleReplaceFromUrl}
                      >
                        {t("image.replaceFromUrl", "Replace from URL…")}
                      </DropdownMenu.Item>
                      <DropdownMenu.Separator className="h-px bg-border my-1" />
                    </>
                  ) : (
                    <DropdownMenu.Item
                      className="px-4 py-2.5 text-sm cursor-pointer hover:bg-accent data-[highlighted]:bg-accent outline-none"
                      onSelect={handleStartCrop}
                    >
                      {t("image.editImage", "Edit image")}
                    </DropdownMenu.Item>
                  )}

                  <DropdownMenu.Item
                    className="px-4 py-2.5 text-sm cursor-pointer hover:bg-accent data-[highlighted]:bg-accent outline-none"
                    onSelect={handleEditCaption}
                  >
                    {t("image.editCaption", "Edit caption")}
                  </DropdownMenu.Item>

                  <DropdownMenu.Item
                    className="px-4 py-2.5 text-sm cursor-pointer hover:bg-accent data-[highlighted]:bg-accent outline-none"
                    onSelect={handleEditAlt}
                  >
                    {t("image.editAlt", "Edit alt text")}
                  </DropdownMenu.Item>

                  <DropdownMenu.Separator className="h-px bg-border my-1" />

                  <DropdownMenu.CheckboxItem
                    checked={widthPreset === "wide"}
                    className="px-4 py-2.5 text-sm cursor-pointer hover:bg-accent data-[highlighted]:bg-accent outline-none data-[state=checked]:font-semibold"
                    onSelect={() =>
                      handleSetWidth(widthPreset === "wide" ? null : "wide")
                    }
                  >
                    {t("image.wideWidth", "Wide width")}
                  </DropdownMenu.CheckboxItem>

                  <DropdownMenu.CheckboxItem
                    checked={widthPreset === "full"}
                    className="px-4 py-2.5 text-sm cursor-pointer hover:bg-accent data-[highlighted]:bg-accent outline-none data-[state=checked]:font-semibold"
                    onSelect={() =>
                      handleSetWidth(widthPreset === "full" ? null : "full")
                    }
                  >
                    {t("image.fullWidth", "Full width")}
                  </DropdownMenu.CheckboxItem>

                  <DropdownMenu.Separator className="h-px bg-border my-1" />

                  <DropdownMenu.Item
                    className="px-4 py-2.5 text-sm cursor-pointer hover:bg-destructive/10 data-[highlighted]:bg-destructive/10 text-destructive outline-none"
                    onSelect={handleDelete}
                  >
                    {t("image.delete", "Delete image")}
                  </DropdownMenu.Item>
                </DropdownMenu.Content>
              </DropdownMenu.Portal>
            </DropdownMenu.Root>
          </div>
        )}
      </div>

      {/* Alt text inline input */}
      {editingAlt && (
        <div className="mt-2 w-full max-w-md">
          <input
            ref={altRef}
            type="text"
            value={alt || ""}
            onChange={(e) => handleAltChange(e.target.value)}
            onBlur={handleAltBlur}
            onKeyDown={handleAltKeyDown}
            placeholder={t("image.altPlaceholder", "Describe this image...")}
            aria-label={t("image.altLabel")}
            className="w-full px-3 py-1.5 text-sm border border-control rounded-md bg-background text-foreground outline-none focus:ring-1 focus:ring-ring"
          />
        </div>
      )}

      {/* Caption field — multiline textarea */}
      {(editingCaption || caption) && (
        <textarea
          ref={captionRef}
          value={caption || ""}
          onChange={handleCaptionInput}
          onFocus={() => setEditingCaption(true)}
          onBlur={handleCaptionBlur}
          onKeyDown={handleCaptionKeyDown}
          placeholder={t("image.captionPlaceholder", "Add a caption...")}
          aria-label={t("image.captionLabel")}
          rows={1}
          className="mt-2 w-full text-center text-sm text-muted-foreground bg-transparent border-none outline-none resize-none overflow-hidden placeholder:text-muted-foreground"
        />
      )}
        </>
      )}
    </NodeViewWrapper>
  );
}

function getWidthStyle(
  width: number | null,
  widthPreset: string | null,
  phWidth?: number | null
): React.CSSProperties {
  if (widthPreset === "full") {
    return { width: "100%", maxWidth: "none" };
  }
  if (widthPreset === "wide") {
    return { width: "120%", maxWidth: "none", marginLeft: "-10%", marginRight: "-10%" };
  }
  if (width != null) {
    return { width: `${width}%`, maxWidth: "none" };
  }
  if (phWidth != null) {
    return { width: `min(${phWidth}px, 100%)` };
  }
  return { maxWidth: "100%" };
}
