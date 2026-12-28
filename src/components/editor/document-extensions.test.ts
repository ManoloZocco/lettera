import { describe, expect, it } from "vitest";
import { createDocumentExtensions } from "./document-extensions";

function names(options: Parameters<typeof createDocumentExtensions>[0]): string[] {
  return createDocumentExtensions(options).map((extension) => extension.name);
}

/** The extensions that type, edit or follow the cursor: the read-only preview leaves them out. */
const EDITING_ONLY = [
  "placeholder",
  "typography",
  "autoCloseBrackets",
  "linkStoredMarksCleaner",
  "characterCount",
  "readOnlyLock",
  "imageDrop",
  "snippetExpander",
  "tabKey",
  "blockExit",
  "dialogueFocus",
  "focusScope",
  "focusedBlock",
];

describe("createDocumentExtensions", () => {
  it("includes the editing extensions when readOnly is not set", () => {
    const all = names({ placeholder: "" });
    for (const name of EDITING_ONLY) expect(all).toContain(name);
  });

  it("with readOnly, drops the editing extensions and keeps the rest in the same order", () => {
    const all = names({ placeholder: "" });
    expect(names({ placeholder: "", readOnly: true })).toEqual(all.filter((n) => !EDITING_ONLY.includes(n)));
  });

  it("with readOnly, keeps the schema and the rendering extensions", () => {
    const readOnly = names({ placeholder: "", readOnly: true });
    expect(readOnly).toEqual(expect.arrayContaining(["starterKit", "link", "image", "table", "mermaidDiagram", "callout", "variable"]));
  });
});
