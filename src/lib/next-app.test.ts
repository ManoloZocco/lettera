import { beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const saved = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (key: string) => saved.get(key) ?? null,
  setItem: (key: string, value: string) => void saved.set(key, value),
  removeItem: (key: string) => void saved.delete(key),
});

import { useSyncStore } from "@/stores/sync-store";

const left = () => invoke.mock.calls.filter(([command]) => command === "leave_for_next_app").map(([, args]) => args);

describe("what is left on the disk for the next app", () => {
  beforeEach(() => {
    vi.resetModules();
    saved.clear();
    invoke.mockReset();
  });

  it("follows the ticket of the space", async () => {
    invoke.mockImplementation(async (command: string) => (command === "sync_start" ? "uno" : command === "sync_rotate_key" ? "due" : undefined));
    const { startSpace, rotateKey, stopSpace } = useSyncStore.getState();
    await startSpace();
    await rotateKey();
    await stopSpace();
    expect(left().map(({ value }) => value)).toEqual(["uno", null, "due", null]);
    expect(left().every(({ name }) => name === "sync-ticket")).toBe(true);
  });

  it("has the ticket of who was already in a space, also without a network", async () => {
    saved.set("lettera.sync.ticket", "vecchio");
    invoke.mockImplementation(async (command: string) => {
      if (command === "sync_join") throw new Error("offline");
    });
    const stop = await useSyncStore.getState().initSync();
    stop();
    expect(left()).toEqual([{ name: "sync-ticket", value: "vecchio" }]);
  });

  it("has the id of this device, and does not stop it if it cannot be written", async () => {
    invoke.mockRejectedValue(new Error("read only"));
    const { getDeviceId } = await import("@/lib/device-id");
    const id = getDeviceId();
    expect(getDeviceId()).toBe(id);
    expect(left()).toEqual([{ name: "device-id", value: id }]);
  });
});
