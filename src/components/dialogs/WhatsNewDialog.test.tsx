import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => null) }));
vi.mock("@tauri-apps/api/app", () => ({ getVersion: vi.fn(async () => "0.2.79") }));
vi.mock("@/content/release-notes", async (importOriginal) => {
  const real = await importOriginal<typeof import("@/content/release-notes")>();
  const note = (version: string) => ({ version, date: "2026-12-13", highlights: [] });
  return { ...real, RELEASE_NOTES: [note("0.2.80"), note("0.2.78")] };
});

import { invoke } from "@tauri-apps/api/core";
import { useAppStore } from "@/stores/app-store";
import { WhatsNewDialog } from "./WhatsNewDialog";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const ALL_RELEASES_URL = "https://github.com/ManoloZocco/Lettera/releases";

describe("WhatsNewDialog", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    root = null;
    container = null;
    useAppStore.getState().setWhatsNewOpen(false);
  });

  async function renderOpenDialog() {
    useAppStore.getState().setWhatsNewOpen(true);
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    await act(async () => root!.render(<WhatsNewDialog />));
  }

  it("il titolo nomina l'ultima versione con novità, non quella installata", async () => {
    // The running 0.2.79 has no entry: the newest one up to it is 0.2.78.
    await renderOpenDialog();

    const title = document.querySelector("h2")?.textContent ?? "";
    expect(title).toContain("0.2.78");
    expect(title).not.toContain("0.2.79");
  });

  it("«Vedi tutte le release» si apre nel browser di sistema", async () => {
    await renderOpenDialog();

    const link = document.querySelector<HTMLAnchorElement>(`a[href="${ALL_RELEASES_URL}"]`);
    expect(link).not.toBeNull();
    // A target="_blank" link does nothing in the webview: no handler opens a
    // new window, so the app must hand the address to the system.
    const click = new MouseEvent("click", { bubbles: true, cancelable: true });
    await act(async () => {
      link!.dispatchEvent(click);
    });

    expect(click.defaultPrevented).toBe(true);
    expect(invoke).toHaveBeenCalledWith("open_external_url", { url: ALL_RELEASES_URL });
  });
});
