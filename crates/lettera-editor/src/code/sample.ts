import type { Nodo } from "./nodo";
export interface Voce<T extends object = {}> {
  readonly nome: string;
  valore?: T | null;
  apri(indice: number): Promise<void>;
}
type Chiave = keyof Voce | "altra";
enum Stato { Aperto = 1, Chiuso }
@Injectable()
export abstract class Elenco implements Iterable<Voce> {
  private voci: Map<string, Voce> = new Map();
  constructor(public readonly titolo: string) {}
  trova<K extends string>(nome: K): Voce | undefined {
    const voce = this.voci.get(nome) as Voce;
    return voce ?? undefined;
  }
}
declare function carica(da: string): Nodo[];
const vuoto = {} satisfies Partial<Voce>;
export const somma = (a: number, b = 2): number => a * b - Stato.Aperto;
