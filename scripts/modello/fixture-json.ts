/**
 * Scrive `crates/lettera-model/tests/dati/js-json.json`: coppie «ingresso → quello che scrive
 * `JSON.stringify`» per numeri e stringhe, che il crate Rust usa per provare di scrivere come
 * JavaScript. I numeri casuali vengono da un generatore con seme fisso: il file non cambia
 * fra un'esecuzione e l'altra.
 *
 * Si lancia con `bun scripts/modello/fixture-json.ts`.
 */
import { writeFileSync } from "node:fs";
import path from "node:path";

// Numeri scritti a mano: i casi di confine di Number::toString.
const testoNumeri = [
  "0", "-0", "0.0", "1", "1.0", "-1", "1.4", "0.1", "0.5", "100", "100.0", "1e2", "1E2", "12e3", "1.5e3",
  "0.000001", "0.0000001", "1e-6", "1e-7", "1.5e-7", "1.234e-7", "123e-9", "5e-324", "2.2250738585072014e-308",
  "1.7976931348623157e308", "1e308", "1e21", "1e+21", "1E21", "1e20", "100000000000000000000",
  "999999999999999900000", "999999999999999999999", "1000000000000000000000", "123456789012345680000",
  "1.2345678901234568e+20", "9007199254740991", "9007199254740992", "9007199254740993", "-9007199254740993",
  "18446744073709551615", "18446744073709551616", "0.30000000000000004", "4.35", "4.349999999999999",
  "1e-10", "123456.789", "-123456.789e-10",
];

// Generatore xorshift a 64 bit con seme fisso.
let stato = 0x9e3779b97f4a7c15n;
const mask = (1n << 64n) - 1n;
function prossimo(): bigint {
  stato ^= (stato << 13n) & mask;
  stato ^= stato >> 7n;
  stato ^= (stato << 17n) & mask;
  return stato;
}
const vista = new DataView(new ArrayBuffer(8));
function doubleCasuale(): number {
  vista.setBigUint64(0, prossimo());
  return vista.getFloat64(0);
}
const casuali: string[] = [];
while (casuali.length < 2000) {
  const x = doubleCasuale();
  if (Number.isFinite(x)) casuali.push(JSON.stringify(x));
}
// Numeri «da persona»: pochi decimali, interi, esponenti moderati.
for (let i = 0; i < 400; i++) {
  const m = Number(prossimo() % 2000000n) - 1000000;
  const e = Number(prossimo() % 9n) - 4;
  casuali.push(JSON.stringify(m * 10 ** e), JSON.stringify(m / 7), JSON.stringify(m / 10 ** (Number(prossimo() % 8n))));
}

const numeri = [...testoNumeri, ...casuali].map((ingresso) => ({ ingresso, atteso: JSON.stringify(JSON.parse(ingresso)) }));

// Stringhe: ogni carattere ASCII, e i casi che cambiano da un motore JSON all'altro.
const stringhe: string[] = [];
for (let i = 0; i < 0x80; i++) stringhe.push(String.fromCharCode(i));
stringhe.push(
  "", "a\"b\\c", "riga1\nriga2\r\n\ttab", "\u0000\u001f", "\u007f", "\u0080", "\u2028\u2029", "è È ö ñ", "caporali «x» — “y” ‘z’",
  "\ufeff", "\uffff", "😀", "👩‍👩‍👧", "\u{10ffff}", "a\u0008b\u000cc", "/", "</script>", "\\u0041", "\\n",
);

const voci = (v: unknown[]) => `[\n${v.map((x) => "  " + JSON.stringify(x)).join(",\n")}\n]`;
const sezioni = [
  `"numeri": ${voci(numeri)}`,
  `"stringhe": ${voci(stringhe.map((testo) => ({ testo, atteso: JSON.stringify(testo) })))}`,
];
const file = path.join(import.meta.dir, "../../crates/lettera-model/tests/dati/js-json.json");
writeFileSync(file, `{\n${sezioni.join(",\n")}\n}\n`);
console.log(`${numeri.length} numeri, ${stringhe.length} stringhe → ${file}`);
