import { describe, expect, it } from "vitest";
import { Schema } from "@tiptap/pm/model";
import { findNear } from "./find-in-document";

const schema = new Schema({
  nodes: { doc: { content: "paragraph+" }, paragraph: { content: "text*" }, text: {} },
  marks: { bold: {} },
});

const paragraph = (...runs: string[]) =>
  schema.node("paragraph", null, runs.map((run, i) => schema.text(run, i % 2 ? [schema.mark("bold")] : [])));

const query = { text: "lago", caseSensitive: false, wholeWord: false, regex: false };

describe("findNear", () => {
  const doc = schema.node("doc", null, [
    paragraph("Il lago era fermo."),
    paragraph("Un ", "lago", " di notte"),
    paragraph("Il lago era fermo."),
    paragraph("sul lago"),
  ]);
  const index = (before: string, after: string, skip?: number) =>
    doc.resolve(findNear(doc, query, before, after, skip)!.from).index(0);

  it("brings a hit of the file to its paragraph, with the signs of the format around it", () => {
    expect(index("Un **", "** di notte")).toBe(1);
    expect(index("…sul ", "")).toBe(3);
  });

  it("tells apart two lines that are the same by how many came before", () => {
    expect(index("Il ", " era fermo.")).toBe(0);
    expect(index("Il ", " era fermo.", 1)).toBe(2);
    expect(index("Il ", " era fermo.", 9)).toBe(2);
  });

  it("finds nothing where there is nothing", () => {
    expect(findNear(doc, { ...query, text: "mare" }, "", "")).toBeUndefined();
  });
});
