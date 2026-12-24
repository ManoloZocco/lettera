import { useCallback, useEffect, useRef, useState } from "react";
import {
  channelOfVariant,
  downloadAmbient,
  isRecordedAmbient,
  listDownloadedAmbient,
  type AmbientVariant,
  type ChannelId,
  type RecordedAmbientId,
} from "@/lib/ambient-sounds";

export interface AmbientDownloads {
  downloaded: ReadonlySet<RecordedAmbientId>;
  /** Downloads in flight, 0–1. */
  progress: Partial<Record<RecordedAmbientId, number>>;
  failed: ReadonlySet<RecordedAmbientId>;
  /** The take last asked for on each channel: it may still be on its way, or have failed. */
  wanted: Partial<Record<ChannelId, AmbientVariant>>;
  /**
   * Runs `apply` at once for a noise or a sound already downloaded; otherwise
   * downloads the sound first and runs `apply` when it is in, so the window
   * that plays it never waits on a file that is not there. A later choice on
   * the same channel cancels the pending `apply`.
   */
  ensure: (variant: AmbientVariant, apply: () => void) => void;
}

/** The recorded sounds' downloads, as the mixer drives them. */
export function useAmbientDownloads(): AmbientDownloads {
  const [downloaded, setDownloaded] = useState<ReadonlySet<RecordedAmbientId>>(new Set());
  const [progress, setProgress] = useState<Partial<Record<RecordedAmbientId, number>>>({});
  const [failed, setFailed] = useState<ReadonlySet<RecordedAmbientId>>(new Set());
  const [wanted, setWanted] = useState<Partial<Record<ChannelId, AmbientVariant>>>({});
  // Read synchronously by `ensure`, which may run twice before a re-render.
  const downloadedRef = useRef<Set<RecordedAmbientId>>(new Set());
  const inFlight = useRef(new Set<RecordedAmbientId>());
  const latest = useRef(new Map<ChannelId, AmbientVariant>());
  const pendingApply = useRef(new Map<RecordedAmbientId, () => void>());

  useEffect(() => {
    let cancelled = false;
    listDownloadedAmbient()
      .then((ids) => {
        if (cancelled) return;
        for (const id of ids) downloadedRef.current.add(id);
        setDownloaded(new Set(downloadedRef.current));
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);

  const ensure = useCallback((variant: AmbientVariant, apply: () => void) => {
    const channel = channelOfVariant(variant);
    if (channel) {
      latest.current.set(channel, variant);
      setWanted((w) => (w[channel] === variant ? w : { ...w, [channel]: variant }));
    }
    if (!isRecordedAmbient(variant) || downloadedRef.current.has(variant)) {
      apply();
      return;
    }

    pendingApply.current.set(variant, apply);
    setFailed((f) => {
      if (!f.has(variant)) return f;
      const next = new Set(f);
      next.delete(variant);
      return next;
    });
    if (inFlight.current.has(variant)) return;
    inFlight.current.add(variant);
    setProgress((p) => ({ ...p, [variant]: 0 }));

    const stillWanted = () => !channel || latest.current.get(channel) === variant;
    downloadAmbient(variant, ({ downloaded: done, total }) =>
      setProgress((p) => ({ ...p, [variant]: total > 0 ? done / total : 0 })),
    )
      .then(() => {
        downloadedRef.current.add(variant);
        setDownloaded(new Set(downloadedRef.current));
        const run = pendingApply.current.get(variant);
        if (run && stillWanted()) run();
      })
      .catch((err) => {
        console.error(`Failed to download ambient sound "${variant}":`, err);
        setFailed((f) => new Set(f).add(variant));
      })
      .finally(() => {
        inFlight.current.delete(variant);
        pendingApply.current.delete(variant);
        setProgress((p) => {
          const next = { ...p };
          delete next[variant];
          return next;
        });
      });
  }, []);

  return { downloaded, progress, failed, wanted, ensure };
}
