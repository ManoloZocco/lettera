import { invoke } from "@tauri-apps/api/core";
import { toast } from "sonner";
import { beforeAll, beforeEach, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { useAppStore } from "@/stores/app-store";
import { moveIntoFolder } from "./move-into-folder";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("sonner", () => ({ toast: { success: vi.fn(), error: vi.fn() } }));

beforeAll(async () => void (await i18n.changeLanguage("it")));
beforeEach(() => vi.clearAllMocks());

it("se nella cartella c'è già un file con quel nome lo dice, e le schede restano dove sono", async () => {
  vi.mocked(invoke).mockRejectedValue("FILE_EXISTS");
  const renameTabPath = vi.spyOn(useAppStore.getState(), "renameTabPath");
  await moveIntoFolder("/note/uno.md", "/note/altre");
  await vi.waitFor(() => expect(toast.error).toHaveBeenCalled());
  expect(toast.error).toHaveBeenCalledWith("Impossibile spostare", {
    description: "C'è già un file con questo nome. Scegline un altro.",
  });
  expect(renameTabPath).not.toHaveBeenCalled();
  expect(toast.success).not.toHaveBeenCalled();
});
