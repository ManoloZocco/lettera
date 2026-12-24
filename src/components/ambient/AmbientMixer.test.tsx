import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => {
  class Channel<T> {
    onmessage: (message: T) => void = () => {};
  }
  return { Channel, invoke: vi.fn() };
});

import { invoke } from "@tauri-apps/api/core";
import "@/i18n";
import { defaultAmbientMix } from "@/lib/ambient-mix";
import { useAmbientRuntime } from "@/lib/ambient-engine";
import { useAppStore } from "@/stores/app-store";
import { axeViolations } from "@/test/axe";
import { AmbientMixer } from "./AmbientMixer";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;
let container: HTMLDivElement;
let finishDownload: ((ok: boolean) => void) | null;

const settings = () => useAppStore.getState().settings;
const button = (name: string) =>
  [...container.querySelectorAll("button")].find((b) => b.getAttribute("aria-label") === name || b.textContent?.trim() === name)!;

async function render(context: "panel" | "settings" = "panel") {
  container = document.createElement("div");
  document.body.appendChild(container);
  root = createRoot(container);
  await act(async () => root.render(<AmbientMixer context={context} />));
}

beforeEach(() => {
  finishDownload = null;
  useAppStore.getState().loadSettings({ ambientMix: defaultAmbientMix(), ambientPlaying: false, ambientMixes: [] });
  useAmbientRuntime.setState({ status: {} });
  vi.mocked(invoke).mockImplementation(((cmd: string) => {
    if (cmd === "ambient_downloaded") return Promise.resolve(["rain-countryside"]);
    if (cmd === "ambient_download") {
      return new Promise<void>((resolve, reject) => {
        finishDownload = (ok) => (ok ? resolve() : reject("offline"));
      });
    }
    return Promise.resolve();
  }) as typeof invoke);
});

afterEach(() => {
  act(() => root.unmount());
  container.remove();
});

describe("AmbientMixer", () => {
  it("lists the seven channels with their switch, take and volume", async () => {
    await render();
    for (const name of ["Pioggia", "Temporale", "Caminetto", "Ruscello", "Onde", "Caffè", "Rumore"]) {
      const toggle = container.querySelector(`button[aria-pressed][data-channel-name="${name}"]`);
      expect(toggle, name).not.toBeNull();
      expect(container.querySelector(`input[aria-label="Volume ${name}"]`), name).not.toBeNull();
    }
    expect(container.querySelector('[aria-label="Variante Rumore"]')!.querySelectorAll("button")).toHaveLength(3);
  });

  it("turns a downloaded sound on, and starts playback", async () => {
    await render();
    const rain = container.querySelector<HTMLButtonElement>('button[data-channel-name="Pioggia"]')!;
    await act(async () => rain.click());
    expect(settings().ambientMix.rain.on).toBe(true);
    expect(settings().ambientPlaying).toBe(true);
    expect(rain.getAttribute("aria-pressed")).toBe("true");
    expect(container.querySelector<HTMLInputElement>('input[aria-label="Volume Pioggia"]')!.disabled).toBe(false);
  });

  it("keeps the volume of a channel that is off disabled", async () => {
    await render();
    expect(container.querySelector<HTMLInputElement>('input[aria-label="Volume Onde"]')!.disabled).toBe(true);
  });

  it("downloads a sound before turning it on, showing progress", async () => {
    await render();
    const cafe = container.querySelector<HTMLButtonElement>('button[data-channel-name="Caffè"]')!;
    expect(cafe.textContent).toContain("da scaricare");
    await act(async () => cafe.click());
    expect(settings().ambientMix.cafe.on).toBe(false);
    expect(container.querySelector('[role="progressbar"][aria-label="Download di Caffè"]')).not.toBeNull();
    await act(async () => finishDownload!(true));
    expect(settings().ambientMix.cafe.on).toBe(true);
    expect(container.querySelector('[role="progressbar"]')).toBeNull();
  });

  it("offers a retry when a download fails", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    await render();
    await act(async () => container.querySelector<HTMLButtonElement>('button[data-channel-name="Onde"]')!.click());
    await act(async () => finishDownload!(false));
    expect(container.textContent).toContain("Download non riuscito");
    expect(settings().ambientMix.waves.on).toBe(false);
    await act(async () => button("Riprova").click());
    await act(async () => finishDownload!(true));
    expect(settings().ambientMix.waves.on).toBe(true);
  });

  it("shows the progress and the failure of another take, and keeps the one it has", async () => {
    vi.spyOn(console, "error").mockImplementation(() => {});
    await render();
    await act(async () => container.querySelector<HTMLButtonElement>('button[data-channel-name="Pioggia"]')!.click());
    await act(async () => button("In cortile").click());
    expect(container.querySelector('[role="progressbar"][aria-label="Download di Pioggia"]')).not.toBeNull();
    await act(async () => finishDownload!(false));
    expect(container.textContent).toContain("Download non riuscito");
    expect(settings().ambientMix.rain).toMatchObject({ on: true, variant: "rain-countryside" });
    await act(async () => button("In campagna").click());
    expect(container.textContent).not.toContain("Download non riuscito");
    await act(async () => button("In cortile").click());
    await act(async () => finishDownload!(true));
    expect(settings().ambientMix.rain.variant).toBe("rain-courtyard");
  });

  it("toggles playback from the header", async () => {
    await render();
    await act(async () => button("Riproduci i suoni ambientali").click());
    expect(settings().ambientPlaying).toBe(true);
    await act(async () => button("Metti in pausa i suoni ambientali").click());
    expect(settings().ambientPlaying).toBe(false);
  });

  it("names the active saved mix, and falls back to custom once touched", async () => {
    await render();
    await act(async () => container.querySelector<HTMLButtonElement>('button[data-channel-name="Pioggia"]')!.click());
    expect(container.textContent).toContain("Mix personalizzato");
    await act(async () => {
      useAppStore.getState().saveAmbientMix("Sera");
    });
    expect(container.textContent).toContain("Sera");
    await act(async () => useAppStore.getState().setAmbientChannel("rain", { volume: 0.9 }));
    expect(container.textContent).toContain("Mix personalizzato");
  });

  it("shows when the engine could not play a channel that is on", async () => {
    await render();
    await act(async () => {
      useAppStore.getState().setAmbientChannel("storm", { on: true });
      useAppStore.getState().setAmbientPlaying(true);
      useAmbientRuntime.setState({ status: { storm: "error" } });
    });
    expect(container.querySelector('[data-channel-error="storm"]')?.textContent).toContain(
      "Impossibile riprodurre questo suono",
    );
  });

  it.each(["panel", "settings"] as const)("passes axe in the %s", async (context) => {
    await render(context);
    expect(await axeViolations(container)).toEqual([]);
  });
});
