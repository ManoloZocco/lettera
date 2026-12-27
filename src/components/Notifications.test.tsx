import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { toast } from "sonner";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { Notifications } from "./Notifications";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

describe("Notifications", () => {
  let root: Root;

  beforeEach(() => {
    const container = document.createElement("div");
    document.body.appendChild(container);
    root = createRoot(container);
  });

  afterEach(() => {
    act(() => root.unmount());
    document.body.innerHTML = "";
    document.documentElement.removeAttribute("data-theme");
  });

  async function show(text: string) {
    act(() => root.render(<Notifications />));
    await act(async () => void toast.error(text));
    await vi.waitFor(() => expect(document.body.textContent).toContain(text));
  }

  it("follows the theme of the app, also when it changes", async () => {
    document.documentElement.setAttribute("data-theme", "nord");
    await show("No");
    const theme = () => document.querySelector("[data-sonner-toaster]")?.getAttribute("data-theme");
    expect(theme()).toBe("dark");
    await act(async () => document.documentElement.setAttribute("data-theme", "sepia"));
    await vi.waitFor(() => expect(theme()).toBe("light"));
  });

  it("names the close button in the language of the app", async () => {
    await show("Again");
    const name = () => document.querySelector("[data-close-button]")?.getAttribute("aria-label");
    await vi.waitFor(() => expect(name()).toBe(i18n.t("common.close")));
  });
});
