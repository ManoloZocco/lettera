import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import i18n from "@/i18n";
import { useAppStore } from "@/stores/app-store";
import { BackupRestorePanel } from "./BackupRestorePanel";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

const invoke = vi.hoisted(() => vi.fn());
const toast = vi.hoisted(() => ({ success: vi.fn(), error: vi.fn() }));
vi.mock("@tauri-apps/api/core", async (original) => ({ ...(await original<object>()), invoke }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ ask: () => Promise.resolve(true) }));
vi.mock("sonner", () => ({ toast }));

const manifest = {
  files: [{ name: "uno.md", key: "uno.md", originalPath: "/vault/uno.md", size: 5, modifiedAt: 1, source: "vault" }],
};
let restore: () => unknown;
let root: Root;
const host = document.createElement("div");

beforeAll(async () => void (await i18n.changeLanguage("it")));

beforeEach(() => {
  vi.clearAllMocks();
  invoke.mockImplementation(async (command: string) => {
    if (command === "read_directory")
      return [{ name: "2026-12-24_1000", path: "/copie/backup/2026-12-24_1000", isDirectory: true, children: [] }];
    if (command === "restore_file") return restore();
    if (/json/.test(command)) return manifest;
    if (command === "read_file") return JSON.stringify(manifest);
    return undefined;
  });
  const { settings } = useAppStore.getState();
  useAppStore.setState({ settings: { ...settings, backupFolder: "/copie" } });
  document.body.appendChild(host);
  root = createRoot(host);
});

afterEach(() => {
  act(() => root.unmount());
  host.remove();
});

async function restoreFirst() {
  const press = (button: HTMLButtonElement) =>
    act(async () => {
      button.click();
      await new Promise((done) => setTimeout(done, 20));
    });
  await act(async () => root.render(<BackupRestorePanel />));
  await press(host.querySelector("button")!);
  await press(host.querySelector<HTMLButtonElement>("#backup-snapshots button")!);
  await press(host.querySelector<HTMLButtonElement>('button[aria-label="Ripristina: uno.md"]')!);
}

it("rimette il file com'è nel backup, dicendo quanto deve essere grande", async () => {
  restore = () => undefined;
  await restoreFirst();
  expect(invoke).toHaveBeenCalledWith("restore_file", {
    source: "/copie/backup/2026-12-24_1000/uno.md",
    destination: "/vault/uno.md",
    size: 5,
  });
  expect(toast.success).toHaveBeenCalledOnce();
});

it("spiega che una copia svuotata non ha toccato il file", async () => {
  restore = () => Promise.reject("DAMAGED_COPY");
  await restoreFirst();
  expect(toast.error).toHaveBeenCalledWith("Impossibile ripristinare il file", {
    description: expect.stringContaining("il file non è stato toccato"),
  });
});

it("dice che il file è protetto, se non si può scrivere", async () => {
  restore = () => Promise.reject("READ_ONLY_FILE");
  await restoreFirst();
  expect(toast.error).toHaveBeenCalledWith("Impossibile ripristinare il file", {
    description: expect.stringMatching(/«uno\.md» è in sola lettura .* non è stato toccato/),
  });
});
