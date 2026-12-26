/**
 * Prepara la pubblicazione dell'app in Rust al posto di quella di oggi: dà ai pacchetti fatti con
 * `--al-posto` i nomi che hanno oggi (li usano il sito e gli script d'installazione), li firma con la
 * chiave dell'aggiornatore e scrive latest.json. L'app di oggi controlla solo versione e firma.
 *
 *   bun scripts/app-nuova/manifesto.ts <cartella con i pacchetti> <cartella d'uscita> <tag>
 *
 * Vuole TAURI_SIGNING_PRIVATE_KEY (e _PASSWORD) nell'ambiente, e tutti i pacchetti: una piattaforma
 * che manca resterebbe ferma alla versione di prima senza saperlo. Non carica niente.
 *
 * Nella cartella d'ingresso l'archivio per i Mac Intel sta in `intel/`: i due hanno lo stesso nome.
 */
import { $ } from "bun";
import { cp, mkdir } from "node:fs/promises";
import { join, resolve } from "node:path";

const [from, to, tag] = process.argv.slice(2);
if (!from || !to || !tag) throw new Error("uso: bun scripts/app-nuova/manifesto.ts <pacchetti> <uscita> <tag>");
if (!process.env.TAURI_SIGNING_PRIVATE_KEY) throw new Error("manca TAURI_SIGNING_PRIVATE_KEY");
const version = tag.replace(/^v/, "");

/** Quale file, con quale nome, per quali voci del manifesto: le stesse di oggi. */
const PACKAGES = [
  ["Lettera.app.tar.gz", `Lettera_${version}_aarch64.app.tar.gz`, ["darwin-aarch64", "darwin-aarch64-app"]],
  ["intel/Lettera.app.tar.gz", `Lettera_${version}_x64.app.tar.gz`, ["darwin-x86_64", "darwin-x86_64-app"]],
  ["*setup.exe", `Lettera_${version}_x64-setup.exe`, ["windows-x86_64", "windows-x86_64-nsis"]],
  ["*.AppImage", `Lettera_${version}_amd64.AppImage`, ["linux-x86_64", "linux-x86_64-appimage"]],
  ["*.deb", `Lettera_${version}_amd64.deb`, ["linux-x86_64-deb"]],
  ["*.rpm", `Lettera-${version}-1.x86_64.rpm`, ["linux-x86_64-rpm"]],
] as const;

const out = resolve(to);
await mkdir(out, { recursive: true });
const platforms: Record<string, { signature: string; url: string }> = {};
for (const [pattern, name, targets] of PACKAGES) {
  const found = [...new Bun.Glob(pattern).scanSync(from)];
  if (found.length !== 1) throw new Error(`${pattern}: uno solo, non ${found.length}`);
  const file = join(out, name);
  await cp(join(from, found[0]!), file);
  // La versione sta nella firma: l'app in Rust rifiuta un aggiornamento che non la dice.
  await $`bunx tauri signer sign --app-version ${version} ${file}`.cwd(resolve(import.meta.dir, "../..")).quiet();
  const signature = (await Bun.file(`${file}.sig`).text()).trim();
  if (!atob(signature).includes(`\tversion:${version}\n`)) throw new Error(`${name}: la firma non dice la versione`);
  const url = `https://github.com/ManoloZocco/lettera/releases/download/${tag}/${name}`;
  for (const target of targets) platforms[target] = { signature, url };
}
const manifest = { version, notes: "", pub_date: new Date().toISOString(), platforms };
await Bun.write(join(out, "latest.json"), JSON.stringify(manifest, null, 2));
console.log(`${Object.keys(platforms).length} voci in ${join(out, "latest.json")}`);
