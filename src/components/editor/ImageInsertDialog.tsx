import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2 } from "lucide-react";
import { toast } from "sonner";
import { useAppStore } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { answerImageRequest, imageRequest } from "./image-insert-actions";
import { Button } from "@/components/ui/Button";
import { Dialog, DialogTitle } from "@/components/ui/Dialog";

const PLACEHOLDER_PRESETS: { label: string; width: number; height: number }[] = [
  { label: "16:9", width: 1600, height: 900 },
  { label: "4:3", width: 1200, height: 900 },
  { label: "1:1", width: 1000, height: 1000 },
  { label: "3:2", width: 1200, height: 800 },
  { label: "9:16", width: 900, height: 1600 },
];

const MIN_PH_DIMENSION = 50;
const MAX_PH_DIMENSION = 4000;

function clampDimension(value: number): number {
  if (Number.isNaN(value)) return MIN_PH_DIMENSION;
  return Math.min(MAX_PH_DIMENSION, Math.max(MIN_PH_DIMENSION, Math.round(value)));
}

const cancel = () => answerImageRequest(null);

export function ImageInsertDialog() {
  const { t } = useTranslation();
  const mode = useAppStore((s) => s.imageInsertDialogMode);
  // The request comes before the mode that opens the dialog, and lasts as long as it.
  const documentPath = imageRequest()?.documentPath ?? null;
  const isUnsaved = !documentPath || documentPath === NEW_FILE;

  const [url, setUrl] = useState("");
  const [downloadMode, setDownloadMode] = useState<"download" | "link">("download");
  const [submitting, setSubmitting] = useState(false);
  const [phWidth, setPhWidth] = useState(1600);
  const [phHeight, setPhHeight] = useState(900);
  const urlInputRef = useRef<HTMLInputElement>(null);

  const effectiveDownloadMode = isUnsaved ? "link" : downloadMode;

  useEffect(() => {
    if (!mode) return;
    setUrl("");
    setDownloadMode("download");
    setSubmitting(false);
    setPhWidth(1600);
    setPhHeight(900);
    if (mode === "url") {
      setTimeout(() => urlInputRef.current?.focus(), 50);
    }
  }, [mode]);

  const handleUrlConfirm = useCallback(async () => {
    const trimmed = url.trim();
    if (!/^https?:\/\//i.test(trimmed)) {
      toast.error(t("imageInsert.invalidUrl", "Enter a valid http(s) URL"));
      return;
    }

    if (effectiveDownloadMode === "link") {
      answerImageRequest({ src: trimmed, relativeSrc: null });
      return;
    }

    setSubmitting(true);
    const asked = imageRequest();
    try {
      const { downloadImageToAssets } = await import("@/lib/image-assets");
      const image = await downloadImageToAssets(trimmed, documentPath);
      // Cancelled during the download: the answer has been given.
      if (imageRequest() === asked) answerImageRequest(image);
    } catch (err) {
      if (imageRequest() !== asked) return;
      toast.error(err instanceof Error ? err.message : String(err));
      setSubmitting(false);
    }
  }, [url, effectiveDownloadMode, documentPath, t]);

  const handlePlaceholderConfirm = useCallback(() => {
    answerImageRequest({
      src: "",
      relativeSrc: null,
      placeholder: true,
      phWidth: clampDimension(phWidth),
      phHeight: clampDimension(phHeight),
    });
  }, [phWidth, phHeight]);

  const visible = mode !== null;

  return (
    <Dialog
      open={visible}
      onOpenChange={(next) => {
        if (!next) cancel();
      }}
      layer="top"
      align="top"
      className="max-w-[440px]"
    >
      {mode === "url" && (
        <>
          <div className="px-4 py-3 border-b border-border">
            <DialogTitle>
            {t("imageInsert.urlTitle", "Insert image from URL")}
          </DialogTitle>
          </div>
          <div className="px-4 py-4 space-y-3">
            <input
              ref={urlInputRef}
              type="text"
              value={url}
              onChange={(e) => setUrl(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && !submitting) {
                  e.preventDefault();
                  void handleUrlConfirm();
                }
              }}
              placeholder={t("imageInsert.urlPlaceholder", "https://example.com/image.png")}
              className="w-full px-3 py-2 text-sm border border-control rounded-md bg-background text-foreground outline-none focus:ring-1 focus:ring-ring"
            />

            <div className="space-y-1.5">
              <label className="flex items-center gap-2 text-xs text-foreground cursor-pointer">
                <input
                  type="radio"
                  name="image-url-mode"
                  checked={effectiveDownloadMode === "download"}
                  disabled={isUnsaved}
                  onChange={() => setDownloadMode("download")}
                />
                {t("imageInsert.downloadCopy", "Download a copy into assets/")}
              </label>
              <label className="flex items-center gap-2 text-xs text-foreground cursor-pointer">
                <input
                  type="radio"
                  name="image-url-mode"
                  checked={effectiveDownloadMode === "link"}
                  onChange={() => setDownloadMode("link")}
                />
                {t("imageInsert.linkRemote", "Link the online image")}
              </label>
              {isUnsaved && (
                <p className="text-caption text-muted-foreground pl-5">
                  {t("imageInsert.saveFirstHint", "Save the document to download a local copy")}
                </p>
              )}
            </div>

            <div className="flex justify-end gap-2 pt-1">
              <Button variant="ghost" size="md"
                onClick={cancel}
                className="px-3 py-1.5 text-xs"
              >
                {t("common.cancel", "Cancel")}
              </Button>
              <Button variant="primary" size="md"
                disabled={submitting || !url.trim()}
                onClick={() => void handleUrlConfirm()}
                className="px-3 py-1.5 text-xs gap-1.5"
              >
                {submitting && <Loader2 className="w-3 h-3 animate-spin" />}
                {submitting
                  ? t("imageInsert.downloading", "Downloading…")
                  : t("imageInsert.insert", "Insert")}
              </Button>
            </div>
          </div>
        </>
      )}

      {mode === "placeholder" && (
        <>
          <div className="px-4 py-3 border-b border-border">
            <DialogTitle>
            {t("imageInsert.placeholderTitle", "Image placeholder")}
          </DialogTitle>
          </div>
          <div className="px-4 py-4 space-y-3">
            <div className="flex flex-wrap gap-1.5">
              {PLACEHOLDER_PRESETS.map((preset) => (
                <button
                  key={preset.label}
                  type="button"
                  onClick={() => {
                    setPhWidth(preset.width);
                    setPhHeight(preset.height);
                  }}
                  className={`px-2.5 py-1 text-xs rounded-md border transition-colors ${
                    phWidth === preset.width && phHeight === preset.height
                      ? "border-primary bg-primary/10 text-primary"
                      : "border-border text-muted-foreground hover:bg-foreground/5"
                  }`}
                >
                  {preset.label}
                </button>
              ))}
            </div>

            <div className="flex items-center gap-2">
              <label className="flex-1 space-y-1">
                <span className="text-caption text-muted-foreground">
                  {t("imageInsert.widthPx", "Width (px)")}
                </span>
                <input
                  type="number"
                  min={MIN_PH_DIMENSION}
                  max={MAX_PH_DIMENSION}
                  value={phWidth}
                  onChange={(e) => setPhWidth(Number(e.target.value))}
                  className="w-full px-3 py-1.5 text-sm border border-control rounded-md bg-background text-foreground outline-none focus:ring-1 focus:ring-ring"
                />
              </label>
              <span className="text-muted-foreground mt-4">×</span>
              <label className="flex-1 space-y-1">
                <span className="text-caption text-muted-foreground">
                  {t("imageInsert.heightPx", "Height (px)")}
                </span>
                <input
                  type="number"
                  min={MIN_PH_DIMENSION}
                  max={MAX_PH_DIMENSION}
                  value={phHeight}
                  onChange={(e) => setPhHeight(Number(e.target.value))}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      handlePlaceholderConfirm();
                    }
                  }}
                  className="w-full px-3 py-1.5 text-sm border border-control rounded-md bg-background text-foreground outline-none focus:ring-1 focus:ring-ring"
                />
              </label>
            </div>

            <div className="flex justify-end gap-2 pt-1">
              <Button variant="ghost" size="md"
                onClick={cancel}
                className="px-3 py-1.5 text-xs"
              >
                {t("common.cancel", "Cancel")}
              </Button>
              <Button variant="primary" size="md"
                onClick={handlePlaceholderConfirm}
                className="px-3 py-1.5 text-xs"
              >
                {t("imageInsert.insert", "Insert")}
              </Button>
            </div>
          </div>
        </>
      )}
    </Dialog>
  );
}
