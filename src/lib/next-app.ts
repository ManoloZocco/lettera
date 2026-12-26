import { invoke } from "@tauri-apps/api/core";

/**
 * Leaves on the disk what only the WebView has, with the names that the app in
 * Rust looks for: when it takes the place of this one it cannot read
 * localStorage, and the user would have to join the space again.
 */
export async function leaveForNextApp(name: "sync-ticket" | "device-id", value: string | null): Promise<void> {
  try {
    await invoke("leave_for_next_app", { name, value });
  } catch (err) {
    // This app does not need it.
    console.warn(`Could not leave ${name} for the next app:`, err);
  }
}
