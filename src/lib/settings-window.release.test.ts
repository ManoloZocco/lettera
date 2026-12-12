import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => {
  type Listener = (event: { payload?: unknown }) => void;
  const windows = new Map<string, FakeWindow>();
  const created: FakeWindow[] = [];
  const handlers = new Map<string, () => void>();
  // autoReady: a new window's page says it is ready right after the window exists
  const state = { desktop: true, autoReady: true };

  class FakeWindow {
    visible: boolean;
    private listeners = new Map<string, Listener[]>();
    show = vi.fn(async () => {
      this.visible = true;
    });
    setFocus = vi.fn(async () => {});
    isVisible = vi.fn(async () => this.visible);
    destroy = vi.fn(async () => {
      windows.delete(this.label);
      this.fire("tauri://destroyed");
    });

    constructor(
      public label: string,
      options: { visible?: boolean },
    ) {
      this.visible = options.visible !== false;
      windows.set(label, this);
      created.push(this);
      queueMicrotask(() => {
        this.fire("tauri://created");
        if (state.autoReady) handlers.get("settings://ready")?.();
      });
    }

    once(event: string, listener: Listener) {
      this.listeners.set(event, [...(this.listeners.get(event) ?? []), listener]);
      return Promise.resolve(() => {});
    }

    fire(event: string) {
      const listeners = this.listeners.get(event) ?? [];
      this.listeners.delete(event);
      listeners.forEach((listener) => listener({}));
    }

    static getByLabel = async (label: string) => windows.get(label) ?? null;
  }

  return { FakeWindow, windows, created, handlers, state };
});

vi.mock("@tauri-apps/api/webviewWindow", () => ({ WebviewWindow: fake.FakeWindow }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (event: string, handler: () => void) => {
    fake.handlers.set(event, handler);
    return () => fake.handlers.delete(event);
  }),
  once: vi.fn(async (event: string, handler: () => void) => {
    const fire = () => {
      fake.handlers.delete(event);
      handler();
    };
    fake.handlers.set(event, fire);
    return () => {
      if (fake.handlers.get(event) === fire) fake.handlers.delete(event);
    };
  }),
  emitTo: vi.fn(async () => {}),
}));
vi.mock("@/lib/tauri", () => ({ isTauriDesktop: () => fake.state.desktop }));

type SettingsWindowModule = typeof import("./settings-window");

/** Lets dynamic imports and promise chains settle; the fake clock only drives setTimeout. */
async function settle() {
  for (let i = 0; i < 10; i++) await new Promise<void>((resolve) => setImmediate(resolve));
}

async function load(): Promise<SettingsWindowModule> {
  vi.resetModules();
  return import("./settings-window");
}

describe("settings window created on demand and released", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    fake.windows.clear();
    fake.created.length = 0;
    fake.handlers.clear();
    fake.state.desktop = true;
    fake.state.autoReady = true;
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it("releases a window prepared for a click that never came", async () => {
    const sw = await load();
    sw.prewarmSettingsWindow();
    await settle();
    const win = fake.windows.get(sw.SETTINGS_WINDOW_LABEL);
    expect(win?.visible).toBe(false);

    await vi.advanceTimersByTimeAsync(sw.SETTINGS_RELEASE_AFTER_MS - 1);
    await settle();
    expect(win?.destroy).not.toHaveBeenCalled();

    await vi.advanceTimersByTimeAsync(1);
    await settle();
    expect(win?.destroy).toHaveBeenCalledOnce();
    expect(fake.windows.has(sw.SETTINGS_WINDOW_LABEL)).toBe(false);
  });

  it("opening the prepared window cancels its release", async () => {
    const sw = await load();
    sw.prewarmSettingsWindow();
    await settle();
    await sw.openSettingsWindow();
    const win = fake.windows.get(sw.SETTINGS_WINDOW_LABEL);
    expect(win?.show).toHaveBeenCalledOnce();

    await vi.advanceTimersByTimeAsync(sw.SETTINGS_RELEASE_AFTER_MS * 2);
    await settle();
    expect(win?.destroy).not.toHaveBeenCalled();
    expect(fake.created).toHaveLength(1);
  });

  it("releases the window some time after it hides itself, unless it is reopened", async () => {
    const sw = await load();
    const stop = sw.watchSettingsWindowRelease();
    await settle();
    await sw.openSettingsWindow();
    const win = fake.windows.get(sw.SETTINGS_WINDOW_LABEL)!;

    // closed, then reopened before the deadline: kept
    win.visible = false;
    fake.handlers.get(sw.SETTINGS_HIDDEN_EVENT)?.();
    await vi.advanceTimersByTimeAsync(sw.SETTINGS_RELEASE_AFTER_MS / 2);
    await sw.openSettingsWindow();
    await vi.advanceTimersByTimeAsync(sw.SETTINGS_RELEASE_AFTER_MS);
    await settle();
    expect(win.destroy).not.toHaveBeenCalled();

    // closed and left alone: released
    win.visible = false;
    fake.handlers.get(sw.SETTINGS_HIDDEN_EVENT)?.();
    await vi.advanceTimersByTimeAsync(sw.SETTINGS_RELEASE_AFTER_MS);
    await settle();
    expect(win.destroy).toHaveBeenCalledOnce();
    stop();
  });

  it("never releases a visible window", async () => {
    const sw = await load();
    await sw.openSettingsWindow();
    sw.scheduleSettingsWindowRelease();
    await vi.advanceTimersByTimeAsync(sw.SETTINGS_RELEASE_AFTER_MS);
    await settle();
    expect(fake.windows.get(sw.SETTINGS_WINDOW_LABEL)?.destroy).not.toHaveBeenCalled();
  });

  it("after a release, the next open creates a new window", async () => {
    const sw = await load();
    sw.prewarmSettingsWindow();
    await settle();
    await vi.advanceTimersByTimeAsync(sw.SETTINGS_RELEASE_AFTER_MS);
    await settle();
    expect(fake.windows.size).toBe(0);

    sw.prewarmSettingsWindow();
    await settle();
    expect(fake.created).toHaveLength(2);
    await sw.openSettingsWindow();
    expect(fake.windows.get(sw.SETTINGS_WINDOW_LABEL)?.visible).toBe(true);
  });

  it("an open during a release waits for it and creates a new window", async () => {
    const sw = await load();
    sw.prewarmSettingsWindow();
    await settle();
    const first = fake.windows.get(sw.SETTINGS_WINDOW_LABEL)!;
    // the release has started (timer fired) but the window is not gone yet
    let finishDestroy!: () => void;
    first.destroy = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          finishDestroy = () => {
            fake.windows.delete(first.label);
            first.fire("tauri://destroyed");
            resolve();
          };
        }),
    );
    await vi.advanceTimersByTimeAsync(sw.SETTINGS_RELEASE_AFTER_MS);
    await settle();
    expect(first.destroy).toHaveBeenCalledOnce();

    const opening = sw.openSettingsWindow();
    await settle();
    finishDestroy();
    await opening;
    expect(fake.created).toHaveLength(2);
    expect(fake.windows.get(sw.SETTINGS_WINDOW_LABEL)).toBe(fake.created[1]);
    expect(fake.created[1]?.visible).toBe(true);
  });

  it("a window opened from nothing is shown only once its page is ready", async () => {
    fake.state.autoReady = false;
    const sw = await load();
    const opening = sw.openSettingsWindow();
    await settle();
    const win = fake.windows.get(sw.SETTINGS_WINDOW_LABEL)!;
    expect(win.visible).toBe(false);
    expect(win.show).not.toHaveBeenCalled();

    fake.handlers.get(sw.SETTINGS_READY_EVENT)?.();
    await opening;
    expect(win.visible).toBe(true);
    expect(win.setFocus).toHaveBeenCalled();
  });

  it("shows the window anyway when its page never says it is ready", async () => {
    fake.state.autoReady = false;
    const sw = await load();
    const opening = sw.openSettingsWindow();
    await settle();
    const win = fake.windows.get(sw.SETTINGS_WINDOW_LABEL)!;

    await vi.advanceTimersByTimeAsync(sw.SETTINGS_READY_TIMEOUT_MS - 1);
    await settle();
    expect(win.visible).toBe(false);

    await vi.advanceTimersByTimeAsync(1);
    await opening;
    expect(win.visible).toBe(true);
    expect(fake.handlers.has(sw.SETTINGS_READY_EVENT)).toBe(false);
  });

  it("a window prepared a moment before the click waits for its page too", async () => {
    fake.state.autoReady = false;
    const sw = await load();
    sw.prewarmSettingsWindow();
    await settle();
    const win = fake.windows.get(sw.SETTINGS_WINDOW_LABEL)!;

    const opening = sw.openSettingsWindow();
    await settle();
    expect(win.show).not.toHaveBeenCalled();

    fake.handlers.get(sw.SETTINGS_READY_EVENT)?.();
    await opening;
    expect(win.show).toHaveBeenCalledOnce();
    expect(fake.created).toHaveLength(1);
  });

  it("does nothing outside the desktop app", async () => {
    fake.state.desktop = false;
    const sw = await load();
    sw.prewarmSettingsWindow();
    await settle();
    expect(fake.created).toHaveLength(0);
  });
});
