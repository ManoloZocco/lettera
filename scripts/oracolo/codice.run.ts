// I colori che l'app di oggi (CodeMirror) dà ai file di codice, per i test di `lettera-editor`.
// `bun run oracolo:codice` (o `bun scripts/oracolo/codice.run.ts <file>...`) scrive accanto a ogni
// file un `.kinds` uguale, dove al posto di ogni carattere c'è la lettera del suo colore: `k` parola
// della lingua, `s` testo, `n` numero, `b` tipo, `f` funzione, `v` nome, `m` meta, `c` commento,
// `i` errore, `.` niente.
import { readFileSync, writeFileSync } from "node:fs";
import { Language, LanguageSupport } from "@codemirror/language";
import { highlightTree } from "@lezer/highlight";
import { codeLanguageForPath, loadCodeLanguage } from "../../src/lib/code-languages";
import { codeViewHighlightStyle } from "../../src/components/editor/code-view-theme";

// Ogni regola dello stile ha una classe sua: dalla classe si torna al colore.
const rules = codeViewHighlightStyle.module?.getRules().split("\n") ?? [];
const names = new Map<string, string>();
for (const rule of rules) {
  const found = /^\.(\S+) \{.*?(?:--syn-(\w+)|(--destructive))/.exec(rule);
  if (found) names.set(found[1], found[2] ?? "invalid");
}

for (const path of process.argv.slice(2)) {
  const text = readFileSync(path, "utf8");
  const loaded = await loadCodeLanguage(codeLanguageForPath(path));
  const language = loaded instanceof LanguageSupport ? loaded.language : (loaded as Language | null);
  const kinds = text.replace(/[^\n]/g, ".").split("");
  if (language) {
    highlightTree(language.parser.parse(text), codeViewHighlightStyle, (from, to, classes) => {
      const name = names.get(classes.split(" ").at(-1) ?? "");
      for (let at = from; name && at < to; at++) if (kinds[at] === ".") kinds[at] = name[0];
    });
  }
  writeFileSync(`${path}.kinds`, kinds.join(""));
}
