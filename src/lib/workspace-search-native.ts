import type { SearchHit, SearchOptions } from "@/lib/workspace-search";

export type SearchEvent =
  | { type: "results"; hits: SearchHit[] }
  | { type: "done"; totalHits: number; fileCount: number }
  | { type: "error"; message: string };

/**
 * True when running inside the Tauri webview. We can't rely on the historical
 * `window.__TAURI__` object (Tauri 2 stopped exposing it); `__TAURI_INTERNALS__`
 * is the shim the `@tauri-apps/api` bundle installs at startup.
 */
export function isTauriSearchAvailable(): boolean {
  return (
    typeof window !== "undefined" &&
    ("__TAURI_INTERNALS__" in window || "__TAURI__" in window)
  );
}

/**
 * Run a workspace search against the native (ripgrep-powered) Tauri command.
 * Results stream back via the provided `onEvent` callback; the returned
 * Promise resolves when the search is over, or rejects if the query is not a
 * valid regular expression.
 */
export async function nativeWorkspaceSearch(
  root: string,
  query: string,
  options: SearchOptions,
  onEvent: (ev: SearchEvent) => void,
): Promise<void> {
  const { invoke, Channel } = await import("@tauri-apps/api/core");
  const channel = new Channel<SearchEvent>();
  channel.onmessage = (msg) => onEvent(msg);
  await invoke("workspace_search", { root, query, options, channel });
}
