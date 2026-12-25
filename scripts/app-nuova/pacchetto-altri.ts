/**
 * Costruisce i pacchetti dell'app in Rust per il sistema su cui gira: l'installatore su Windows
 * (NSIS), il .deb e l'AppImage su Linux. Vuole cargo-packager 0.11
 * (`cargo install cargo-packager --locked`).
 *
 *   bun scripts/app-nuova/pacchetto-altri.ts <cartella> [--debug]
 *
 * Il nome e la cartella delle impostazioni sono diversi da quelli dell'app di oggi. Su Windows non
 * si prende nessun tipo di file: cargo-packager li toglierebbe all'app di oggi.
 */
import { $ } from "bun";
import { chmod, cp, mkdir, rm } from "node:fs/promises";
import { homedir } from "node:os";
import { join, resolve } from "node:path";

import { EXECUTABLE, IDENTITY, NAME, build, root, version, writeContents } from "./comune";

const [where, ...flags] = process.argv.slice(2);
if (!where) throw new Error("uso: bun scripts/app-nuova/pacchetto-altri.ts <cartella> [--debug]");
const windows = process.platform === "win32";
if (!windows && process.platform !== "linux") throw new Error("per macOS c'è pacchetto-macos.ts");

const out = resolve(where);
const contents = join(out, "contenuto");
await rm(contents, { recursive: true, force: true });
await mkdir(contents, { recursive: true });
await cp(await build(flags.includes("--debug")), join(out, windows ? `${EXECUTABLE}.exe` : EXECUTABLE));
await writeContents(contents);

// La voce del menu di Linux è quella provata dai test, con il nome di questa app.
const entry = await Bun.file(join(root, "crates/lettera-desktop/linux/lettera.desktop")).text();
await Bun.write(join(out, "lettera.desktop"), entry.replace(/^Name=.*$/m, `Name=${NAME}`));

const icons = windows ? ["icon.ico"] : ["32x32.png", "128x128.png", "128x128@2x.png"];
const config = {
  // Senza, cargo-packager 0.11.8 lo cerca partendo da questo file come se fosse una cartella.
  name: EXECUTABLE,
  productName: NAME,
  version,
  identifier: IDENTITY,
  description: "A text editor for people who write",
  homepage: "https://github.com/ManoloZocco/lettera",
  // Il .deb lo vuole: chi lo mantiene.
  authors: ["Lettera"],
  category: "Productivity",
  outDir: out,
  binaries: [{ path: EXECUTABLE, main: true }],
  icons: icons.map((name) => join(root, "src-tauri/icons", name)),
  resources: ["thesaurus", "dictionaries", "sounds", "licenses"].map((name) => ({ src: join(contents, name), target: name })),
  deb: {
    desktopTemplate: join(out, "lettera.desktop"),
    // Ciò che GPUI apre mentre gira, e che il programma non dichiara.
    depends: ["libasound2t64 | libasound2", "libfontconfig1", "libwayland-client0", "libxkbcommon-x11-0", "libx11-xcb1", "libvulkan1"],
  },
  nsis: {
    installMode: "currentUser",
    languages: ["Italian", "English"],
    // cargo-packager non ha i suoi testi in italiano.
    customLanguageFiles: { Italian: join(import.meta.dir, "italiano.nsh") },
  },
};
await Bun.write(join(out, "packager.json"), JSON.stringify(config, null, 2));
if (!windows) {
  // cargo-packager 0.11.8 scarica AppRun e lo lascia eseguibile solo per chi costruisce: appimagetool lo
  // rifiuta. Se c'è già non lo tocca.
  const tools = join(process.env.XDG_CACHE_HOME ?? join(homedir(), ".cache"), ".cargo-packager/AppImage");
  const run = join(tools, "AppRun-x86_64");
  if (!(await Bun.file(run).exists())) {
    const answer = await fetch("https://github.com/tauri-apps/binary-releases/releases/download/apprun-old/AppRun-x86_64");
    if (!answer.ok) throw new Error(`AppRun non si scarica: ${answer.status}`);
    await mkdir(tools, { recursive: true });
    await Bun.write(run, await answer.arrayBuffer());
  }
  await chmod(run, 0o755);
}
await $`cargo packager --config ${join(out, "packager.json")} --formats ${windows ? "nsis" : "deb,appimage"}`;
