// @vitest-environment jsdom
/**
 * Entrata vitest dell'oracolo TS della configurazione (`bun run oracolo:config`): sede, mixer,
 * caricamento e importazione delle impostazioni nello store vero, `stableJson` e snippet.
 *
 * Variabili d'ambiente:
 *  - `ORACOLO_CONFIG_INGRESSO`: file JSON con un array di casi `{ op, ... }` (li genera
 *    `crates/lettera-golden/src/generate_config.rs`);
 *  - `ORACOLO_CONFIG_USCITA`: file JSON da scrivere, un elemento per caso: `{ ok }`, con il risultato
 *    già scritto in JSON (così i surrogati soli restano), oppure `{ errore }`.
 */
import { readFile, writeFile } from "node:fs/promises";
import { describe, expect, it, vi } from "vitest";
import * as mix from "@/lib/ambient-mix";
import * as sede from "@/lib/config-location";
import { createSettingsSync, stableJson } from "@/lib/settings-sync";
import { isTriggerUnique, isValidTrigger } from "@/lib/snippets";
import { useAppStore, type AppSettings } from "@/stores/app-store";

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Caso = any;

const predefinite = useAppStore.getState().settings;
const riparti = (settings: unknown = predefinite) => useAppStore.setState({ settings: settings as AppSettings });
const impostazioni = () => useAppStore.getState().settings;
const carica = (s: unknown) => useAppStore.getState().loadSettings(s as Partial<AppSettings>);
const importa = (s: unknown) => useAppStore.getState().importSettings(s as Partial<AppSettings>);

function contatore() {
  let n = 0;
  vi.spyOn(globalThis.crypto, "randomUUID").mockImplementation(() => `id-${++n}` as ReturnType<Crypto["randomUUID"]>);
}

function esegui(c: Caso): unknown {
  contatore();
  switch (c.op) {
    case "defaults":
      return predefinite;
    case "load":
      riparti();
      if (c.first !== null) carica(JSON.parse(c.first));
      carica(sede.stripMachineLocalSettings(JSON.parse(c.second)));
      return impostazioni();
    case "import": {
      const importate = (migra: boolean) => {
        contatore();
        let incoming = JSON.parse(c.incoming);
        if (migra) {
          // La migrazione di oggi, fatta dallo store su impostazioni vuote.
          riparti({});
          carica(incoming);
          incoming = impostazioni();
        }
        riparti();
        carica(JSON.parse(c.first));
        const prima = impostazioni();
        importa(incoming);
        const dopo = impostazioni();
        riparti(prima);
        return dopo;
      };
      return { plain: importate(false), migrated: importate(true) };
    }
    case "location":
      return {
        effective: sede.effectiveConfigLocation(c.from, c.vault),
        dir: sede.configDirFor(c.from, c.appDir, c.vault),
        keys: sede.CONFIG_FILES.map((f) => sede.configSyncKey(c.from, f)),
        parsed: sede.parseConfigKey(c.key),
        plan: sede.configMigrationPlan(c.from, c.to, c.appDir, c.vault),
        strip: stableJson(sede.stripMachineLocalSettings(JSON.parse(c.settings))),
      };
    case "ambient": {
      const m = mix.normalizeAmbientMix(JSON.parse(c.mix));
      const saved = mix.normalizeSavedMixes(JSON.parse(c.saved));
      const scelto = saved[c.pick];
      return {
        mix: m,
        saved,
        legacy: mix.migrateLegacyAmbientSound(JSON.parse(c.legacy)),
        active: mix.activeChannels(m),
        found: mix.findActiveMix(m, saved)?.id ?? null,
        // Un mix salvato dai canali accesi è quello attivo, se ce ne sono.
        own: mix.findActiveMix(m, [mix.createSavedMix(c.name, m)])?.name ?? null,
        applied: scelto ? mix.applySavedMix(m, scelto) : null,
        valid: mix.validateMixName(c.name, saved, c.except ?? undefined),
        next: mix.nextMixName(saved, c.base),
      };
    }
    case "stable": {
      const [a, b, altro] = [c.a, c.b, c.c].map((t: string) => JSON.parse(t));
      const sync = createSettingsSync();
      const prima = sync.shouldBroadcast(a);
      const cambia = sync.receive(a, b);
      return [stableJson(a), stableJson(b), prima, cambia, sync.shouldBroadcast(b), sync.shouldBroadcast(altro)];
    }
    case "snippets":
      return [isValidTrigger(c.trigger), isTriggerUnique(c.trigger, JSON.parse(c.list), c.exclude ?? undefined)];
    default:
      throw new Error(`operazione sconosciuta: ${c.op}`);
  }
}

describe("oracolo TS: configurazione", () => {
  it("esegue i casi dati", async () => {
    const ingresso = process.env.ORACOLO_CONFIG_INGRESSO;
    const uscita = process.env.ORACOLO_CONFIG_USCITA;
    if (!ingresso || !uscita) throw new Error("Servono ORACOLO_CONFIG_INGRESSO e ORACOLO_CONFIG_USCITA");
    const casi = JSON.parse(await readFile(ingresso, "utf8")) as Caso[];

    const risultati = casi.map((c) => {
      try {
        return { ok: JSON.stringify(esegui(c)) };
      } catch (e) {
        return { errore: e instanceof Error ? e.message : String(e) };
      }
    });
    await writeFile(uscita, JSON.stringify(risultati));
    expect(risultati.length).toBe(casi.length);
  }, 3_600_000);
});
