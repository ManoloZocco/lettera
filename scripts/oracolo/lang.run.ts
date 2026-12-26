// @vitest-environment jsdom
/**
 * Entrata vitest dell'oracolo TS di `lettera-lang` (`bun run oracolo:lang`): conteggi, frequenza delle
 * parole, statistiche e sessione di scrittura dell'app su molti casi in un colpo solo.
 *
 * Variabili d'ambiente:
 *  - `ORACOLO_LANG_INGRESSO`: file JSON con un array di casi `{ op, ... }` (vedi `generate_lang.rs`);
 *  - `ORACOLO_LANG_USCITA`: file JSON da scrivere, un elemento per caso: `{ out }`, oppure `{ errore }`.
 *
 * Gira con `TZ=America/New_York`, dove l'ora cambia: i giorni sono quelli del calendario in ogni fuso.
 */
import { readFile, writeFile } from "node:fs/promises";
import { Editor } from "@tiptap/core";
import { Schema, type Node as ProseMirrorNode } from "@tiptap/pm/model";
import { EditorState, TextSelection } from "@tiptap/pm/state";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { createDocumentExtensions } from "@/components/editor/document-extensions";
import { findDialogueRangesInText } from "@/components/editor/extensions/DialogueFocus";
import { computeSentenceRange } from "@/components/editor/extensions/FocusScope";
import { getThesaurusTarget } from "@/lib/thesaurus";
import { countCharacters, countWords } from "@/lib/doc-stats";
import { NEW_FILE } from "@/lib/path-utils";
import { analyzeWordFrequency, extractPlainText } from "@/lib/word-frequency";
import * as W from "@/lib/writing-stats";
import * as S from "@/hooks/useSessionStats";
import { useAppStore } from "@/stores/app-store";
import { preparaAmbiente } from "../golden/congela";

// L'identificativo di questa installazione, che di suo è casuale.
vi.mock("@/lib/device-id", () => ({ getDeviceId: () => "qui" }));

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Caso = Record<string, any>;

const semplice = new Schema({ nodes: { doc: { content: "paragraph+" }, paragraph: { content: "text*" }, text: {} } });
const conParole = (n: number): ProseMirrorNode =>
  semplice.node("doc", null, [semplice.node("paragraph", null, n ? [semplice.text("a ".repeat(n))] : [])]);

const paragrafo = (editor: Editor, text: string) =>
  editor.schema.nodeFromJSON({ type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text }] }] });

const giorno = (key: string) => vi.setSystemTime(new Date(`${key}T12:00:00Z`));

function sessione(c: Caso): unknown[] {
  const settings = useAppStore.getState().settings;
  useAppStore.setState({ writingStats: c.stats, settings: { ...settings, dailyWordGoal: c.goal } });
  S.resetSession(c.start);
  return (c.events as Caso[]).map((e) => {
    vi.setSystemTime(e.now);
    if (e.kind === "edit") {
      S.recordEditorUpdate(conParole(e.before), conParole(e.after), e.changed, e.now);
      return null;
    }
    if (e.kind === "flush") {
      useAppStore.setState({ currentFile: e.file === "new" ? NEW_FILE : e.file });
      S.flushToStore();
      return useAppStore.getState().writingStats;
    }
    return {
      stats: S.getSessionStats(e.now),
      unflushed: S.getUnflushedSessionWords(),
      today: S.getWordsToday(useAppStore.getState().writingStats),
    };
  });
}

function esegui(c: Caso, editor: Editor): unknown {
  switch (c.op) {
    case "count": {
      const doc = editor.schema.nodeFromJSON(c.doc);
      const testo = extractPlainText({ state: { doc } });
      return {
        words: countWords(doc),
        characters: countCharacters(doc),
        // Lo spazio fra i blocchi non è lo stesso: conta solo che ci sia.
        textContent: testo.split(/[ \t\n\f\r]+/).filter(Boolean).join(" "),
        frequency: analyzeWordFrequency(testo),
      };
    }
    case "unicode":
      // Per ogni carattere: è parte di una parola, e com'è in minuscolo, per questo motore.
      return Array.from(c.chars as string, (x) => [/[\p{L}\p{M}\p{N}\p{Cf}]/u.test(x), x.toLowerCase()]);
    case "frequency":
      return analyzeWordFrequency(c.text, "it", c.minLength);
    case "upsert":
      return W.upsertDailyRecord(
        c.stats,
        c.date,
        { words: c.words, seconds: c.seconds, pomodoros: c.pomodoros },
        c.files,
        c.device ?? undefined,
      );
    case "current":
      giorno(c.today);
      return W.calculateCurrentStreak(c.stats.daily, c.goal);
    case "longest":
      return W.calculateLongestStreak(c.stats.daily, c.goal);
    case "retention":
      giorno(c.today);
      return W.applyRetention(c.stats);
    case "lastn":
      giorno(c.today);
      return W.getLastNDays(c.stats.daily, c.n);
    case "alltime":
      return W.getAllTimeWords(c.stats);
    case "merge":
      return W.mergeWritingStats(c.stats, c.cloud);
    case "receive":
      giorno(c.today);
      return W.receiveWritingStats(c.stats, c.cloud);
    case "duration":
      return W.formatDuration(c.seconds);
    case "session":
      return sessione(c);
    case "dialogue":
      return findDialogueRangesInText(c.text, c.language).map(({ from, to }) => [from, to]);
    case "sentence": {
      const r = computeSentenceRange(paragrafo(editor, c.text).child(0), 0, c.at);
      return r && [r.from, r.to];
    }
    case "synonym": {
      const doc = paragrafo(editor, c.text);
      const selection = TextSelection.create(doc, c.from + 1, c.to + 1);
      return getThesaurusTarget(EditorState.create({ doc, selection }), c.language);
    }
    default:
      throw new Error(`operazione sconosciuta: ${c.op}`);
  }
}

describe("oracolo TS: parole e statistiche", () => {
  beforeAll(preparaAmbiente);

  it("esegue i casi dati", async () => {
    const ingresso = process.env.ORACOLO_LANG_INGRESSO;
    const uscita = process.env.ORACOLO_LANG_USCITA;
    if (!ingresso || !uscita) throw new Error("Servono ORACOLO_LANG_INGRESSO e ORACOLO_LANG_USCITA");
    process.env.TZ = "America/New_York";
    const casi = JSON.parse(await readFile(ingresso, "utf8")) as Caso[];
    const editor = new Editor({ element: document.createElement("div"), extensions: createDocumentExtensions({ placeholder: "" }) });

    vi.useFakeTimers({ toFake: ["Date"] });
    const risultati = casi.map((c) => {
      try {
        return { out: esegui(c, editor) };
      } catch (e) {
        return { errore: e instanceof Error ? e.message : String(e) };
      }
    });
    vi.useRealTimers();
    editor.destroy();
    await writeFile(uscita, JSON.stringify(risultati));
    expect(risultati.length).toBe(casi.length);
  }, 3_600_000);
});
