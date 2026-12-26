/**
 * Costruisce i pacchetti dell'app in Rust per il sistema su cui gira: l'installatore su Windows
 * (NSIS), il .deb e l'AppImage su Linux. Vuole cargo-packager 0.11
 * (`cargo install cargo-packager --locked`).
 *
 *   bun scripts/app-nuova/pacchetto-altri.ts <cartella> [--debug] [--al-posto]
 *
 * Il nome e la cartella delle impostazioni sono diversi da quelli dell'app di oggi, e su Windows non
 * si prende nessun tipo di file: resterebbero a questa. Con `--al-posto` è tutto come in quella di
 * oggi, tipi di file compresi, e c'è anche l'.rpm, che vuole nfpm: chi l'ha installata così si
 * aggiorna solo con un .rpm.
 */
import { $ } from "bun";
import { chmod, cp, mkdir, rm } from "node:fs/promises";
import { homedir } from "node:os";
import { join, resolve } from "node:path";

import { EXECUTABLE, IDENTITY, IN_PLACE, NAME, associations, build, root, version, writeContents } from "./comune";

const [where, ...flags] = process.argv.slice(2);
if (!where) throw new Error("uso: bun scripts/app-nuova/pacchetto-altri.ts <cartella> [--debug] [--al-posto]");
const windows = process.platform === "win32";
if (!windows && process.platform !== "linux") throw new Error("per macOS c'è pacchetto-macos.ts");

const out = resolve(where);
const contents = join(out, "contenuto");
await rm(contents, { recursive: true, force: true });
await mkdir(contents, { recursive: true });
await cp(await build(flags.includes("--debug")), join(out, windows ? `${EXECUTABLE}.exe` : EXECUTABLE));
await writeContents(contents);

/**
 * L'app di oggi si aggiorna con `dpkg -i` e `rpm -U`, che non scaricano niente: ciò che lei non ha
 * portato nel sistema va nel pacchetto. Sono queste due librerie, piccole e con licenza MIT.
 */
const CARRIED = ["libxkbcommon-x11.so.0", "libxcb-xkb.so.1"];
if (!windows) {
  const libraries = join(contents, "libraries");
  await mkdir(libraries);
  for (const name of CARRIED) {
    const from = (await $`realpath /usr/lib/${process.arch === "arm64" ? "aarch64" : "x86_64"}-linux-gnu/${name}`.text()).trim();
    await cp(from, join(libraries, name));
    await $`patchelf --set-rpath ${"$ORIGIN"} ${join(libraries, name)}`;
    const owner = (await $`dpkg -S ${from}`.text()).split(":")[0]!;
    await cp(`/usr/share/doc/${owner}/copyright`, join(contents, "licenses", `${owner}.txt`), { dereference: true });
  }
  await $`patchelf --set-rpath ${`$ORIGIN/../lib/${EXECUTABLE}/libraries`} ${join(out, EXECUTABLE)}`;
}

// La voce del menu di Linux è quella provata dai test, con il nome di questa app.
const entry = await Bun.file(join(root, "crates/lettera-desktop/linux/lettera.desktop")).text();
await Bun.write(
  join(out, "lettera.desktop"),
  entry.replace(/^Name=.*$/m, `Name=${NAME}`).replace(/^(Exec|StartupWMClass|Icon)=lettera-nuova/gm, `$1=${EXECUTABLE}`),
);

/**
 * Il modello dell'installatore di cargo-packager con due correzioni: il comando che apre un file ha
 * le virgolette (senza, non va nella cartella di un utente con uno spazio nel nome), e disinstallando
 * i tipi di file si lasciano davvero (il modello legge un campo che non c'è).
 */
async function installer(): Promise<string> {
  const from = "https://raw.githubusercontent.com/crabnebula-dev/cargo-packager/cargo-packager-v0.11.8/crates/packager/src/package/nsis/installer.nsi";
  const answer = await fetch(from);
  if (!answer.ok) throw new Error(`il modello dell'installatore non si scarica: ${answer.status}`);
  let text = await answer.text();
  const sum = new Bun.CryptoHasher("sha256").update(text).digest("hex");
  if (sum !== "3ff5fde09ae24dfc031ab91f939b290f394e2c6d3549f2c43c37414716a47b7a") throw new Error(`il modello è cambiato: ${sum}`);
  const fixes = [
    [String.raw`"$INSTDIR\${MAINBINARYNAME}.exe $\"%1$\""`, String.raw`"$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""`],
    ["{{#each association.ext as |ext| ~}}", "{{#each association.extensions as |ext| ~}}"],
  ] as const;
  for (const [wrong, right] of fixes) {
    if (text.split(wrong).length !== 2) throw new Error(`nel modello non c'è: ${wrong}`);
    text = text.replace(wrong, () => right);
  }
  const path = join(out, "installer.nsi");
  await Bun.write(path, text);
  return path;
}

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
  resources: ["thesaurus", "dictionaries", "sounds", "licenses", ...(windows ? [] : ["libraries"])].map((name) => ({ src: join(contents, name), target: name })),
  ...(windows && IN_PLACE ? { fileAssociations: associations.map(({ ext, name }) => ({ extensions: ext, name })) } : {}),
  deb: {
    desktopTemplate: join(out, "lettera.desktop"),
    // Ciò che GPUI apre mentre gira, e che il programma non dichiara.
    depends: ["libasound2t64 | libasound2", "libfontconfig1", "libwayland-client0", "libx11-xcb1", "libvulkan1"],
  },
  nsis: {
    installMode: "currentUser",
    ...(windows ? { template: await installer() } : {}),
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

if (!windows && IN_PLACE) {
  // Gli stessi file del .deb. Le librerie si chiedono per nome di file: quello dei pacchetti cambia fra
  // Fedora e openSUSE.
  const deb = [...new Bun.Glob("*.deb").scanSync(out)];
  if (deb.length !== 1) throw new Error(`un .deb solo, non ${deb.length}`);
  const tree = join(out, "rpm");
  await rm(tree, { recursive: true, force: true });
  await $`dpkg-deb -x ${join(out, deb[0]!)} ${tree}`;
  const files = [...new Bun.Glob("**/*").scanSync({ cwd: tree, onlyFiles: true })].sort();
  const libraries = ["libasound.so.2", "libfontconfig.so.1", "libwayland-client.so.0", "libX11-xcb.so.1", "libvulkan.so.1"];
  const rpm = {
    name: EXECUTABLE,
    arch: "amd64",
    version,
    release: "1",
    maintainer: "Lettera",
    description: config.description,
    homepage: config.homepage,
    license: "GPL-3.0-or-later",
    depends: libraries.map((name) => `${name}()(64bit)`),
    contents: files.map((name) => ({ src: join(tree, name), dst: `/${name}` })),
  };
  // Il JSON è anche YAML.
  await Bun.write(join(out, "nfpm.yaml"), JSON.stringify(rpm, null, 2));
  await $`nfpm package --config ${join(out, "nfpm.yaml")} --packager rpm --target ${out}`;
}
