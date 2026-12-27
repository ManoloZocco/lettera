/**
 * Ciò che i pacchetti dell'app in Rust (crates/lettera-desktop) hanno in comune sui tre sistemi:
 * il programma, le cartelle che legge quando è aperta, le licenze.
 */
import { $ } from "bun";
import { cp, mkdir, readdir, stat } from "node:fs/promises";
import { dirname, join, resolve } from "node:path";

export const root = resolve(import.meta.dir, "../..");
const crate = join(root, "crates/lettera-desktop");

/**
 * `--al-posto`: la versione che un aggiornamento mette al posto dell'app di oggi. Per il sistema è
 * la stessa app: stesso nome, stesso identificativo, stesso programma (l'aggiornatore riapre quello)
 * e stessa cartella delle impostazioni. Senza, le due possono stare insieme.
 */
export const IN_PLACE = process.argv.includes("--al-posto");

export const NAME = IN_PLACE ? "Lettera" : "Lettera nuova";
export const EXECUTABLE = IN_PLACE ? "lettera" : "lettera-nuova";
export const IDENTITY = IN_PLACE ? "com.lettera.editor" : "com.lettera.editor.native";
export const version: string = (await Bun.file(join(root, "package.json")).json()).version;

/** Compila il programma e dice dov'è; `target` se è per un altro processore. */
export async function build(debug: boolean, env: Record<string, string> = {}, target?: string): Promise<string> {
  await $`cargo build --locked ${debug ? [] : ["--release"]} ${target ? ["--target", target] : []}`.cwd(crate).env({
    ...process.env,
    ...(IN_PLACE ? { LETTERA_IN_PLACE: "1", LETTERA_UPDATES: "1" } : {}),
    ...env,
  });
  const name = process.platform === "win32" ? "lettera-desktop.exe" : "lettera-desktop";
  return join((await metadata()).target_directory, target ?? "", debug ? "debug" : "release", name);
}

export interface Association {
  ext: string[];
  name: string;
  role: string;
  rank: string;
  contentTypes?: string[];
}
/** I tipi di file dell'app di oggi. */
export const associations: Association[] = (await Bun.file(join(root, "src-tauri/tauri.conf.json")).json()).bundle
  .fileAssociations;

const metadata = () => $`cargo metadata --locked --format-version 1`.cwd(crate).json();

const mit = (authors: string) => `MIT License

Copyright (c) ${authors}

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.`;

async function licenceTexts(folder: string): Promise<string[]> {
  const files = (await readdir(folder)).filter((name) => /^(licen[cs]e|copying|notice|unlicense)/i.test(name)).sort();
  const texts: string[] = [];
  for (const name of files) {
    const path = join(folder, name);
    if ((await stat(path)).isFile()) texts.push((await Bun.file(path).text()).trim());
  }
  return texts;
}

/** Mette in una cartella ciò che l'app legge (`resources` in lib.rs) e le licenze di ciò che contiene. */
export async function writeContents(resources: string, target?: string): Promise<void> {
  await cp(join(root, "src-tauri/resources/thesaurus"), join(resources, "thesaurus"), { recursive: true });
  await cp(join(root, "crates/lettera-spell/dictionaries"), join(resources, "dictionaries"), { recursive: true });
  await cp(join(root, "public/sounds"), join(resources, "sounds"), { recursive: true });

  const licences = join(resources, "licenses");
  await mkdir(licences);
  await cp(join(root, "LICENSE"), join(licences, "Lettera.txt"));
  await cp(join(root, "scripts/ambient/CREDITS.md"), join(licences, "ambient-sounds.md"));
  for (const name of ["lettera-doc", "lettera-formats"]) {
    await cp(join(root, "crates", name, "THIRD-PARTY-LICENSES.md"), join(licences, `${name}.md`));
  }
  /** Solo ciò che finisce nel programma per questo sistema, non ciò che serve a provarlo. */
  const host = target ?? /host: (.+)/.exec(await $`rustc -vV`.cwd(crate).text())![1]!;
  const tree = await $`cargo tree --locked -e normal --target ${host} --prefix none --format {p}`.cwd(crate).text();
  const used = new Set(tree.split("\n").map((line) => line.split(" ").slice(0, 2).join(" ")));
  const { packages } = await metadata();
  /** Chi usa ogni testo: molti pacchetti hanno la stessa licenza parola per parola, e la si scrive una volta. */
  const users = new Map<string, string[]>();
  let count = 0;
  /** Alcuni pacchetti dicono la licenza ma non ne portano il testo: vale quello comune. */
  const APACHE = await Bun.file(join(root, "crates/lettera-doc/LICENSE-APACHE")).text();
  const without: string[] = [];
  for (const dep of packages) {
    if (!dep.source || !used.has(`${dep.name} v${dep.version}`)) continue;
    const texts = await licenceTexts(dirname(dep.manifest_path));
    // Un pacchetto senza testo può averlo in un altro dello stesso repository.
    for (const twin of texts.length > 0 || !dep.repository ? [] : packages) {
      if (twin.repository !== dep.repository || twin.license !== dep.license) continue;
      texts.push(...(await licenceTexts(dirname(twin.manifest_path))));
      if (texts.length > 0) break;
    }
    if (texts.length === 0) {
      if (/apache-2\.0/i.test(dep.license)) texts.push("Usata con la licenza Apache 2.0, il cui testo è in Apache-2.0.txt.");
      else if (/\bMIT\b/.test(dep.license)) texts.push(mit((dep.authors ?? []).join(", ") || `the authors of ${dep.name}`));
      else if (/BSL-1\.0|0BSD/.test(dep.license)) texts.push("Questa licenza non chiede di riportarne il testo in un programma compilato.");
      else without.push(`${dep.name} ${dep.version}: ${dep.license}`);
    }
    const about = [`${dep.name} ${dep.version}`, dep.license, dep.repository, (dep.authors ?? []).join(", ")];
    const text = texts.map((text) => text.replace(/\r\n/g, "\n").trim()).join("\n\n");
    users.set(text, [...(users.get(text) ?? []), about.filter(Boolean).join("\n")]);
    count += 1;
  }
  const parts = [...users].map(([text, names]) => `${names.sort().join("\n\n")}\n\n${text}`).sort();
  await Bun.write(join(licences, "crates.txt"), parts.join(`\n\n${"─".repeat(72)}\n\n`) + "\n");

  await Bun.write(join(licences, "Apache-2.0.txt"), APACHE);

  console.log(`${count} librerie`);
  if (without.length > 0) console.log(`da guardare, senza il testo della licenza:\n  ${without.join("\n  ")}`);
}
