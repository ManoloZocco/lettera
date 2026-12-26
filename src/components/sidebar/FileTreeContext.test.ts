import { describe, expect, it } from "vitest";
import { sortEntries } from "./FileTreeContext";

describe("sortEntries", () => {
  it("per grandezza mette prima i file più grandi", () => {
    const file = (name: string, size?: number) => ({ name, path: `/${name}`, isDirectory: size === undefined, size });
    const entries = [file("a.md", 10), file("b.md", 300), file("c"), file("d.md", 300)];
    expect(sortEntries(entries, "size").map((entry) => entry.name)).toEqual(["b.md", "d.md", "a.md", "c"]);
  });
});
