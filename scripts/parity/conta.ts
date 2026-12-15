// Totali di specs/parity-matrix.toml per gruppo e per stato (`bun scripts/parity/conta.ts`).
// Esce con 1 se ci sono voci attive senza gruppo o voci D senza motivo.
import { leggiMatrice, type Voce } from "./matrice";

const voci = leggiMatrice();

function totali(chiave: (v: Voce) => string): void {
  const n = new Map<string, number>();
  for (const v of voci) n.set(chiave(v), (n.get(chiave(v)) ?? 0) + 1);
  for (const [k, c] of [...n].sort()) console.log(`  ${k}: ${c}`);
}

const CHIUSE = new Set(["portata", "scenario", "obsoleta"]);
const attive = voci.filter((v) => v.stato !== "rimossa");
const chiuse = attive.filter((v) => CHIUSE.has(v.stato)).length;
console.log(`Chiuse: ${chiuse}/${attive.length}`);
const fileDiTest = new Set(voci.filter((v) => v.id.startsWith("test:")).map((v) => v.origine));
console.log(`Voci: ${voci.length}, file di test: ${fileDiTest.size}`);
console.log("Per gruppo:");
totali((v) => v.gruppo || "(senza gruppo)");
console.log("Per stato:");
totali((v) => v.stato);

// Le voci rimosse non si classificano più.
const senzaGruppo = voci.filter((v) => v.gruppo === "" && v.stato !== "rimossa");
const dSenzaMotivo = voci.filter((v) => v.gruppo === "D" && v.motivo.trim() === "");
if (senzaGruppo.length > 0) {
  console.error(`Senza gruppo: ${senzaGruppo.length} voci in ${new Set(senzaGruppo.map((v) => v.origine)).size} file`);
}
if (dSenzaMotivo.length > 0) console.error(`D senza motivo: ${dSenzaMotivo.length} voci`);
process.exit(senzaGruppo.length + dSenzaMotivo.length > 0 ? 1 : 0);
