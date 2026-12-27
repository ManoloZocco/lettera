import { useCallback, useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/Button";

interface CropRect {
  x: number;
  y: number;
  w: number;
  h: number;
}

interface CropOverlayProps {
  imgSrc: string;
  onApply: (croppedBlob: Blob, rect: CropRect) => void;
  onCancel: () => void;
}

type HandleId = "tl" | "t" | "tr" | "r" | "br" | "b" | "bl" | "l";

const MIN_SIZE = 20;

export function CropOverlay({ imgSrc, onApply, onCancel }: CropOverlayProps) {
  const { t } = useTranslation();
  const containerRef = useRef<HTMLDivElement>(null);
  const imgRef = useRef<HTMLImageElement>(null);
  const [imgLoaded, setImgLoaded] = useState(false);
  const [displaySize, setDisplaySize] = useState({ w: 0, h: 0 });
  const [crop, setCrop] = useState<CropRect>({ x: 0, y: 0, w: 0, h: 0 });
  const [dragging, setDragging] = useState<{
    type: "move" | HandleId;
    startX: number;
    startY: number;
    startCrop: CropRect;
  } | null>(null);

  // Initialize crop to full image on load
  const handleImgLoad = useCallback(() => {
    const img = imgRef.current;
    if (!img) return;
    const w = img.clientWidth;
    const h = img.clientHeight;
    setDisplaySize({ w, h });
    setCrop({ x: 0, y: 0, w, h });
    setImgLoaded(true);
  }, []);

  // Clamp crop rect within image bounds
  const clamp = useCallback(
    (r: CropRect): CropRect => ({
      x: Math.max(0, Math.min(r.x, displaySize.w - MIN_SIZE)),
      y: Math.max(0, Math.min(r.y, displaySize.h - MIN_SIZE)),
      w: Math.max(MIN_SIZE, Math.min(r.w, displaySize.w - r.x)),
      h: Math.max(MIN_SIZE, Math.min(r.h, displaySize.h - r.y)),
    }),
    [displaySize]
  );

  // Mouse move/up handlers for drag
  useEffect(() => {
    if (!dragging) return;

    const onMouseMove = (e: MouseEvent) => {
      const dx = e.clientX - dragging.startX;
      const dy = e.clientY - dragging.startY;
      const s = dragging.startCrop;

      let next: CropRect;

      if (dragging.type === "move") {
        next = clamp({ x: s.x + dx, y: s.y + dy, w: s.w, h: s.h });
        // Re-clamp to keep size
        next.x = Math.min(next.x, displaySize.w - s.w);
        next.y = Math.min(next.y, displaySize.h - s.h);
        next.w = s.w;
        next.h = s.h;
      } else {
        next = { ...s };
        const handle = dragging.type;

        if (handle.includes("l")) {
          next.x = Math.max(0, s.x + dx);
          next.w = s.w - (next.x - s.x);
        }
        if (handle.includes("r")) {
          next.w = Math.min(s.w + dx, displaySize.w - s.x);
        }
        if (handle.includes("t")) {
          next.y = Math.max(0, s.y + dy);
          next.h = s.h - (next.y - s.y);
        }
        if (handle.includes("b")) {
          next.h = Math.min(s.h + dy, displaySize.h - s.y);
        }

        next = clamp(next);
      }

      setCrop(next);
    };

    const onMouseUp = () => setDragging(null);

    document.addEventListener("mousemove", onMouseMove);
    document.addEventListener("mouseup", onMouseUp);
    return () => {
      document.removeEventListener("mousemove", onMouseMove);
      document.removeEventListener("mouseup", onMouseUp);
    };
  }, [dragging, clamp, displaySize]);

  const startDrag = useCallback(
    (type: "move" | HandleId, e: React.MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      setDragging({ type, startX: e.clientX, startY: e.clientY, startCrop: { ...crop } });
    },
    [crop]
  );

  // Apply crop using canvas
  const handleApply = useCallback(async () => {
    const img = imgRef.current;
    if (!img) return;

    // Calculate scale from display size to natural size
    const scaleX = img.naturalWidth / displaySize.w;
    const scaleY = img.naturalHeight / displaySize.h;

    const sx = Math.round(crop.x * scaleX);
    const sy = Math.round(crop.y * scaleY);
    const sw = Math.round(crop.w * scaleX);
    const sh = Math.round(crop.h * scaleY);

    // Cap canvas size for performance
    const maxDim = 4000;
    const outW = Math.min(sw, maxDim);
    const outH = Math.min(sh, maxDim);

    const canvas = document.createElement("canvas");
    canvas.width = outW;
    canvas.height = outH;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    ctx.drawImage(img, sx, sy, sw, sh, 0, 0, outW, outH);

    // Determine output format
    const ext = imgSrc.split(".").pop()?.toLowerCase() ?? "";
    const isJpeg = ["jpg", "jpeg", "webp", "avif"].includes(ext);
    const mimeType = isJpeg ? "image/jpeg" : "image/png";
    const quality = isJpeg ? 0.92 : undefined;

    canvas.toBlob(
      (blob) => {
        if (blob) onApply(blob, crop);
      },
      mimeType,
      quality
    );
  }, [crop, displaySize, imgSrc, onApply]);

  // Handle Escape key
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onCancel();
      // Enter on a button presses that button; only elsewhere does it apply.
      if (e.key === "Enter" && !(e.target as HTMLElement | null)?.closest("button")) handleApply();
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [onCancel, handleApply]);

  // Keyboard route to the drag: arrows move the area (10 px, 1 px with Alt),
  // Shift plus arrows resize it from the bottom-right corner.
  const handleAreaKeyDown = (e: React.KeyboardEvent) => {
    const keys: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1],
    };
    const dir = keys[e.key];
    if (!dir) return;
    e.preventDefault();
    e.stopPropagation();
    const step = e.altKey ? 1 : 10;
    if (e.shiftKey) {
      setCrop((c) => clamp({ ...c, w: c.w + dir[0] * step, h: c.h + dir[1] * step }));
    } else {
      setCrop((c) => {
        const next = { ...c, x: c.x + dir[0] * step, y: c.y + dir[1] * step };
        next.x = Math.max(0, Math.min(next.x, displaySize.w - c.w));
        next.y = Math.max(0, Math.min(next.y, displaySize.h - c.h));
        return next;
      });
    }
  };

  const handles: { id: HandleId; cursor: string; style: React.CSSProperties }[] = [
    { id: "tl", cursor: "nwse-resize", style: { left: crop.x - 4, top: crop.y - 4 } },
    { id: "t", cursor: "ns-resize", style: { left: crop.x + crop.w / 2 - 4, top: crop.y - 4 } },
    { id: "tr", cursor: "nesw-resize", style: { left: crop.x + crop.w - 4, top: crop.y - 4 } },
    { id: "r", cursor: "ew-resize", style: { left: crop.x + crop.w - 4, top: crop.y + crop.h / 2 - 4 } },
    { id: "br", cursor: "nwse-resize", style: { left: crop.x + crop.w - 4, top: crop.y + crop.h - 4 } },
    { id: "b", cursor: "ns-resize", style: { left: crop.x + crop.w / 2 - 4, top: crop.y + crop.h - 4 } },
    { id: "bl", cursor: "nesw-resize", style: { left: crop.x - 4, top: crop.y + crop.h - 4 } },
    { id: "l", cursor: "ew-resize", style: { left: crop.x - 4, top: crop.y + crop.h / 2 - 4 } },
  ];

  return (
    <div ref={containerRef} className="relative block select-none">
      {/* The image being cropped */}
      <img
        ref={imgRef}
        src={imgSrc}
        alt={t("image.crop.image")}
        className="block w-full rounded-lg"
        draggable={false}
        onLoad={handleImgLoad}
        crossOrigin="anonymous"
      />

      {imgLoaded && (
        <>
          {/* Dark overlay — 4 rectangles around the crop area */}
          <div
            className="absolute bg-black/50 pointer-events-none"
            style={{ left: 0, top: 0, width: "100%", height: crop.y }}
          />
          <div
            className="absolute bg-black/50 pointer-events-none"
            style={{ left: 0, top: crop.y, width: crop.x, height: crop.h }}
          />
          <div
            className="absolute bg-black/50 pointer-events-none"
            style={{
              left: crop.x + crop.w,
              top: crop.y,
              width: displaySize.w - crop.x - crop.w,
              height: crop.h,
            }}
          />
          <div
            className="absolute bg-black/50 pointer-events-none"
            style={{
              left: 0,
              top: crop.y + crop.h,
              width: "100%",
              height: displaySize.h - crop.y - crop.h,
            }}
          />

          {/* Crop area border */}
          <div
            role="group"
            tabIndex={0}
            aria-label={t("image.crop.area")}
            aria-describedby="crop-help"
            onKeyDown={handleAreaKeyDown}
            className="absolute border-2 border-white/80 cursor-move"
            style={{
              left: crop.x,
              top: crop.y,
              width: crop.w,
              height: crop.h,
            }}
            onMouseDown={(e) => startDrag("move", e)}
          />

          {/* Resize handles */}
          {handles.map(({ id, cursor, style }) => (
            <div
              key={id}
              aria-hidden="true"
              className="absolute w-2 h-2 bg-background border border-border rounded-sm z-10"
              style={{ ...style, cursor }}
              onMouseDown={(e) => startDrag(id, e)}
            />
          ))}
        </>
      )}

      <p id="crop-help" className="sr-only">{t("image.crop.help")}</p>

      {/* Apply / Cancel buttons */}
      {imgLoaded && (
        <div className="absolute bottom-3 left-1/2 -translate-x-1/2 flex gap-2 z-20 font-sans">
          <Button variant="primary" size="md"
            className="px-4 py-1.5 text-sm font-medium"
            onClick={handleApply}
          >
            {t("image.crop.apply")}
          </Button>
          <Button variant="secondary" size="md"
            // Over a picture it needs a full background.
            className="px-4 py-1.5 text-sm font-medium bg-secondary text-secondary-foreground hover:bg-accent"
            onClick={onCancel}
          >
            {t("image.crop.cancel")}
          </Button>
        </div>
      )}
    </div>
  );
}
