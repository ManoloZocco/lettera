/**
 * Rimette in `latest.json` gli indirizzi normali dei file di una release.
 *
 * `tauri-action` dalla 1.0 ci scrive quelli dell'API di GitHub
 * (`api.github.com/repos/…/releases/assets/<numero>`), che rispondono solo a 60 richieste
 * l'ora per rete, e che l'app nuova rifiuta: accetta solo `…/releases/download/…`
 * (`crates/lettera-update`).
 *
 *     bun scripts/release/indirizzi.ts v0.2.93
 */
import { mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { execFileSync } from "node:child_process";

export interface FileDellaRelease {
  /** L'indirizzo nell'API. */
  apiUrl: string;
  /** L'indirizzo da cui si scarica. */
  url: string;
}

interface Manifesto {
  platforms: Record<string, { url: string; signature: string }>;
}

/** I sistemi che ogni release deve avere, col nome che cerca l'app di oggi. */
const SISTEMI = ["darwin-aarch64", "darwin-x86_64", "linux-x86_64", "windows-x86_64"];

export function conIndirizziNormali<M extends Manifesto>(manifesto: M, files: FileDellaRelease[]): M {
  const normali = new Map(files.map((file) => [file.apiUrl.toLowerCase(), file.url]));
  const platforms = Object.fromEntries(
    Object.entries(manifesto.platforms).map(([sistema, voce]) => {
      const url = voce.url.includes("/releases/download/") ? voce.url : normali.get(voce.url.toLowerCase());
      if (!url) throw new Error(`${sistema}: ${voce.url} non è tra i file della release`);
      return [sistema, { ...voce, url }];
    }),
  );
  return { ...manifesto, platforms };
}

export function sistemiMancanti(manifesto: Manifesto): string[] {
  return SISTEMI.filter((sistema) => !manifesto.platforms[sistema]);
}

/** `--clobber` toglie il file prima di rimetterlo: se la rete cade lì in mezzo la release resta senza. */
function carica(prova: () => void, volte = 4) {
  try {
    prova();
  } catch (errore) {
    if (volte <= 1) throw errore;
    carica(prova, volte - 1);
  }
}

function principale(tag: string) {
  const gh = (...args: string[]) => execFileSync("gh", args, { encoding: "utf8" });
  const file = join(mkdtempSync(join(tmpdir(), "latest-")), "latest.json");
  gh("release", "download", tag, "--pattern", "latest.json", "--output", file);
  const { assets } = JSON.parse(gh("release", "view", tag, "--json", "assets")) as { assets: FileDellaRelease[] };
  const prima = readFileSync(file, "utf8");
  const manifesto = conIndirizziNormali(JSON.parse(prima) as Manifesto, assets);
  const dopo = JSON.stringify(manifesto, null, 2);
  if (dopo !== prima.trimEnd()) {
    writeFileSync(file, dopo);
    carica(() => gh("release", "upload", tag, file, "--clobber"));
  }
  const mancanti = sistemiMancanti(manifesto);
  if (mancanti.length > 0) {
    // Gli altri sistemi si aggiornano lo stesso: qui si avvisa e basta, ma in rosso.
    console.error(`::error::latest.json di ${tag} non ha ${mancanti.join(", ")}: chi li usa non riceve l'aggiornamento`);
    process.exitCode = 1;
  }
}

if (import.meta.main) principale(process.argv[2] ?? "");
