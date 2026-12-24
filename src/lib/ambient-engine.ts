import { create } from "zustand";
import type { AmbientMix } from "./ambient-mix";
import { createAudioContext } from "./audio-context";
import {
  AMBIENT_CHANNEL_IDS,
  AmbientNotDownloadedError,
  downloadAmbient,
  isRecordedAmbient,
  loadAmbientSamples,
  type AmbientSamples,
  type AmbientVariant,
  type ChannelId,
  type NoiseId,
  type RecordedAmbientId,
} from "./ambient-sounds";

/**
 * Plays the ambient mix: one looping source per channel, each through its own
 * gain, into a master gain.
 *
 *   source → fade → channel gain ─┐
 *   source → fade → channel gain ─┼→ master gain → output
 *
 * What changes between two states of the mix is worked out by `planAmbient`,
 * a pure function; the engine only carries the plan out, with fades so that
 * nothing ever clicks or jumps. Only the main window plays: the mixer panel
 * and Settings change the mix in the store, and `useAudio` hands it here.
 */

// ── Plan ─────────────────────────────────────────────────

export type PlayingChannels = Partial<Record<ChannelId, { variant: AmbientVariant; volume: number }>>;

export interface AmbientTarget {
  playing: boolean;
  /** Master volume, 0–1. */
  volume: number;
  channels: AmbientMix;
}

export type AmbientAction =
  | { type: "start"; channel: ChannelId; variant: AmbientVariant; volume: number }
  | { type: "stop"; channel: ChannelId }
  | { type: "swap"; channel: ChannelId; variant: AmbientVariant }
  | { type: "setVolume"; channel: ChannelId; volume: number };

/**
 * The actions that take what is playing to the target, in channel order. A
 * paused mix wants every channel stopped; a channel on at volume zero keeps
 * playing, silently, so turning it back up does not reload it.
 */
export function planAmbient(current: PlayingChannels, target: AmbientTarget): AmbientAction[] {
  const actions: AmbientAction[] = [];
  for (const channel of AMBIENT_CHANNEL_IDS) {
    const now = current[channel];
    const want = target.playing && target.channels[channel].on ? target.channels[channel] : null;
    if (!now && want) {
      actions.push({ type: "start", channel, variant: want.variant, volume: want.volume });
    } else if (now && !want) {
      actions.push({ type: "stop", channel });
    } else if (now && want) {
      if (now.variant !== want.variant) actions.push({ type: "swap", channel, variant: want.variant });
      if (now.volume !== want.volume) actions.push({ type: "setVolume", channel, volume: want.volume });
    }
  }
  return actions;
}

// ── Live status, for the mixer panel ─────────────────────

export type ChannelStatus = "idle" | "loading" | "playing" | "error";

export const useAmbientRuntime = create<{ status: Partial<Record<ChannelId, ChannelStatus>> }>(() => ({
  status: {},
}));

function setStatus(channel: ChannelId, status: ChannelStatus) {
  useAmbientRuntime.setState((s) => ({ status: { ...s.status, [channel]: status } }));
}

// ── Noises (generated as seamless loops) ─────────────────

/** Paul Kellet's economy pink-noise filter. */
function makePinkSource(random: () => number): () => number {
  let b0 = 0, b1 = 0, b2 = 0;
  return () => {
    const white = random() * 2 - 1;
    b0 = 0.99765 * b0 + white * 0.099046;
    b1 = 0.963 * b1 + white * 0.2965164;
    b2 = 0.57 * b2 + white * 1.0526913;
    return b0 + b1 + b2 + white * 0.1848;
  };
}

/** Leaky integrator over white noise: the -6 dB/octave of brown noise. */
function makeBrownSource(random: () => number): () => number {
  let b = 0;
  return () => (b = (b + 0.02 * (random() * 2 - 1)) / 1.02);
}

/**
 * Scales measured so each noise plays at -23 LUFS, the loudness the recorded
 * loops are mastered to (scripts/ambient/build.py): adding brown noise to rain
 * does not drown it.
 */
const NOISE_SOURCES: Record<NoiseId, { make: (random: () => number) => () => number; scale: number }> = {
  whitenoise: { make: (random) => () => random() * 2 - 1, scale: 0.085 },
  pinknoise: { make: makePinkSource, scale: 0.042 },
  brownnoise: { make: makeBrownSource, scale: 1.48 },
};

/** Long enough that no rhythm of the noise is heard repeating. */
const NOISE_LOOP_SECONDS = 20;

/**
 * Fills `data` with a loop of noise. The noise goes on past the end and fades there
 * into the beginning, so the first sample is the one that follows the last. The two
 * parts are unrelated: their powers add up, not their levels.
 */
export function renderNoise(
  data: Float32Array,
  sampleRate: number,
  type: NoiseId,
  random: () => number = Math.random,
): void {
  const { make, scale } = NOISE_SOURCES[type];
  const next = make(random);
  for (let i = 0; i < data.length; i++) data[i] = next() * scale;
  const seam = Math.min(Math.floor(sampleRate * 0.25), Math.floor(data.length / 4));
  for (let i = 0; i < seam; i++) {
    const t = i / seam;
    data[i] = data[i]! * Math.sqrt(t) + next() * scale * Math.sqrt(1 - t);
  }
}

// ── Loading ──────────────────────────────────────────────

/** De-interleaves decoded samples into an AudioBuffer at their own rate. */
function toAudioBuffer(ctx: BaseAudioContext, samples: AmbientSamples): AudioBuffer {
  const { channels, sampleRate, data } = samples;
  const frames = data.length / channels;
  const buffer = ctx.createBuffer(channels, frames, sampleRate);
  for (let c = 0; c < channels; c++) {
    const out = buffer.getChannelData(c);
    for (let i = 0, j = c; i < frames; i++, j += channels) out[i] = data[j]!;
  }
  return buffer;
}

/**
 * A recorded loop missing from the cache (a cleared cache, a saved mix with
 * sounds never downloaded on this machine) is downloaded first: the sound
 * starts a moment later instead of not at all.
 */
async function loadRecorded(ctx: BaseAudioContext, id: RecordedAmbientId): Promise<AudioBuffer> {
  try {
    return toAudioBuffer(ctx, await loadAmbientSamples(id));
  } catch (err) {
    if (!(err instanceof AmbientNotDownloadedError)) throw err;
    await downloadAmbient(id);
    return toAudioBuffer(ctx, await loadAmbientSamples(id));
  }
}

async function defaultLoadBuffer(ctx: BaseAudioContext, variant: AmbientVariant): Promise<AudioBuffer> {
  if (isRecordedAmbient(variant)) return loadRecorded(ctx, variant);
  const buffer = ctx.createBuffer(1, Math.floor(ctx.sampleRate * NOISE_LOOP_SECONDS), ctx.sampleRate);
  renderNoise(buffer.getChannelData(0), ctx.sampleRate, variant);
  return buffer;
}

// ── Engine ───────────────────────────────────────────────

const FADE_IN_SECONDS = 1.5;
const FADE_OUT_SECONDS = 0.4;
const CROSSFADE_SECONDS = 1.5;
/** Time constant of volume changes: quick, but a dragged slider does not crackle. */
const VOLUME_TIME_CONSTANT = 0.05;
/**
 * How long a decoded loop no channel uses is kept: switching a sound back on
 * within this is instant, and memory does not grow with every sound tried.
 */
export const BUFFER_RELEASE_MS = 120_000;

interface Voice {
  variant: AmbientVariant;
  source: AudioBufferSourceNode;
  fade: GainNode;
}

interface ChannelNode {
  gain: GainNode;
  voice: Voice | null;
  /** What the channel should be playing (null = stopped), even while it loads. */
  variant: AmbientVariant | null;
  volume: number;
  /** Bumped by every start, swap and stop: a load that finishes late is dropped. */
  request: number;
}

interface CachedBuffer {
  buffer: Promise<AudioBuffer>;
  users: number;
  releaseTimer?: ReturnType<typeof setTimeout>;
}

export interface AmbientEngineDeps {
  createContext?: () => AudioContext;
  loadBuffer?: (ctx: BaseAudioContext, variant: AmbientVariant) => Promise<AudioBuffer>;
}

export class AmbientEngine {
  private ctx: AudioContext | null = null;
  private master: GainNode | null = null;
  private masterVolume: number | null = null;
  private channels = new Map<ChannelId, ChannelNode>();
  private buffers = new Map<AmbientVariant, CachedBuffer>();
  /** The last mix asked for, to play again on a new output device. */
  private lastTarget: AmbientTarget | null = null;
  private readonly createContext: () => AudioContext;
  private readonly loadBuffer: (ctx: BaseAudioContext, variant: AmbientVariant) => Promise<AudioBuffer>;

  constructor(deps: AmbientEngineDeps = {}) {
    this.createContext = deps.createContext ?? createAudioContext;
    this.loadBuffer = deps.loadBuffer ?? defaultLoadBuffer;
  }

  /** Brings what plays to `target`. Cheap to call on every change of the mix. */
  apply(target: AmbientTarget): void {
    this.lastTarget = target;
    const actions = planAmbient(this.current(), target);
    const wantsSound = target.playing && Object.values(target.channels).some((c) => c.on);
    if (!this.ctx && !wantsSound) return;

    const ctx = this.context();
    if (this.masterVolume === null) {
      this.master!.gain.setValueAtTime(target.volume, ctx.currentTime);
    } else if (this.masterVolume !== target.volume) {
      this.master!.gain.setTargetAtTime(target.volume, ctx.currentTime, VOLUME_TIME_CONSTANT);
    }
    this.masterVolume = target.volume;

    for (const action of actions) {
      switch (action.type) {
        case "start":
          this.start(action.channel, action.variant, action.volume);
          break;
        case "stop":
          this.stop(action.channel);
          break;
        case "swap":
          this.swap(action.channel, action.variant);
          break;
        case "setVolume":
          this.setVolume(action.channel, action.volume);
          break;
      }
    }
    // Sources started while the context waits for a user gesture are
    // scheduled now and heard as soon as it resumes.
    if (wantsSound && ctx.state === "suspended") void ctx.resume().catch(() => {});
  }

  /**
   * Moves the mix to a new context, on the output device in use now: a
   * context stays on the device it was created on (see audio-context.ts). The
   * decoded loops are kept, so nothing is downloaded or decoded again.
   */
  resetOutput(): void {
    const old = this.ctx;
    if (!old) return;
    for (const node of this.channels.values()) {
      node.request++; // a loop still loading for the old context lands nowhere
      if (node.voice) {
        this.release(node.voice.variant);
        node.voice = null;
      }
    }
    this.channels.clear();
    this.ctx = null;
    this.master = null;
    this.masterVolume = null;
    void old.close().catch(() => {});
    if (this.lastTarget) this.apply(this.lastTarget);
  }

  unlock(): void {
    if (this.ctx && this.ctx.state === "suspended") void this.ctx.resume().catch(() => {});
  }

  /** Resumes the context on the first gesture, which Web Audio requires. */
  attachUserGestureUnlock(): () => void {
    if (typeof window === "undefined") return () => {};
    const events = ["pointerdown", "keydown", "click", "touchstart"] as const;
    const onGesture = () => this.unlock();
    events.forEach((ev) => window.addEventListener(ev, onGesture, true));
    return () => events.forEach((ev) => window.removeEventListener(ev, onGesture, true));
  }

  private current(): PlayingChannels {
    const out: PlayingChannels = {};
    for (const [id, node] of this.channels) {
      if (node.variant) out[id] = { variant: node.variant, volume: node.volume };
    }
    return out;
  }

  private context(): AudioContext {
    if (!this.ctx) {
      this.ctx = this.createContext();
      this.master = this.ctx.createGain();
      this.master.connect(this.ctx.destination);
    }
    return this.ctx;
  }

  private node(channel: ChannelId): ChannelNode {
    let node = this.channels.get(channel);
    if (!node) {
      const gain = this.context().createGain();
      gain.connect(this.master!);
      node = { gain, voice: null, variant: null, volume: 0, request: 0 };
      this.channels.set(channel, node);
    }
    return node;
  }

  private start(channel: ChannelId, variant: AmbientVariant, volume: number) {
    const node = this.node(channel);
    const ctx = this.context();
    node.gain.gain.setValueAtTime(volume, ctx.currentTime);
    node.volume = volume;
    this.play(channel, node, variant, FADE_IN_SECONDS);
  }

  private swap(channel: ChannelId, variant: AmbientVariant) {
    const node = this.node(channel);
    // The old take keeps playing until the new one is ready, then they cross.
    this.play(channel, node, variant, CROSSFADE_SECONDS);
  }

  private play(channel: ChannelId, node: ChannelNode, variant: AmbientVariant, fadeSeconds: number) {
    const request = ++node.request;
    node.variant = variant;
    setStatus(channel, "loading");
    this.acquire(variant).then(
      (buffer) => {
        if (request !== node.request) {
          this.release(variant);
          return;
        }
        const ctx = this.context();
        const now = ctx.currentTime;
        const source = ctx.createBufferSource();
        source.buffer = buffer;
        source.loop = true;
        const fade = ctx.createGain();
        fade.gain.setValueAtTime(0, now);
        fade.gain.linearRampToValueAtTime(1, now + fadeSeconds);
        source.connect(fade);
        fade.connect(node.gain);
        source.start(0);
        if (node.voice) this.fadeOut(node.voice, fadeSeconds);
        node.voice = { variant, source, fade };
        setStatus(channel, "playing");
      },
      (err) => {
        if (request !== node.request) return;
        console.error(`Failed to play ambient sound "${variant}":`, err);
        if (node.voice) {
          this.fadeOut(node.voice, FADE_OUT_SECONDS);
          node.voice = null;
        }
        setStatus(channel, "error");
      },
    );
  }

  private stop(channel: ChannelId) {
    const node = this.channels.get(channel);
    if (!node) return;
    node.request++;
    node.variant = null;
    if (node.voice) {
      this.fadeOut(node.voice, FADE_OUT_SECONDS);
      node.voice = null;
    }
    setStatus(channel, "idle");
  }

  private setVolume(channel: ChannelId, volume: number) {
    const node = this.node(channel);
    node.volume = volume;
    node.gain.gain.setTargetAtTime(volume, this.context().currentTime, VOLUME_TIME_CONSTANT);
  }

  private fadeOut(voice: Voice, seconds: number) {
    const now = this.context().currentTime;
    const { fade, source } = voice;
    fade.gain.cancelScheduledValues(now);
    fade.gain.setValueAtTime(fade.gain.value, now);
    fade.gain.linearRampToValueAtTime(0, now + seconds);
    source.stop(now + seconds);
    source.onended = () => fade.disconnect();
    this.release(voice.variant);
  }

  private acquire(variant: AmbientVariant): Promise<AudioBuffer> {
    let entry = this.buffers.get(variant);
    if (!entry) {
      const buffer = this.loadBuffer(this.context(), variant);
      entry = { buffer, users: 0 };
      this.buffers.set(variant, entry);
      // A failed load is forgotten, so the next attempt loads again.
      buffer.catch(() => {
        if (this.buffers.get(variant) === entry) this.buffers.delete(variant);
      });
    }
    clearTimeout(entry.releaseTimer);
    entry.releaseTimer = undefined;
    entry.users++;
    return entry.buffer;
  }

  private release(variant: AmbientVariant) {
    const entry = this.buffers.get(variant);
    if (!entry) return;
    entry.users = Math.max(0, entry.users - 1);
    if (entry.users > 0) return;
    clearTimeout(entry.releaseTimer);
    entry.releaseTimer = setTimeout(() => {
      if (this.buffers.get(variant) === entry && entry.users === 0) this.buffers.delete(variant);
    }, BUFFER_RELEASE_MS);
  }
}

export const ambientEngine = new AmbientEngine();
