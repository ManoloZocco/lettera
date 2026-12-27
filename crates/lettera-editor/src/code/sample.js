// Conta le parole
import fs, { readFile as leggi } from "node:fs";
const LIMITE = 42, nulla = null;
/** Un documento. */
export default class Documento extends Base {
  static #conto = 0;
  constructor(nome) {
    super();
    this.nome = nome;
  }
  async parole(testo = "") {
    const trovate = testo.split(/\s+/g).filter((p) => p.length > 0);
    return trovate.length >= LIMITE ? `troppe: ${trovate.length}` : undefined;
  }
}
function conta({ nome, ...altro }, [primo]) {
  for (const [chiave, valore] of Object.entries(altro)) {
    if (typeof valore === "string" && !primo) console.log(chiave + '\n', valore);
  }
  let fine = new Date(), vero = true;
  return { nome, fine, "a b": 1.5, conta() {}, tipo: (x) => x };
}
