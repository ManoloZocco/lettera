import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => {
  class Channel<T> {
    onmessage: (message: T) => void = () => {};
  }
  return { Channel, invoke: vi.fn() };
});
vi.mock("@tauri-apps/plugin-process", () => ({ relaunch: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { relaunch } from "@tauri-apps/plugin-process";
import { Editor } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import i18n from "@/i18n";
import { NEW_FILE } from "@/lib/path-utils";
import { registerCodeView } from "@/lib/code-view-registry";
import { useAppStore, type PaneState, type Tab } from "@/stores/app-store";
import {
  checkForUpdates,
  describeUpdateProgress,
  installUpdate,
  installUpdateSafely,
  unsavedWorkBeforeRestart,
  updateProgressFraction,
  type UpdateProgress,
} from "./updater";

const mockInvoke = vi.mocked(invoke);
const mockRelaunch = vi.mocked(relaunch);

const MB = 1_048_576;

/** Makes the native command replay `events` on the channel it was handed. */
function nativeInstallEmits(events: UpdateProgress[], result: string | null) {
  mockInvoke.mockImplementation(async (_cmd, args) => {
    const channel = (args as { onEvent: { onmessage: (e: UpdateProgress) => void } }).onEvent;
    for (const event of events) channel.onmessage(event);
    return result;
  });
}

/** Undone after each test, even a failed one: editors, registered views. */
const cleanups: (() => void)[] = [];

beforeEach(async () => {
  vi.clearAllMocks();
  await i18n.changeLanguage("it");
});

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
});

describe("updateProgressFraction", () => {
  it("measures a download with a known length", () => {
    expect(
      updateProgressFraction({ type: "downloading", version: "1.0.0", downloaded: 5 * MB, total: 20 * MB }),
    ).toBe(0.25);
  });

  it("has nothing to measure without a length or outside the download", () => {
    expect(
      updateProgressFraction({ type: "downloading", version: "1.0.0", downloaded: MB, total: null }),
    ).toBeNull();
    expect(updateProgressFraction({ type: "installing", version: "1.0.0" })).toBeNull();
  });
});

describe("describeUpdateProgress", () => {
  it("says how much of the download is done", () => {
    expect(
      describeUpdateProgress({
        type: "downloading",
        version: "0.2.31",
        downloaded: 4.5 * MB,
        total: 18 * MB,
      }),
    ).toBe("Scarico Lettera 0.2.31: 25% (4,5 di 18,0 MB)");
  });

  it("falls back to the size when the server sends no length", () => {
    expect(
      describeUpdateProgress({ type: "downloading", version: "0.2.31", downloaded: 3 * MB, total: null }),
    ).toBe("Scarico Lettera 0.2.31: 3,0 MB");
  });

  it("names the install and restart steps", () => {
    expect(describeUpdateProgress({ type: "installing", version: "0.2.31" })).toBe(
      "Installo Lettera 0.2.31…",
    );
    expect(describeUpdateProgress({ type: "restarting", version: "0.2.31" })).toBe(
      "Riavvio Lettera…",
    );
  });
});

describe("installUpdate", () => {
  it("forwards native progress, then restarts", async () => {
    const native: UpdateProgress[] = [
      { type: "checking" },
      { type: "downloading", version: "0.2.31", downloaded: MB, total: 2 * MB },
      { type: "installing", version: "0.2.31" },
    ];
    nativeInstallEmits(native, "0.2.31");
    const seen: UpdateProgress[] = [];

    await expect(installUpdate("stable", (p) => seen.push(p))).resolves.toBe("0.2.31");

    expect(mockInvoke).toHaveBeenCalledWith(
      "check_and_install_channel_update",
      expect.objectContaining({ channel: "stable" }),
    );
    expect(seen).toEqual([...native, { type: "restarting", version: "0.2.31" }]);
    expect(mockRelaunch).toHaveBeenCalledOnce();
  });

  it("does not restart when there is nothing to install", async () => {
    nativeInstallEmits([{ type: "checking" }], null);

    await expect(installUpdate("stable", () => {})).resolves.toBeNull();
    expect(mockRelaunch).not.toHaveBeenCalled();
  });

  it("lets a failed download reach the caller", async () => {
    mockInvoke.mockRejectedValue("Update install failed: connection reset");

    await expect(installUpdate("stable", () => {})).rejects.toBe(
      "Update install failed: connection reset",
    );
    expect(mockRelaunch).not.toHaveBeenCalled();
  });
});

function tab(id: string, path: string, isUnsaved: boolean): Tab {
  return { id, path, title: id, content: `<p>${id}</p>`, isUnsaved };
}

function setPanes(left: Tab[], right: Tab[] = []) {
  const panes: [PaneState, PaneState] = [
    { tabs: left, activeTabId: left[0]?.id ?? null },
    { tabs: right, activeTabId: right[0]?.id ?? null },
  ];
  useAppStore.setState({ panes, tabs: left, activePaneIndex: 0, editor: null, editorsByPane: [null, null] });
}

/** Records native commands and the relaunch in the order they happen. */
function recordCalls(installs: string | null): string[] {
  const calls: string[] = [];
  mockInvoke.mockImplementation(async (cmd) => {
    calls.push(cmd);
    return cmd === "check_and_install_channel_update" ? installs : null;
  });
  mockRelaunch.mockImplementation(async () => {
    calls.push("relaunch");
  });
  return calls;
}

describe("checkForUpdates", () => {
  it("chiede solo se c'è una versione e non installa", async () => {
    const calls = recordCalls(null);
    mockInvoke.mockImplementation(async (cmd) => {
      calls.push(cmd);
      return cmd === "check_channel_update_available" ? "0.2.48" : null;
    });

    await expect(checkForUpdates({ channel: "stable" })).resolves.toBe("0.2.48");

    expect(mockInvoke).toHaveBeenCalledWith("check_channel_update_available", { channel: "stable" });
    expect(calls).not.toContain("check_and_install_channel_update");
    expect(mockRelaunch).not.toHaveBeenCalled();
  });
});

describe("unsavedWorkBeforeRestart", () => {
  it("conta fogli senza titolo e documenti", () => {
    const panes: PaneState[] = [
      { tabs: [tab("nuovo", NEW_FILE, true), tab("a", "/a.md", true)], activeTabId: "nuovo" },
      { tabs: [tab("b", "/b.md", false)], activeTabId: "b" },
    ];
    expect(unsavedWorkBeforeRestart(panes)).toEqual({ untitled: 1, named: 1, cardMode: [] });
  });

  it("conta a parte i documenti in Card Mode, per nome del file e una volta per file", () => {
    const card: Tab = { ...tab("c", "/x/Capitolo.md", true), isCardMode: true };
    const panes: PaneState[] = [
      { tabs: [card, tab("a", "/a.md", true)], activeTabId: "c" },
      { tabs: [{ ...card, id: "c-destra" }, { ...tab("n", NEW_FILE, true), isCardMode: true }], activeTabId: "n" },
    ];
    expect(unsavedWorkBeforeRestart(panes)).toEqual({ untitled: 1, named: 1, cardMode: ["Capitolo.md"] });
  });
});

describe("installUpdateSafely", () => {
  it("con un foglio senza titolo non salvato l'aggiornamento non parte", async () => {
    setPanes([tab("nuovo", NEW_FILE, true)]);
    const calls = recordCalls("0.2.48");
    const confirm = vi.fn(async () => true);

    await expect(installUpdateSafely("stable", () => {}, confirm)).resolves.toEqual({ status: "blocked" });

    expect(calls).toEqual([]);
    expect(confirm).not.toHaveBeenCalled();
  });

  it("con un documento in Card Mode non salvato l'aggiornamento non parte e non chiede conferma", async () => {
    setPanes([{ ...tab("c", "/c.md", true), isCardMode: true }, tab("a", "/a.md", true)]);
    const calls = recordCalls("0.2.48");
    const confirm = vi.fn(async () => true);

    await expect(installUpdateSafely("stable", () => {}, confirm)).resolves.toEqual({
      status: "cardModeUnsaved",
      documents: ["c.md"],
    });

    expect(confirm).not.toHaveBeenCalled();
    expect(calls).toEqual([]);
  });

  it("con documenti non salvati prima salva, poi installa", async () => {
    setPanes([tab("a", "/a.md", true)]);
    const calls = recordCalls("0.2.48");
    const confirm = vi.fn(async () => true);

    await expect(installUpdateSafely("stable", () => {}, confirm)).resolves.toEqual({ status: "installed" });

    expect(confirm).toHaveBeenCalledOnce();
    const saved = calls.indexOf("atomic_write_file");
    const installed = calls.indexOf("check_and_install_channel_update");
    expect(saved).toBeGreaterThanOrEqual(0);
    expect(installed).toBeGreaterThan(saved);
    expect(calls.indexOf("relaunch")).toBeGreaterThan(installed);
  });

  it("un documento in sola lettura ferma l'aggiornamento, che lo nomina, e l'editor torna modificabile", async () => {
    setPanes([tab("a", "/a.md", true), tab("b", "/b.md", true)]);
    const editor = new Editor({ extensions: [StarterKit], content: "<p>a</p>" });
    cleanups.push(() => editor.destroy());
    useAppStore.setState({ editor: editor as never, editorsByPane: [editor as never, null] });
    const calls: string[] = [];
    mockInvoke.mockImplementation(async (cmd, args) => {
      calls.push(cmd);
      if (cmd === "atomic_write_file" && (args as { path: string }).path === "/a.md") throw "READ_ONLY_FILE";
      return null;
    });

    await expect(installUpdateSafely("stable", () => {}, async () => true)).resolves.toEqual({
      status: "saveFailed",
      readOnly: ["a.md"],
      others: [],
    });
    expect(calls).not.toContain("check_and_install_channel_update");
    expect(editor.isEditable).toBe(true);
  });

  it("un salvataggio fallito per un altro motivo ferma l'aggiornamento, che lo nomina", async () => {
    setPanes([tab("a", "/a.md", true)]);
    const calls: string[] = [];
    mockInvoke.mockImplementation(async (cmd) => {
      calls.push(cmd);
      if (cmd === "atomic_write_file") throw "Failed to write temp file /a.md.1.0.tmp: No space left on device";
      return null;
    });

    await expect(installUpdateSafely("stable", () => {}, async () => true)).resolves.toEqual({
      status: "saveFailed",
      readOnly: [],
      others: ["a.md"],
    });
    expect(calls).not.toContain("check_and_install_channel_update");
  });

  it("con cause diverse ogni documento sta nella sua lista", async () => {
    setPanes([tab("a", "/a.md", true), tab("b", "/b.md", true)]);
    mockInvoke.mockImplementation(async (cmd, args) => {
      if (cmd !== "atomic_write_file") return null;
      throw (args as { path: string }).path === "/a.md" ? "READ_ONLY_FILE" : "Failed to rename: Input/output error";
    });

    await expect(installUpdateSafely("stable", () => {}, async () => true)).resolves.toEqual({
      status: "saveFailed",
      readOnly: ["a.md"],
      others: ["b.md"],
    });
  });

  it("se l'utente annulla non installa", async () => {
    setPanes([tab("a", "/a.md", true)]);
    const calls = recordCalls("0.2.48");

    await expect(installUpdateSafely("stable", () => {}, async () => false)).resolves.toEqual({ status: "cancelled" });

    expect(calls).not.toContain("check_and_install_channel_update");
    expect(calls).not.toContain("atomic_write_file");
    expect(mockRelaunch).not.toHaveBeenCalled();
  });

  it("durante l'installazione l'editor non accetta modifiche, poi torna modificabile", async () => {
    setPanes([tab("b", "/b.md", false)]);
    const editor = new Editor({ extensions: [StarterKit], content: "<p>testo</p>" });
    cleanups.push(() => editor.destroy());
    useAppStore.setState({ editor: editor as never, editorsByPane: [editor as never, null] });
    let editableWhileInstalling: boolean | null = null;
    mockInvoke.mockImplementation(async (cmd) => {
      if (cmd === "check_and_install_channel_update") {
        editableWhileInstalling = editor.isEditable;
        return null; // nothing to install: the app keeps running
      }
      return cmd === "get_config_dir" ? "/config" : null;
    });

    await expect(installUpdateSafely("stable", () => {}, async () => true)).resolves.toEqual({ status: "none" });

    // Whatever is typed while downloading would be lost at the restart.
    expect(editableWhileInstalling).toBe(false);
    expect(editor.isEditable).toBe(true);
  });

  it("durante l'installazione anche le viste codice sono in sola lettura", async () => {
    setPanes([tab("b", "/b.md", false)]);
    const readOnly: boolean[] = [];
    cleanups.push(registerCodeView(0, "codice", {
      getText: () => "",
      undo: vi.fn(),
      redo: vi.fn(),
      openSearch: vi.fn(),
      gotoLine: vi.fn(),
      revealLine: vi.fn(),
      replaceText: vi.fn(),
      setReadOnly: (value: boolean) => readOnly.push(value),
    }));
    let readOnlyWhileInstalling: boolean | undefined;
    mockInvoke.mockImplementation(async (cmd) => {
      if (cmd === "check_and_install_channel_update") {
        readOnlyWhileInstalling = readOnly[readOnly.length - 1];
        return null;
      }
      return cmd === "get_config_dir" ? "/config" : null;
    });

    await installUpdateSafely("stable", () => {}, async () => true);

    expect(readOnlyWhileInstalling).toBe(true);
    expect(readOnly[readOnly.length - 1]).toBe(false);
  });

  it("anche un documento aperto durante l'installazione non accetta modifiche, poi torna modificabile", async () => {
    setPanes([tab("b", "/b.md", false)]);
    const late = new Editor({ extensions: [StarterKit], content: "<p>testo</p>" });
    cleanups.push(() => late.destroy());
    let editableWhileInstalling: boolean | null = null;
    mockInvoke.mockImplementation(async (cmd) => {
      if (cmd === "check_and_install_channel_update") {
        useAppStore.getState().setEditorForPane(1, late as never);
        editableWhileInstalling = late.isEditable;
        return null;
      }
      return cmd === "get_config_dir" ? "/config" : null;
    });

    await installUpdateSafely("stable", () => {}, async () => true);

    expect(editableWhileInstalling).toBe(false);
    expect(late.isEditable).toBe(true);
    expect(useAppStore.getState().isUpdating).toBe(false);
  });

  it("la sessione viene salvata prima di installare", async () => {
    setPanes([tab("b", "/b.md", false)]);
    const writes: string[] = [];
    mockInvoke.mockImplementation(async (cmd, args) => {
      if (cmd === "atomic_write_file") writes.push((args as { path: string }).path);
      if (cmd === "check_and_install_channel_update") writes.push("install");
      return cmd === "get_config_dir" ? "/config" : cmd === "check_and_install_channel_update" ? "0.2.48" : null;
    });

    await installUpdateSafely("stable", () => {}, async () => true);

    expect(writes).toEqual(["/config/session.json", "install"]);
  });

  it("senza modifiche in sospeso installa senza chiedere", async () => {
    setPanes([tab("b", "/b.md", false)]);
    const calls = recordCalls("0.2.48");
    const confirm = vi.fn(async () => true);

    await expect(installUpdateSafely("stable", () => {}, confirm)).resolves.toEqual({ status: "installed" });

    expect(confirm).not.toHaveBeenCalled();
    expect(calls.filter((c) => c === "check_and_install_channel_update" || c === "relaunch")).toEqual([
      "check_and_install_channel_update",
      "relaunch",
    ]);
  });
});
