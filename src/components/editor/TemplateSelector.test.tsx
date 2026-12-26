import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { TemplateSelector } from "./TemplateSelector";

describe("TemplateSelector", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });

  it.each([
    ["it", "Note riunione", "# Note della riunione — "],
    ["en", "Meeting Notes", "# Meeting Notes — "],
  ])("starts a document in the language of the app (%s)", async (language, name, title) => {
    await i18n.changeLanguage(language);
    const container = document.body.appendChild(document.createElement("div"));
    const root = createRoot(container);
    const onSelect = vi.fn();
    act(() => root.render(<TemplateSelector visible onClose={() => {}} onSelect={onSelect} />));
    const button = Array.from(document.querySelectorAll("button")).find((b) => b.textContent?.startsWith(name));
    act(() => button!.click());
    const content = onSelect.mock.calls[0]![0] as string;
    expect(content.startsWith(title)).toBe(true);
    expect(content).toContain(String(new Date().getFullYear()));
    expect(content).not.toContain("{{");
    act(() => root.unmount());
  });
});
