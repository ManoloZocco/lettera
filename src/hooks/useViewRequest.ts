import { useEffect, useRef } from "react";
import { useAppStore } from "@/stores/app-store";

/**
 * Runs `run` for each new request made through the store (find, go to line, thesaurus) while `paneIndex` is the active
 * pane. The store keeps the last request: one made before this view was there was for another view, and is left alone.
 */
export function useViewRequest<T extends { nonce: number }>(
  request: T | null,
  paneIndex: 0 | 1 | undefined,
  run: (request: T) => void,
): void {
  const seen = useRef(request);
  useEffect(() => {
    if (!request || seen.current === request) return;
    seen.current = request;
    if (paneIndex !== undefined && useAppStore.getState().activePaneIndex !== paneIndex) return;
    run(request);
    // Only a new request runs it, not a new `run`.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [request, paneIndex]);
}
