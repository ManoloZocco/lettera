// @vitest-environment jsdom
/**
 * Entrata vitest dell'oracolo TS per la logica di progetto (`bun run oracolo:project`): backup,
 * versioni, sessione, binder e compilazione dell'app su molti casi in un colpo solo.
 *
 * Variabili d'ambiente:
 *  - `ORACOLO_PROJECT_INGRESSO`: file JSON con un array di casi `{ op, … }` (li genera
 *    `crates/lettera-golden/src/generate_project.rs`);
 *  - `ORACOLO_PROJECT_USCITA`: file JSON da scrivere, un elemento per caso: `{ ok }`, oppure
 *    `{ errore }` se il TS lancia.
 *
 * I testi che escono come valori hanno U+FFFD al posto dei surrogati soli, come quando l'app li
 * scrive su disco.
 */
import { readFile, writeFile } from "node:fs/promises";
import { describe, expect, it, vi } from "vitest";

/** Il disco finto: i file che esistono, e quello che è stato chiesto o scritto. */
const disco = vi.hoisted(() => ({
  file: new Map<string, string>(),
  cartella: [] as unknown[],
  cercate: [] as string[],
  scritto: null as unknown,
}));

vi.mock("@/lib/tauri", () => ({
  registerTrustedScope: async (dir: string) => {
    disco.cercate.push(dir);
  },
  fileExists: async (path: string) => disco.file.has(path),
  readFile: async (path: string) => disco.file.get(path),
  readDirectory: async () => disco.cartella,
  saveJsonFile: async (_path: string, data: unknown) => {
    disco.scritto = data;
  },
  getConfigDir: async () => "/config",
}));

import * as backup from "@/lib/backup";
import * as binder from "@/lib/binder";
import * as compile from "@/lib/compile";
import * as history from "@/lib/history";
import { extractFrontmatter } from "@/lib/markdown";
import * as session from "@/lib/session";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Caso = any;

const campi = (d: Date | null) =>
  d && [d.getFullYear(), d.getMonth() + 1, d.getDate(), d.getHours(), d.getMinutes(), d.getSeconds()];
const bella = (v: unknown) => JSON.stringify(v, null, 2);
const chiave = (id: unknown) => (typeof id === "string" ? id : `\0${id === undefined ? "undefined" : bella(id)}`);

function contatore() {
  let n = 0;
  vi.spyOn(globalThis.crypto, "randomUUID").mockImplementation(() => `id-${++n}` as ReturnType<Crypto["randomUUID"]>);
}

async function esegui(c: Caso): Promise<unknown> {
  disco.file.clear();
  disco.cercate = [];
  disco.scritto = null;
  disco.cartella = c.entries ?? [];
  contatore();
  switch (c.op) {
    case "plan":
      return backup.incrementalSnapshotPlan(c.files, JSON.parse(c.previous));
    case "names":
      return backup.disambiguateFileNames(
        c.paths,
        c.folder,
        new Set((c.taken as string[]).map((name) => name.toLowerCase())),
      );
    case "snapshots":
      vi.setSystemTime(new Date(c.now));
      return {
        parsed: c.names.map((n: string) => campi(backup.parseBackupTimestamp(n))),
        purge: backup.getSnapshotsToPurge(c.names),
        made: backup.formatBackupTimestamp(),
      };
    case "versions":
      return {
        parsed: c.names.map((n: string) => campi(history.parseVersionName(n))),
        purge: history.versionsToPurge(c.names, c.now),
        made: history.formatVersionName(new Date(c.now)),
      };
    case "history":
      return {
        dir: history.historyDirForKey(c.key),
        changed: history.changedChars(c.before, c.after),
        write: history.shouldWriteVersion(c.check),
      };
    case "frontmatter": {
      const { frontmatter, body } = extractFrontmatter(c.text);
      return { frontmatter: frontmatter || null, body };
    }
    case "session": {
      let v;
      try {
        v = JSON.parse(c.text);
      } catch {
        return null;
      }
      if (!session.isValidSession(v)) return null;
      const s = v as Caso;
      const testo = (x: unknown) => (typeof x === "string" ? x : null);
      return {
        currentFolder: testo(s.currentFolder),
        sidebarOpen: !!s.sidebarOpen,
        splitMode: ["none", "horizontal", "vertical"].includes(s.splitMode) ? s.splitMode : "other",
        splitRatio: typeof s.splitRatio === "number" ? s.splitRatio : null,
        activePane: s.activePaneIndex === 1 ? 1 : 0,
        panes: s.panes.map((p: Caso) => ({ paths: p.paths, activePath: testo(p.activePath) })),
        content: session.sessionHasContent(s),
      };
    }
    case "snapshot":
      return bella(session.buildSessionSnapshot(c.state));
    case "manifest": {
      const m = JSON.parse(c.text);
      return [bella(m), !!m];
    }
    case "tree":
      return bella(binder.buildBinderTree(c.entries));
    case "sync": {
      const { manifest, changed } = await binder.syncManifestWithFolder("/p", JSON.parse(c.text));
      return [changed, bella(manifest)];
    }
    case "create":
      await binder.createProjectFromFolder("/p", c.title);
      return bella(disco.scritto);
    case "roots":
      await binder.findProjectRoot(c.dir, c.depth);
      return disco.cercate;
    case "compile": {
      const m = JSON.parse(c.text);
      const files = compile.flattenBinderTree(m.tree);
      for (const item of files) {
        const testo = item.path ? c.files[String(item.path)] : undefined;
        if (typeof testo === "string") disco.file.set(`/p/${item.path}`, testo);
      }
      const docs = await compile.loadCompileDocuments("/p", files);
      const config = m.compileConfig ?? binder.DEFAULT_COMPILE_CONFIG;
      const { order, selected } = compile.compileSelection(docs, m.compileConfig ?? {});
      const layout = compile.compilePrintLayout(config);
      return {
        files: files.map((f) => chiave(f.id)),
        docs: docs.map((d) => [chiave(d.id), `${d.title}`, `${d.path}`, d.wordCount, d.missing]),
        order: order.map(chiave),
        selected: [...selected].map(chiave),
        markdown: compile.buildCompiledMarkdown(docs, config),
        layout: [layout.margin, layout.fontFamily, `${layout.fontSizePt}`, layout.lineHeight],
        page: compile.buildCompiledHtmlPage(c.html, c.title, config),
      };
    }
    default:
      throw new Error(`operazione sconosciuta: ${c.op}`);
  }
}

describe("oracolo TS: logica di progetto", () => {
  it("esegue i casi dati", async () => {
    const ingresso = process.env.ORACOLO_PROJECT_INGRESSO;
    const uscita = process.env.ORACOLO_PROJECT_USCITA;
    if (!ingresso || !uscita) throw new Error("Servono ORACOLO_PROJECT_INGRESSO e ORACOLO_PROJECT_USCITA");
    const casi = JSON.parse(await readFile(ingresso, "utf8")) as Caso[];

    vi.useFakeTimers({ toFake: ["Date"] });
    const risultati: unknown[] = [];
    for (const c of casi) {
      try {
        risultati.push({ ok: await esegui(c) });
      } catch (e) {
        risultati.push({ errore: e instanceof Error ? e.message : String(e) });
      }
    }
    vi.useRealTimers();
    const benFormati = (_: string, v: unknown) => (typeof v === "string" ? v.replace(/\p{Surrogate}/gu, "\uFFFD") : v);
    await writeFile(uscita, JSON.stringify(risultati, benFormati));
    expect(risultati.length).toBe(casi.length);
  }, 3_600_000);
});
