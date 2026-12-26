import { create } from "zustand";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { leaveForNextApp } from "@/lib/next-app";
import type { SyncPauseReason } from "@/lib/vault-sync";

export interface SyncStatus {
  /** The shareable space ticket. Null when sync is off. */
  space_id: string | null;
  peer_count: number;
  running: boolean;
}

export interface SyncDocumentMeta {
  id: string;
  title: string;
  /** Vault-relative key. Null for documents created before the vault. */
  path: string | null;
  created_at: number;
  updated_at: number;
}

/** Where the ticket is remembered so sync can resume after a restart. */
const TICKET_KEY = "lettera.sync.ticket";

/** How often the status is re-polled while sync is running. */
const POLL_INTERVAL_MS = 5000;

/** Whether this device is in a space, also one that it cannot reach now: the next start tries again. */
export function isInSpace(): boolean {
  const { status, loading } = useSyncStore.getState();
  return status.running || loading || loadSavedTicket() !== null;
}

function loadSavedTicket(): string | null {
  try {
    return localStorage.getItem(TICKET_KEY);
  } catch {
    return null;
  }
}

function saveTicket(ticket: string | null) {
  void leaveForNextApp("sync-ticket", ticket);
  try {
    if (ticket) {
      localStorage.setItem(TICKET_KEY, ticket);
    } else {
      localStorage.removeItem(TICKET_KEY);
    }
  } catch {
    // Storage unavailable (private mode, quota): sync still works for this
    // session, it just won't resume automatically next launch.
  }
}

const IDLE_STATUS: SyncStatus = {
  space_id: null,
  peer_count: 0,
  running: false,
};

interface SyncState {
  status: SyncStatus;
  loading: boolean;
  error: string | null;
  /** Set once the event listeners and polling are wired up. */
  initialized: boolean;
  /** Bumped whenever a peer changes a document, so views can refetch. */
  lastRemoteChange: number;
  /**
   * True while documents are deliberately not moving: no vault to sync, or a
   * vault that is not on this disk at the moment. The network stays up — this
   * is about the perimeter being unusable, not about the connection.
   */
  paused: boolean;
  pauseReason: SyncPauseReason | null;

  startSpace: () => Promise<void>;
  joinSpace: (spaceId: string) => Promise<void>;
  stopSpace: () => Promise<void>;
  rotateKey: () => Promise<void>;
  refreshStatus: () => Promise<void>;
  setPauseReason: (reason: SyncPauseReason | null) => void;
  initSync: () => Promise<UnlistenFn>;
}

export const useSyncStore = create<SyncState>((set, get) => ({
  status: IDLE_STATUS,
  loading: false,
  error: null,
  initialized: false,
  lastRemoteChange: 0,
  paused: false,
  pauseReason: null,

  startSpace: async () => {
    console.log("[Sync] startSpace called");
    set({ loading: true, error: null });
    try {
      const ticket = await invoke<string>("sync_start");
      console.log("[Sync] sync_start returned a ticket");
      saveTicket(ticket);
      set({
        status: { space_id: ticket, peer_count: 0, running: true },
        loading: false,
      });
    } catch (err) {
      console.error("[Sync] startSpace failed:", err);
      set({ error: String(err), loading: false });
    }
  },

  joinSpace: async (spaceId: string) => {
    console.log("[Sync] joinSpace called");
    set({ loading: true, error: null });
    try {
      // The backend returns a ticket that also lists this device, so it can
      // bootstrap the next one.
      const ticket = await invoke<string>("sync_join", { spaceId });
      console.log("[Sync] sync_join succeeded");
      saveTicket(ticket);
      set({
        status: { space_id: ticket, peer_count: 0, running: true },
        loading: false,
      });
    } catch (err) {
      console.error("[Sync] joinSpace failed:", err);
      set({ error: String(err), loading: false });
    }
  },

  stopSpace: async () => {
    console.log("[Sync] stopSpace called");
    set({ loading: true, error: null });
    try {
      await invoke("sync_stop");
      saveTicket(null);
      set({ status: IDLE_STATUS, loading: false });
    } catch (err) {
      console.error("[Sync] stopSpace failed:", err);
      set({ error: String(err), loading: false });
    }
  },

  rotateKey: async () => {
    console.log("[Sync] rotateKey called");
    set({ loading: true, error: null });
    try {
      // The space moves to a brand new key: every ticket shared so far stops
      // working, and the remaining devices must be re-added with the new one.
      // The old one goes first: if this fails, the next start must not go
      // back to the space that the user wanted to leave.
      saveTicket(null);
      const ticket = await invoke<string>("sync_rotate_key");
      saveTicket(ticket);
      set({
        status: { space_id: ticket, peer_count: 0, running: true },
        loading: false,
      });
    } catch (err) {
      console.error("[Sync] rotateKey failed:", err);
      set({ error: String(err), loading: false });
    }
  },

  setPauseReason: (reason) => set({ paused: reason !== null, pauseReason: reason }),

  refreshStatus: async () => {
    try {
      const status = await invoke<SyncStatus>("sync_status");
      set({ status });
    } catch (err) {
      console.error("[Sync] refreshStatus failed:", err);
    }
  },

  /**
   * Wire up backend events, resume a previously joined space, and start
   * polling. Returns a cleanup function.
   */
  initSync: async () => {
    if (get().initialized) {
      return () => {};
    }
    set({ initialized: true });

    const unlisteners: UnlistenFn[] = [];

    unlisteners.push(
      await listen<number>("sync://peers-changed", (event) => {
        set((state) => ({
          status: { ...state.status, peer_count: event.payload },
        }));
      })
    );

    // Sync is started and stopped from the settings window, so every window
    // learns about it through this event rather than from its own action.
    unlisteners.push(
      await listen<SyncStatus>("sync://state-changed", (event) => {
        set({ status: event.payload });
      })
    );

    unlisteners.push(
      await listen<SyncDocumentMeta>("sync://document-updated", (event) => {
        console.log("[Sync] Remote update for document", event.payload.id);
        set({ lastRemoteChange: Date.now() });
      })
    );

    unlisteners.push(
      await listen<SyncDocumentMeta>("sync://document-deleted", (event) => {
        console.log("[Sync] Remote deletion of document", event.payload.id);
        set({ lastRemoteChange: Date.now() });
      })
    );

    // Resume the saved space, if any. A ticket created by this device also
    // works here: the backend filters our own id out of the bootstrap list.
    const savedTicket = loadSavedTicket();
    // Also when the space cannot be reached now.
    void leaveForNextApp("sync-ticket", savedTicket);
    if (savedTicket) {
      console.log("[Sync] Resuming saved space");
      await get().joinSpace(savedTicket);
    } else {
      await get().refreshStatus();
    }

    const timer = setInterval(() => {
      if (get().status.running) {
        void get().refreshStatus();
      }
    }, POLL_INTERVAL_MS);

    return () => {
      clearInterval(timer);
      unlisteners.forEach((fn) => fn());
      set({ initialized: false });
    };
  },
}));
