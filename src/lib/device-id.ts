import { leaveForNextApp } from "@/lib/next-app";

/**
 * An identifier for this installation, so counts that travel between devices
 * can say who counted what.
 *
 * It lives in localStorage, which never leaves the machine: the configuration
 * can sit in a synced vault and would hand the same id to every device. Losing
 * it is harmless: the words already counted stay under the old id.
 */
const STORAGE_KEY = "lettera-device-id";

let cached: string | null = null;

export function getDeviceId(): string {
  if (cached) return cached;
  try {
    cached = localStorage.getItem(STORAGE_KEY);
    if (!cached) {
      cached = crypto.randomUUID();
      localStorage.setItem(STORAGE_KEY, cached);
    }
    void leaveForNextApp("device-id", cached);
  } catch {
    // No storage: an id for this run is still one that nobody else has.
    cached ??= crypto.randomUUID();
  }
  return cached;
}
