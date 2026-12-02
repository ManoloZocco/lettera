import { useSyncExternalStore } from "react";
import { perfMonitor } from "@/lib/debug/perf-monitor";
import { takeEarlyKeys } from "@/lib/early-keys";

/**
 * The moment of startup from which the user can type: the first view (the
 * editor with the caret, the code view, the start screen) is on screen.
 *
 * What is not needed to write the first word waits for it: dialogs that are
 * still closed, typing sounds, sync, backups, the update check. Until then
 * the page spends its time on the editor alone. See docs/perf/avvio.md.
 */
let ready = false;
const waiters = new Set<() => void>();
// Bumped by resetWriteReadyForTests, so that a mark still waiting for its frame
// from a previous test does not land in the next one.
let generation = 0;

export function isWriteReady(): boolean {
  return ready;
}

export function markWriteReady(): void {
  if (ready) return;
  ready = true;
  perfMonitor.mark("lettera:write-ready");
  // A first view that takes no text (the start screen, an image) leaves the
  // early keys where they are: they are dropped, and keys reach the page again.
  takeEarlyKeys();
  const pending = [...waiters];
  waiters.clear();
  pending.forEach((run) => run());
}

/**
 * Marks the moment after the frame being drawn now, so that the work waiting
 * for it starts once the view that called it is on screen.
 */
export function markWriteReadyAfterPaint(): void {
  if (ready) return;
  const mine = generation;
  requestAnimationFrame(() =>
    setTimeout(() => {
      if (mine === generation) markWriteReady();
    }, 0),
  );
}

/** Runs `run` once the user can type; straight away if they already can. */
export function onWriteReady(run: () => void): () => void {
  if (ready) {
    run();
    return () => {};
  }
  waiters.add(run);
  return () => waiters.delete(run);
}

export function useWriteReady(): boolean {
  return useSyncExternalStore(onWriteReady, isWriteReady, isWriteReady);
}

export function resetWriteReadyForTests(): void {
  ready = false;
  waiters.clear();
  generation++;
}
