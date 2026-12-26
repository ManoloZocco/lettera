import { beforeEach, describe, expect, it, vi } from "vitest";

const mocks = vi.hoisted(() => ({ hasAnother: true, stopFails: false, answer: "", asked: 0, calls: [] as string[] }));
vi.mock("@tauri-apps/api/core", () => ({
  invoke: async (command: string) => {
    mocks.calls.push(command);
    if (command === "sync_stop" && mocks.stopFails) throw new Error("no");
    return command === "sync_has_another_vault" ? mocks.hasAnother : null;
  },
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({
  message: async () => {
    mocks.asked++;
    return mocks.answer;
  },
}));

import i18n from "@/i18n";
import { useAppStore } from "@/stores/app-store";
import { useSyncStore } from "@/stores/sync-store";
import { changeVault } from "./change-vault";

const saved = new Map<string, string>();
vi.stubGlobal("localStorage", {
  getItem: (key: string) => saved.get(key) ?? null,
  setItem: (key: string, value: string) => void saved.set(key, value),
  removeItem: (key: string) => void saved.delete(key),
});

const vault = () => useAppStore.getState().settings.vaultFolder;

describe("another vault", () => {
  beforeEach(() => {
    Object.assign(mocks, { hasAnother: true, stopFails: false, answer: "Cancel", asked: 0, calls: [] });
    saved.clear();
    useAppStore.setState((s) => ({ settings: { ...s.settings, vaultFolder: "/primo" } }));
    useSyncStore.setState({ ...useSyncStore.getInitialState(), status: { space_id: "x", peer_count: 1, running: true } });
  });

  it("stays the one of before if the user cancels", async () => {
    await changeVault("/secondo");
    expect([vault(), mocks.calls]).toEqual(["/primo", ["sync_has_another_vault"]]);
  });

  it("is merged with the first one if the user says so", async () => {
    mocks.answer = i18n.t("sync.otherVault.merge");
    await changeVault("/secondo");
    expect([vault(), mocks.calls]).toEqual(["/secondo", ["sync_has_another_vault"]]);
  });

  it("leaves the space, and forgets the documents of the first one", async () => {
    mocks.answer = i18n.t("sync.otherVault.leave");
    saved.set("lettera.sync.ticket", "x");
    await changeVault("/secondo");
    expect([vault(), mocks.calls]).toEqual(["/secondo", ["sync_has_another_vault", "sync_stop", "leave_for_next_app", "sync_forget_vault"]]);
    expect(saved.size).toBe(0);
  });

  it("does not change if the space cannot be left", async () => {
    Object.assign(mocks, { answer: i18n.t("sync.otherVault.leave"), stopFails: true });
    vi.spyOn(console, "error").mockImplementation(() => {});
    await changeVault("/secondo");
    expect([vault(), mocks.calls]).toEqual(["/primo", ["sync_has_another_vault", "sync_stop"]]);
  });

  it("asks also in a space that cannot be reached now", async () => {
    useSyncStore.setState(useSyncStore.getInitialState());
    saved.set("lettera.sync.ticket", "x");
    await changeVault("/secondo");
    expect([vault(), mocks.asked]).toEqual(["/primo", 1]);
  });

  it("does not ask without a space, or with nothing to mix", async () => {
    useSyncStore.setState(useSyncStore.getInitialState());
    await changeVault("/secondo");
    expect([vault(), mocks.calls]).toEqual(["/secondo", ["sync_has_another_vault", "sync_forget_vault"]]);
    mocks.hasAnother = false;
    await changeVault("/terzo");
    expect([vault(), mocks.asked]).toEqual(["/terzo", 0]);
  });
});
