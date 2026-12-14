/**
 * Normalizzazione dei pacchetti zip (DOCX, ODT) del corpus golden.
 *
 * Due esportazioni dello stesso documento non sono uguali byte per byte: lo zip
 * porta le date dei file, e i metadati del documento portano l'ora di
 * creazione. Qui il pacchetto viene scompattato e ogni parte XML riscritta in
 * una forma canonica, così che due esecuzioni diano la stessa cartella e che
 * una differenza vera (testo, stili, struttura) si veda come una riga cambiata.
 *
 * Cosa fa, e solo questo:
 *  1. scompatta lo zip, e ne elenca le voci nell'ordine in cui compaiono
 *     (`_pacchetto.txt`): l'ordine conta, perché nell'ODT `mimetype` deve
 *     essere la prima voce;
 *  2. riscrive le parti XML (`.xml`, `.rels`) con un nodo per riga, senza
 *     rientri, con gli attributi in ordine alfabetico (le dichiarazioni
 *     `xmlns` comprese);
 *  3. toglie gli spazi fra i tag: i nodi di solo spazio che contengono un a
 *     capo, dentro un elemento che ha altri elementi come figli. Gli spazi
 *     senza a capo restano, perché dove c'è testo misto sono testo;
 *  4. sostituisce con `[data]` il contenuto degli elementi in
 *     {@link ELEMENTI_DATA} e il valore degli attributi in {@link ATTRIBUTI_DATA};
 *  5. rinomina gli identificativi casuali dei collegamenti (la libreria `docx`
 *     dà ai link `rId` + 21 caratteri a caso, diversi a ogni esportazione) in
 *     `rId-casuale-N`, con N nell'ordine in cui compaiono nel pacchetto;
 *  6. lascia com'è tutto il resto, compresi i file binari (immagini).
 *
 * Il formato è pensato per essere riscritto in Rust riga per riga: nessuna
 * libreria, solo l'albero XML e queste regole.
 */
import JSZip from "jszip";

/** Elementi il cui contenuto è un'ora o una data, diversa a ogni esportazione. */
export const ELEMENTI_DATA = [
  "dc:date",
  "dcterms:created",
  "dcterms:modified",
  "cp:lastPrinted",
  "meta:creation-date",
  "meta:date",
  "meta:print-date",
] as const;

/** Attributi che contengono una data. */
export const ATTRIBUTI_DATA = ["w:date"] as const;

export const SEGNAPOSTO_DATA = "[data]";

/** Un identificativo di relazione generato a caso: `rId` e 21 caratteri (nanoid). */
export const ID_CASUALE = /^rId[A-Za-z0-9_-]{21}$/;

const ESTENSIONI_XML = [".xml", ".rels"];

export interface VocePacchetto {
  /** Percorso dentro il pacchetto, con `/`. */
  percorso: string;
  contenuto: string | Uint8Array;
}

function escapeTesto(testo: string): string {
  return testo
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/\r/g, "&#13;")
    .replace(/\n/g, "&#10;");
}

function escapeAttributo(valore: string): string {
  return escapeTesto(valore).replace(/"/g, "&quot;").replace(/\t/g, "&#9;");
}

function nodiFigli(elemento: Element): ChildNode[] {
  const haElementi = Array.from(elemento.childNodes).some((n) => n.nodeType === 1);
  return Array.from(elemento.childNodes).filter((n) => {
    if (n.nodeType !== 3 && n.nodeType !== 4) return true;
    const testo = n.nodeValue ?? "";
    // spazi fra i tag: solo spazio, con almeno un a capo, fra elementi
    return !(haElementi && /^\s*$/.test(testo) && /[\r\n]/.test(testo));
  });
}

/** I nomi che sostituiscono gli identificativi casuali, nell'ordine in cui compaiono. */
type IdRinominati = Map<string, string>;

function valoreAttributo(nome: string, valore: string, ids: IdRinominati): string {
  if ((ATTRIBUTI_DATA as readonly string[]).includes(nome)) return SEGNAPOSTO_DATA;
  if (!ID_CASUALE.test(valore)) return valore;
  if (!ids.has(valore)) ids.set(valore, `rId-casuale-${ids.size + 1}`);
  return ids.get(valore)!;
}

function attributiOrdinati(elemento: Element, ids: IdRinominati): string {
  const nomi = Array.from(elemento.attributes)
    .map((a) => a.name)
    .sort((a, b) => (a < b ? -1 : a > b ? 1 : 0));
  return nomi
    .map((nome) => ` ${nome}="${escapeAttributo(valoreAttributo(nome, elemento.getAttribute(nome)!, ids))}"`)
    .join("");
}

function scrivi(elemento: Element, righe: string[], ids: IdRinominati): void {
  const nome = elemento.tagName;
  const apertura = `<${nome}${attributiOrdinati(elemento, ids)}`;
  const figli = nodiFigli(elemento);

  if (figli.length === 0) {
    righe.push(`${apertura}/>`);
    return;
  }
  const soloTesto = figli.every((n) => n.nodeType === 3 || n.nodeType === 4);
  if (soloTesto) {
    const testo = (ELEMENTI_DATA as readonly string[]).includes(nome)
      ? SEGNAPOSTO_DATA
      : figli.map((n) => n.nodeValue ?? "").join("");
    righe.push(`${apertura}>${escapeTesto(testo)}</${nome}>`);
    return;
  }
  righe.push(`${apertura}>`);
  for (const figlio of figli) {
    if (figlio.nodeType === 1) scrivi(figlio as Element, righe, ids);
    else if (figlio.nodeType === 3 || figlio.nodeType === 4) righe.push(escapeTesto(figlio.nodeValue ?? ""));
    else if (figlio.nodeType === 8) righe.push(`<!--${escapeTesto(figlio.nodeValue ?? "")}-->`);
  }
  righe.push(`</${nome}>`);
}

/**
 * Riscrive un documento XML nella forma canonica descritta sopra. `ids` tiene i
 * nomi degli identificativi casuali: va condiviso fra le parti dello stesso pacchetto,
 * perché un link è dichiarato in un file (`.rels`) e usato in un altro.
 */
export function normalizzaXml(xml: string, ids: IdRinominati = new Map()): string {
  const documento = new DOMParser().parseFromString(xml, "application/xml");
  if (documento.getElementsByTagName("parsererror").length > 0) {
    throw new Error(`XML non ben formato: ${xml.slice(0, 80)}`);
  }
  const righe: string[] = [];
  scrivi(documento.documentElement, righe, ids);
  return righe.join("\n") + "\n";
}

/** Scompatta un pacchetto zip e ne restituisce le voci normalizzate. */
export async function normalizzaPacchetto(zipBytes: Uint8Array): Promise<VocePacchetto[]> {
  const zip = await JSZip.loadAsync(zipBytes);
  const voci: VocePacchetto[] = [];
  const elenco: string[] = [];
  const ids: IdRinominati = new Map();
  for (const [percorso, file] of Object.entries(zip.files)) {
    elenco.push(percorso);
    if (file.dir) continue;
    if (ESTENSIONI_XML.some((e) => percorso.endsWith(e))) {
      voci.push({ percorso, contenuto: normalizzaXml(await file.async("string"), ids) });
    } else if (percorso === "mimetype") {
      voci.push({ percorso, contenuto: await file.async("string") });
    } else {
      voci.push({ percorso, contenuto: await file.async("uint8array") });
    }
  }
  voci.push({ percorso: "_pacchetto.txt", contenuto: elenco.join("\n") + "\n" });
  return voci;
}
