import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ Channel: class {}, invoke: vi.fn() }));

import { defaultAmbientMix, type AmbientMix } from "./ambient-mix";
import type { AmbientVariant } from "./ambient-sounds";
import {
  AmbientEngine,
  BUFFER_RELEASE_MS,
  planAmbient,
  renderNoise,
  useAmbientRuntime,
  type AmbientTarget,
} from "./ambient-engine";

const target = (patch: Partial<AmbientMix> = {}, playing = true, volume = 0.8): AmbientTarget => ({
  playing,
  volume,
  channels: { ...defaultAmbientMix(), ...patch },
});
const on = (variant: AmbientVariant, volume = 0.5) => ({ on: true, volume, variant });

describe("planAmbient", () => {
  it("starts a channel switched on", () => {
    expect(planAmbient({}, target({ rain: on("rain-courtyard", 0.4) }))).toEqual([
      { type: "start", channel: "rain", variant: "rain-courtyard", volume: 0.4 },
    ]);
  });

  it("stops everything when paused, keeping nothing", () => {
    const current = { rain: { variant: "rain-countryside" as const, volume: 0.5 }, noise: { variant: "pinknoise" as const, volume: 0.2 } };
    expect(planAmbient(current, target({ rain: on("rain-countryside") }, false))).toEqual([
      { type: "stop", channel: "rain" },
      { type: "stop", channel: "noise" },
    ]);
  });

  it("swaps a channel whose take changed and moves a volume", () => {
    const current = { rain: { variant: "rain-countryside" as const, volume: 0.5 }, cafe: { variant: "cafe-tokyo" as const, volume: 0.5 } };
    expect(
      planAmbient(current, target({ rain: on("rain-courtyard"), cafe: on("cafe-tokyo", 0.2) })),
    ).toEqual([
      { type: "swap", channel: "rain", variant: "rain-courtyard" },
      { type: "setVolume", channel: "cafe", volume: 0.2 },
    ]);
  });

  it("keeps a channel at volume zero playing", () => {
    const current = { waves: { variant: "waves-steady" as const, volume: 0.5 } };
    expect(planAmbient(current, target({ waves: on("waves-steady", 0) }))).toEqual([
      { type: "setVolume", channel: "waves", volume: 0 },
    ]);
  });

  it("does nothing when nothing changed", () => {
    const current = { storm: { variant: "storm-distant" as const, volume: 0.3 } };
    expect(planAmbient(current, target({ storm: on("storm-distant", 0.3) }))).toEqual([]);
  });

  it("recalls a mix as one plan, in channel order", () => {
    const current = { rain: { variant: "rain-countryside" as const, volume: 0.5 }, waves: { variant: "waves-steady" as const, volume: 0.5 } };
    expect(
      planAmbient(current, target({ rain: on("rain-courtyard"), fireplace: on("fireplace-room", 0.3) })),
    ).toEqual([
      { type: "swap", channel: "rain", variant: "rain-courtyard" },
      { type: "start", channel: "fireplace", variant: "fireplace-room", volume: 0.3 },
      { type: "stop", channel: "waves" },
    ]);
  });
});

// ── A Web Audio stand-in that records what the engine schedules ──

type Call = [string, ...number[]];

class FakeParam {
  value = 1;
  calls: Call[] = [];
  setValueAtTime(v: number, t: number) { this.calls.push(["set", v, t]); this.value = v; }
  linearRampToValueAtTime(v: number, t: number) { this.calls.push(["ramp", v, t]); }
  setTargetAtTime(v: number, t: number, c: number) { this.calls.push(["target", v, t, c]); }
  cancelScheduledValues(t: number) { this.calls.push(["cancel", t]); }
}

class FakeGain {
  gain = new FakeParam();
  disconnected = false;
  connect() {}
  disconnect() { this.disconnected = true; }
}

class FakeSource {
  buffer: unknown = null;
  loop = false;
  started = false;
  stoppedAt: number | null = null;
  onended: (() => void) | null = null;
  connect() {}
  disconnect() {}
  start() { this.started = true; }
  stop(t = 0) { this.stoppedAt = t; }
}

class FakeContext {
  currentTime = 10;
  state = "running";
  destination = {};
  sources: FakeSource[] = [];
  gains: FakeGain[] = [];
  createGain() { const g = new FakeGain(); this.gains.push(g); return g; }
  createBufferSource() { const s = new FakeSource(); this.sources.push(s); return s; }
  resume() { this.state = "running"; return Promise.resolve(); }
  closed = false;
  close() { this.closed = true; this.state = "closed"; return Promise.resolve(); }
}

function deferred<T>() {
  let resolve!: (v: T) => void;
  let reject!: (e: unknown) => void;
  const promise = new Promise<T>((res, rej) => { resolve = res; reject = rej; });
  return { promise, resolve, reject };
}

const flush = () => new Promise((r) => setTimeout(r, 0));

describe("AmbientEngine", () => {
  let ctx: FakeContext;
  let loads: Map<string, ReturnType<typeof deferred<AudioBuffer>>[]>;
  let engine: AmbientEngine;

  const load = (variant: AmbientVariant) => {
    const d = deferred<AudioBuffer>();
    loads.set(variant, [...(loads.get(variant) ?? []), d]);
    return d.promise;
  };
  const finish = (variant: string, i = 0) => loads.get(variant)![i]!.resolve({ variant } as unknown as AudioBuffer);
  const playingSources = () => ctx.sources.filter((s) => s.started && s.stoppedAt === null);

  beforeEach(() => {
    ctx = new FakeContext();
    loads = new Map();
    useAmbientRuntime.setState({ status: {} });
    engine = new AmbientEngine({
      createContext: () => ctx as unknown as AudioContext,
      loadBuffer: (_c, v) => load(v),
    });
  });

  afterEach(() => vi.useRealTimers());

  it("fades a started channel in over 1.5 s, looping", async () => {
    engine.apply(target({ rain: on("rain-countryside", 0.4) }));
    expect(useAmbientRuntime.getState().status.rain).toBe("loading");
    finish("rain-countryside");
    await flush();
    const [source] = ctx.sources;
    expect(source!.started).toBe(true);
    expect(source!.loop).toBe(true);
    const fade = ctx.gains.find((g) => g.gain.calls.some((c) => c[0] === "ramp" && c[1] === 1))!;
    expect(fade.gain.calls).toContainEqual(["set", 0, 10]);
    expect(fade.gain.calls).toContainEqual(["ramp", 1, 11.5]);
    expect(useAmbientRuntime.getState().status.rain).toBe("playing");
  });

  it("moves the mix to a new context when the output device changes, keeping the decoded loops", async () => {
    // A context stays on the device it was created on: after a switch to
    // other speakers it would play into the old, missing one.
    const contexts: FakeContext[] = [];
    const moving = new AmbientEngine({
      createContext: () => {
        const c = new FakeContext();
        contexts.push(c);
        return c as unknown as AudioContext;
      },
      loadBuffer: (_c, v) => load(v),
    });
    moving.apply(target({ rain: on("rain-countryside", 0.4) }));
    finish("rain-countryside");
    await flush();
    moving.resetOutput();
    await flush();
    expect(contexts).toHaveLength(2);
    expect(contexts[0]!.closed).toBe(true);
    expect(contexts[1]!.sources.some((s) => s.started && s.loop)).toBe(true);
    expect(loads.get("rain-countryside")).toHaveLength(1);
    expect(useAmbientRuntime.getState().status.rain).toBe("playing");
  });

  it("opens no context on a device change when nothing ever played", () => {
    let created = 0;
    const idle = new AmbientEngine({ createContext: () => (created++, new FakeContext() as unknown as AudioContext) });
    idle.resetOutput();
    expect(created).toBe(0);
  });

  it("fades a stopped channel out over 0.4 s", async () => {
    engine.apply(target({ rain: on("rain-countryside") }));
    finish("rain-countryside");
    await flush();
    engine.apply(target());
    expect(ctx.sources[0]!.stoppedAt).toBeCloseTo(10.4);
    expect(useAmbientRuntime.getState().status.rain).toBe("idle");
  });

  it("crossfades to a new take over 1.5 s once it is loaded", async () => {
    engine.apply(target({ rain: on("rain-countryside") }));
    finish("rain-countryside");
    await flush();
    engine.apply(target({ rain: on("rain-courtyard") }));
    expect(ctx.sources[0]!.stoppedAt).toBeNull(); // the old take plays until the new one is ready
    finish("rain-courtyard");
    await flush();
    expect(ctx.sources[1]!.started).toBe(true);
    expect(ctx.sources[0]!.stoppedAt).toBeCloseTo(11.5);
  });

  it("drops a load that finishes after the channel was switched off", async () => {
    engine.apply(target({ storm: on("storm-distant") }));
    engine.apply(target());
    finish("storm-distant");
    await flush();
    expect(ctx.sources).toHaveLength(0);
  });

  it("ends a quick on-off-on with a single playing source", async () => {
    engine.apply(target({ cafe: on("cafe-tokyo") }));
    engine.apply(target());
    engine.apply(target({ cafe: on("cafe-tokyo") }));
    finish("cafe-tokyo");
    await flush();
    expect(playingSources()).toHaveLength(1);
  });

  it("marks a channel that cannot load as failed and plays the others", async () => {
    engine.apply(target({ rain: on("rain-countryside"), waves: on("waves-steady") }));
    loads.get("rain-countryside")![0]!.reject(new Error("offline"));
    finish("waves-steady");
    await flush();
    expect(useAmbientRuntime.getState().status.rain).toBe("error");
    expect(useAmbientRuntime.getState().status.waves).toBe("playing");
    expect(playingSources()).toHaveLength(1);
  });

  it("moves channel and master volumes with a short ramp", async () => {
    engine.apply(target({ noise: on("brownnoise", 0.5) }, true, 0.8));
    finish("brownnoise");
    await flush();
    engine.apply(target({ noise: on("brownnoise", 0.2) }, true, 0.3));
    const targets = ctx.gains.flatMap((g) => g.gain.calls).filter((c) => c[0] === "target");
    expect(targets).toContainEqual(["target", 0.2, 10, 0.05]);
    expect(targets).toContainEqual(["target", 0.3, 10, 0.05]);
  });

  it("keeps a buffer for two minutes after it was last used, then lets it go", async () => {
    vi.useFakeTimers();
    engine.apply(target({ rain: on("rain-countryside") }));
    finish("rain-countryside");
    await vi.advanceTimersByTimeAsync(0);
    engine.apply(target());
    await vi.advanceTimersByTimeAsync(BUFFER_RELEASE_MS - 1000);
    engine.apply(target({ rain: on("rain-countryside") }));
    await vi.advanceTimersByTimeAsync(0);
    expect(loads.get("rain-countryside")).toHaveLength(1); // reused, not reloaded
    engine.apply(target());
    await vi.advanceTimersByTimeAsync(BUFFER_RELEASE_MS + 1000);
    engine.apply(target({ rain: on("rain-countryside") }));
    expect(loads.get("rain-countryside")).toHaveLength(2); // released, loaded again
  });
});

describe("ambient noises", () => {
  function seeded(seed: number): () => number {
    let s = seed;
    return () => ((s = (s * 1103515245 + 12345) % 2 ** 31) / 2 ** 31);
  }

  function rms(data: Float32Array): number {
    return Math.sqrt(data.reduce((sum, x) => sum + x * x, 0) / data.length);
  }

  it.each(["whitenoise", "pinknoise", "brownnoise"] as const)("renders %s at a sane, bounded level", (type) => {
    const data = new Float32Array(48000 * 2);
    renderNoise(data, 48000, type, seeded(7));
    expect(data.every(Number.isFinite)).toBe(true);
    const level = rms(data);
    expect(level).toBeGreaterThan(0.01);
    expect(level).toBeLessThan(0.2);
    expect(Math.max(...data.map(Math.abs))).toBeLessThan(1);
  });

  it("joins the end of a loop to its start without a jump", () => {
    const data = new Float32Array(48000 * 2);
    renderNoise(data, 48000, "brownnoise", seeded(3));
    let largest = 0;
    for (let i = 1; i < data.length; i++) largest = Math.max(largest, Math.abs(data[i]! - data[i - 1]!));
    expect(Math.abs(data[0]! - data[data.length - 1]!)).toBeLessThanOrEqual(largest);
  });

  // One step of brown noise is small: a jump, wherever it is, clicks at every turn of the loop.
  it("has no jump inside the loop either", () => {
    const data = new Float32Array(48000);
    renderNoise(data, 48000, "brownnoise", seeded(3));
    let largest = Math.abs(data[0]! - data[data.length - 1]!);
    for (let i = 1; i < data.length; i++) largest = Math.max(largest, Math.abs(data[i]! - data[i - 1]!));
    expect(largest).toBeLessThan(0.06);
  });
});
