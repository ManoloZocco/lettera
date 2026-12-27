import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CardExportPopover } from "./CardExportPopover";
import { DEFAULT_CARD_SETTINGS, type ExportOptions } from "./types";

vi.mock("react-i18next", () => ({
  useTranslation: () => ({ t: (key: string, fallback?: unknown) => (typeof fallback === "string" ? fallback : key) }),
  initReactI18next: { type: "3rdParty", init: () => {} },
}));

describe("CardExportPopover", () => {
  let root: Root | null = null;
  let container: HTMLDivElement | null = null;

  afterEach(() => {
    act(() => root?.unmount());
    container?.remove();
    root = null;
    container = null;
  });

  function render(options: Partial<ExportOptions> = {}) {
    container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
    act(() => {
      root?.render(
        <CardExportPopover
          options={{ ...DEFAULT_CARD_SETTINGS.exportOptions, scope: "all", ...options }}
          onChange={() => {}}
          onExport={() => {}}
          isExporting={false}
        />,
      );
    });
  }

  it("tells that the button opens a dialog, and whether it is open", () => {
    render();
    const button = container!.querySelector<HTMLButtonElement>("button")!;
    expect(button.getAttribute("aria-haspopup")).toBe("dialog");
    expect(button.getAttribute("aria-expanded")).toBe("false");
    act(() => button.click());
    expect(button.getAttribute("aria-expanded")).toBe("true");
    expect(container!.querySelector('[role="dialog"]')).not.toBeNull();
  });

  it("closes on Escape and hands the focus back to the button", () => {
    render();
    const button = container!.querySelector<HTMLButtonElement>("button")!;
    act(() => button.click());
    act(() => {
      document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    });
    expect(button.getAttribute("aria-expanded")).toBe("false");
    expect(document.activeElement).toBe(button);
  });

  it("marks the chosen format and offers the ZIP option as a named checkbox", () => {
    render();
    act(() => container!.querySelector<HTMLButtonElement>("button")!.click());
    const pressed = container!.querySelectorAll("[role='group'] [aria-pressed='true']");
    expect(pressed.length).toBeGreaterThan(0);
    const zip = container!.querySelector('[role="checkbox"]')!;
    expect(zip.getAttribute("aria-label")).toBe("ZIP archive");
  });

  it("shows PDF as the chosen format, without the options a PDF does not have", () => {
    render({ format: "pdf" });
    act(() => container!.querySelector<HTMLButtonElement>("button")!.click());
    const pressed = Array.from(container!.querySelectorAll("[aria-pressed='true']"), (el) => el.textContent);
    expect(pressed).toEqual(["pdf", "All"]);
    expect(container!.querySelector('[role="checkbox"]')).toBeNull();
  });
});
