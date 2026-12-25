/**
 * Costruisce «Lettera nuova.app», l'app in Rust (crates/lettera-desktop), con tutto ciò che le
 * serve accanto: dizionario dei sinonimi, dizionari del correttore, suoni, licenze.
 *
 *   bun scripts/app-nuova/pacchetto-macos.ts <cartella> [--debug]
 *
 * Versione, tipi di file e macOS minimo vengono da src-tauri, così i due pacchetti non si
 * allontanano. L'identificativo è diverso da quello dell'app di oggi: possono stare insieme.
 * La firma è ad hoc, come quella dell'app di oggi.
 */
import { $ } from "bun";
import { cp, mkdir, readdir, rm, stat } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";

const root = resolve(import.meta.dir, "../..");
const crate = join(root, "crates/lettera-desktop");
const [where, ...flags] = process.argv.slice(2);
if (!where) throw new Error("uso: bun scripts/app-nuova/pacchetto-macos.ts <cartella> [--debug]");
const debug = flags.includes("--debug");

const NAME = "Lettera nuova";
const EXECUTABLE = "lettera-nuova";
const IDENTITY = "com.lettera.editor.native";

interface Association {
  ext: string[];
  name: string;
  role: string;
  rank: string;
  contentTypes?: string[];
}
const today = await Bun.file(join(root, "src-tauri/tauri.conf.json")).json();
const associations: Association[] = today.bundle.fileAssociations;
const minimum = /<key>LSMinimumSystemVersion<\/key>\s*<string>([^<]+)/.exec(
  await Bun.file(join(root, "src-tauri/Info.plist")).text(),
)?.[1];
if (!minimum) throw new Error("src-tauri/Info.plist non dice il macOS minimo");

// ── Il programma ─────────────────────────────────────────

const built = $`cargo build --locked ${debug ? [] : ["--release"]}`.cwd(crate);
await built.env({ ...process.env, MACOSX_DEPLOYMENT_TARGET: minimum });
const metadata = await $`cargo metadata --locked --format-version 1`.cwd(crate).json();
const program = join(metadata.target_directory, debug ? "debug" : "release", "lettera-desktop");

const app = join(resolve(where), `${NAME}.app`);
const resources = join(app, "Contents/Resources");
await rm(app, { recursive: true, force: true });
await mkdir(join(app, "Contents/MacOS"), { recursive: true });
await mkdir(resources, { recursive: true });
await cp(program, join(app, "Contents/MacOS", EXECUTABLE));

// ── Ciò che legge quando è aperta (`resources` in lib.rs) ─

await cp(join(root, "src-tauri/icons/icon.icns"), join(resources, "icon.icns"));
await cp(join(root, "src-tauri/resources/thesaurus"), join(resources, "thesaurus"), { recursive: true });
await cp(join(root, "crates/lettera-spell/dictionaries"), join(resources, "dictionaries"), { recursive: true });
await cp(join(root, "public/sounds"), join(resources, "sounds"), { recursive: true });

// ── Licenze ──────────────────────────────────────────────

const licences = join(resources, "licenses");
await mkdir(licences);
await cp(join(root, "LICENSE"), join(licences, "Lettera.txt"));
await cp(join(root, "scripts/ambient/CREDITS.md"), join(licences, "ambient-sounds.md"));
for (const name of ["lettera-doc", "lettera-formats"]) {
  await cp(join(root, "crates", name, "THIRD-PARTY-LICENSES.md"), join(licences, `${name}.md`));
}
const mit = (authors: string) => `MIT License

Copyright (c) ${authors}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;
/** Solo ciò che finisce nel programma per questo sistema, non ciò che serve a provarlo. */
const host = /host: (.+)/.exec(await $`rustc -vV`.cwd(crate).text())![1]!;
const tree = await $`cargo tree --locked -e normal --target ${host} --prefix none --format {p}`.cwd(crate).text();
const used = new Set(tree.split("\n").map((line) => line.split(" ").slice(0, 2).join(" ")));
const parts: string[] = [];
async function licenceTexts(folder: string): Promise<string[]> {
  const files = (await readdir(folder)).filter((name) => /^(licen[cs]e|copying|notice|unlicense)/i.test(name)).sort();
  const texts: string[] = [];
  for (const name of files) {
    const path = join(folder, name);
    if ((await stat(path)).isFile()) texts.push((await Bun.file(path).text()).trim());
  }
  return texts;
}
/** Alcuni pacchetti dicono la licenza ma non ne portano il testo: vale quello comune. */
const APACHE = await Bun.file(join(root, "crates/lettera-doc/LICENSE-APACHE")).text();
const without: string[] = [];
for (const dep of metadata.packages) {
  if (!dep.source || !used.has(`${dep.name} v${dep.version}`)) continue;
  const texts = await licenceTexts(dirname(dep.manifest_path));
  // Un pacchetto senza testo può averlo in un altro dello stesso repository.
  for (const twin of texts.length > 0 || !dep.repository ? [] : metadata.packages) {
    if (twin.repository !== dep.repository || twin.license !== dep.license) continue;
    texts.push(...(await licenceTexts(dirname(twin.manifest_path))));
    if (texts.length > 0) break;
  }
  if (texts.length === 0) {
    if (/apache-2\.0/i.test(dep.license)) texts.push("Usata con la licenza Apache 2.0, il cui testo è in Apache-2.0.txt.");
    else if (/\bMIT\b/.test(dep.license)) texts.push(mit((dep.authors ?? []).join(", ") || `the authors of ${dep.name}`));
    else without.push(`${dep.name} ${dep.version}: ${dep.license}`);
  }
  const about = [`${dep.name} ${dep.version}`, dep.license, dep.repository, (dep.authors ?? []).join(", ")];
  parts.push([about.filter(Boolean).join("\n"), ...texts].join("\n\n"));
}
await Bun.write(join(licences, "crates.txt"), parts.sort().join(`\n\n${"─".repeat(72)}\n\n`) + "\n");

await Bun.write(join(licences, "Apache-2.0.txt"), APACHE);
// ── Info.plist ───────────────────────────────────────────

type Plist = string | boolean | Plist[] | { [key: string]: Plist };
const safe = (text: string) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;");
function xml(value: Plist): string {
  if (typeof value === "string") return `<string>${safe(value)}</string>`;
  if (typeof value === "boolean") return value ? "<true/>" : "<false/>";
  if (Array.isArray(value)) return `<array>${value.map(xml).join("")}</array>`;
  return `<dict>${Object.entries(value).map(([key, of]) => `<key>${safe(key)}</key>${xml(of)}`).join("\n")}</dict>`;
}
const version: string = (await Bun.file(join(root, "package.json")).json()).version;
const info: Plist = {
  CFBundleDevelopmentRegion: "it",
  // I ruoli che VoiceOver legge, e i menu del sistema, vanno nella lingua dell'app.
  CFBundleLocalizations: ["it", "en"],
  CFBundleDisplayName: NAME,
  CFBundleName: NAME,
  CFBundleExecutable: EXECUTABLE,
  CFBundleIdentifier: IDENTITY,
  CFBundleInfoDictionaryVersion: "6.0",
  CFBundlePackageType: "APPL",
  CFBundleShortVersionString: version,
  CFBundleVersion: version,
  CFBundleIconFile: "icon.icns",
  LSMinimumSystemVersion: minimum,
  LSApplicationCategoryType: "public.app-category.productivity",
  NSHighResolutionCapable: true,
  // Accanto all'app di oggi non le toglie i file: è una scelta in più in «Apri con».
  CFBundleDocumentTypes: associations.map((one) => ({
    CFBundleTypeExtensions: one.ext,
    ...(one.contentTypes ? { LSItemContentTypes: one.contentTypes } : {}),
    CFBundleTypeName: one.name,
    CFBundleTypeRole: one.role,
    LSHandlerRank: "Alternate",
  })),
};
await Bun.write(
  join(app, "Contents/Info.plist"),
  `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">${xml(info)}</plist>
`,
);
await $`plutil -convert xml1 ${join(app, "Contents/Info.plist")}`;
await $`plutil -lint ${join(app, "Contents/Info.plist")}`.quiet();

await $`codesign --force --sign - ${app}`.quiet();
await $`codesign --verify --strict --deep ${app}`;

const size = (await $`du -sh ${app}`.text()).split("\t")[0];
console.log(`${app}: ${size}, versione ${version}, ${parts.length} librerie`);
if (without.length > 0) console.log(`da guardare, senza il testo della licenza:\n  ${without.join("\n  ")}`);
