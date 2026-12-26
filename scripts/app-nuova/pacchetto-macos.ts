/**
 * Costruisce «Lettera nuova.app», l'app in Rust (crates/lettera-desktop), con tutto ciò che le
 * serve accanto: dizionario dei sinonimi, dizionari del correttore, suoni, licenze.
 *
 *   bun scripts/app-nuova/pacchetto-macos.ts <cartella> [--debug] [--al-posto] [--intel]
 *
 * Versione, tipi di file e macOS minimo vengono da src-tauri, così i due pacchetti non si
 * allontanano. L'identificativo è diverso da quello dell'app di oggi: possono stare insieme. Con
 * `--al-posto` è lo stesso, e c'è anche l'archivio che l'aggiornatore di oggi scarica.
 * La firma è ad hoc, come quella dell'app di oggi.
 */
import { $ } from "bun";
import { cp, mkdir, rm } from "node:fs/promises";
import { join, resolve } from "node:path";

import { EXECUTABLE, IDENTITY, IN_PLACE, NAME, associations, build, root, version, writeContents } from "./comune";

const [where, ...flags] = process.argv.slice(2);
if (!where) throw new Error("uso: bun scripts/app-nuova/pacchetto-macos.ts <cartella> [--debug] [--al-posto]");

const minimum = /<key>LSMinimumSystemVersion<\/key>\s*<string>([^<]+)/.exec(
  await Bun.file(join(root, "src-tauri/Info.plist")).text(),
)?.[1];
if (!minimum) throw new Error("src-tauri/Info.plist non dice il macOS minimo");

/** Due pacchetti, uno per processore, come quelli di oggi: ognuno scarica solo il suo. */
const target = flags.includes("--intel") ? "x86_64-apple-darwin" : undefined;
const program = await build(flags.includes("--debug"), { MACOSX_DEPLOYMENT_TARGET: minimum }, target);
const app = join(resolve(where), `${NAME}.app`);
const resources = join(app, "Contents/Resources");
await rm(app, { recursive: true, force: true });
await mkdir(join(app, "Contents/MacOS"), { recursive: true });
await mkdir(resources, { recursive: true });
await cp(program, join(app, "Contents/MacOS", EXECUTABLE));
await cp(join(root, "src-tauri/icons/icon.icns"), join(resources, "icon.icns"));
await writeContents(resources, target);

// ── Info.plist ───────────────────────────────────────────

type Plist = string | boolean | Plist[] | { [key: string]: Plist };
const safe = (text: string) => text.replaceAll("&", "&amp;").replaceAll("<", "&lt;");
function xml(value: Plist): string {
  if (typeof value === "string") return `<string>${safe(value)}</string>`;
  if (typeof value === "boolean") return value ? "<true/>" : "<false/>";
  if (Array.isArray(value)) return `<array>${value.map(xml).join("")}</array>`;
  return `<dict>${Object.entries(value).map(([key, of]) => `<key>${safe(key)}</key>${xml(of)}`).join("\n")}</dict>`;
}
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
    LSHandlerRank: IN_PLACE ? one.rank : "Alternate",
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
console.log(`${app}: ${size}, versione ${version}`);

if (IN_PLACE) {
  // COPYFILE_DISABLE: senza, tar aggiunge i file «._» che romperebbero la firma.
  const archive = join(resolve(where), `${NAME}.app.tar.gz`);
  await $`tar -czf ${archive} -C ${resolve(where)} ${NAME}.app`.env({ ...process.env, COPYFILE_DISABLE: "1" });
  console.log(archive);
}
