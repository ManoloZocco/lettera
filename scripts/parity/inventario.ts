// Inventario dei test vitest in specs/parity-matrix.toml (si lancia con `bun scripts/parity/inventario.ts`).
// Idempotente: le voci classificate da agenti o persone non si toccano, i casi scomparsi diventano
// "rimossa", i casi nuovi entrano "aperta". Pre-classifica per file, guardando gli import.
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative, resolve } from "node:path";
import { MATRICE, formatta, leggiMatrice, type Voce } from "./matrice";
import { assegnaFase1 } from "./regole";

const RADICE = resolve(import.meta.dirname, "../..");

interface Caso {
  name: string;
  file: string;
}

/** Elenca i casi con `vitest list --json`: i nomi arrivano già uniti da " > " per i describe annidati. */
function elencaCasi(): Caso[] {
  const cartella = mkdtempSync(join(tmpdir(), "inventario-"));
  const uscita = join(cartella, "list.json");
  try {
    // Porta 0: il ponte di debug del plugin Vite non deve occupare la 9898 di un'app in prova.
    const r = spawnSync(join(RADICE, "node_modules/.bin/vitest"), ["list", `--json=${uscita}`], {
      cwd: RADICE,
      stdio: ["ignore", "ignore", "inherit"],
    });
    if (r.status !== 0) throw new Error(`vitest list è uscito con ${r.status}`);
    return JSON.parse(readFileSync(uscita, "utf8")) as Caso[];
  } finally {
    rmSync(cartella, { recursive: true, force: true });
  }
}

function importDi(sorgente: string): string[] {
  const re = /(?:\bfrom\s*|\bimport\s*\(?\s*|\brequire\s*\(\s*)["']([^"']+)["']/g;
  return [...sorgente.matchAll(re)].map((m) => m[1]);
}

/** A, B, C oppure "" (da classificare): decide il file, non il singolo caso. */
function preclassifica(file: string): string {
  const sorgente = readFileSync(join(RADICE, file), "utf8");
  const moduli = importDi(sorgente);
  const usa = (re: RegExp) => moduli.some((m) => re.test(m));
  if (usa(/^@testing-library\//) || /\brender\(/.test(sorgente)) return "C";
  if (usa(/^@tiptap\//)) return "B";
  if (!usa(/^react($|[-/])/) && !usa(/^@tauri-apps\//)) return "A";
  return "";
}

function unisci(esistenti: Voce[], casi: Caso[]): Voce[] {
  const gruppoDelFile = new Map<string, string>();
  const gruppoDi = (file: string) => {
    if (!gruppoDelFile.has(file)) gruppoDelFile.set(file, preclassifica(file));
    return gruppoDelFile.get(file)!;
  };

  const perId = new Map(esistenti.map((v) => [v.id, v]));
  const visti = new Set<string>();
  for (const c of casi) {
    const origine = relative(RADICE, c.file);
    const id = `test:${origine}#${c.name}`;
    visti.add(id);
    const voce = perId.get(id);
    if (!voce) {
      perId.set(id, { id, gruppo: gruppoDi(origine), origine, destinazione: "", stato: "aperta", motivo: "", classificato_da: "import" });
    } else if (voce.classificato_da === "import") {
      voce.gruppo = gruppoDi(origine);
      if (voce.stato === "rimossa") voce.stato = "aperta";
    }
  }
  // Solo le voci dei test: quelle della WebView (W) e gli scenari (S) si scrivono a mano.
  for (const [id, voce] of perId) if (id.startsWith("test:") && !visti.has(id)) voce.stato = "rimossa";
  return [...perId.values()].sort((a, b) => (a.id < b.id ? -1 : a.id > b.id ? 1 : 0));
}

const voci = unisci(leggiMatrice(), elencaCasi());
assegnaFase1(voci);
mkdirSync(dirname(MATRICE), { recursive: true });
writeFileSync(MATRICE, formatta(voci));
console.log(`${voci.length} voci in ${relative(RADICE, MATRICE)}`);
