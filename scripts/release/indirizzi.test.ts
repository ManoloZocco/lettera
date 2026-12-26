import { describe, expect, it } from "vitest";
import { conIndirizziNormali, sistemiMancanti } from "./indirizzi";

const api = (id: number) => `https://api.github.com/repos/ManoloZocco/Lettera/releases/assets/${id}`;
const normale = (nome: string) => `https://github.com/ManoloZocco/lettera/releases/download/v0.2.93/${nome}`;
const files = [
  { apiUrl: api(1), url: normale("Lettera_0.2.93_aarch64.app.tar.gz") },
  // L'azione e `gh` possono scrivere il nome del repo con maiuscole diverse.
  { apiUrl: api(2).replace("Lettera", "lettera"), url: normale("Lettera_0.2.93_x64-setup.exe") },
];
const manifesto = (platforms: Record<string, string>) => ({
  version: "0.2.93",
  platforms: Object.fromEntries(Object.entries(platforms).map(([nome, url]) => [nome, { url, signature: `firma ${nome}` }])),
});

describe("indirizzi di latest.json", () => {
  it("mette quelli da cui si scarica, e lascia il resto com'è", () => {
    const dopo = conIndirizziNormali(manifesto({ "darwin-aarch64": api(1), "windows-x86_64": api(2) }), files);
    expect(dopo).toEqual(manifesto({ "darwin-aarch64": files[0].url, "windows-x86_64": files[1].url }));
  });

  it("non cambia quelli già normali", () => {
    const prima = manifesto({ "darwin-aarch64": files[0].url });
    expect(conIndirizziNormali(prima, files)).toEqual(prima);
  });

  it("si ferma se un file non è nella release", () => {
    expect(() => conIndirizziNormali(manifesto({ "linux-x86_64": api(9) }), files)).toThrow("linux-x86_64");
  });

  it("dice quali sistemi mancano", () => {
    const senzaWindows = manifesto({ "darwin-aarch64": "", "darwin-x86_64": "", "linux-x86_64": "", "linux-x86_64-deb": "" });
    expect(sistemiMancanti(senzaWindows)).toEqual(["windows-x86_64"]);
  });
});
