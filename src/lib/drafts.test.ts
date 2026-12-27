import { beforeEach, describe, expect, it, vi } from "vitest";
import { NEW_FILE } from "@/lib/path-utils";
import { useAppStore, type Tab } from "@/stores/app-store";

const file = vi.hoisted(() => ({ text: null as string | null, writes: 0, fails: false }));
vi.mock("@/lib/tauri", () => ({
  getConfigDir: async () => "/config",
  saveJsonFile: async (_path: string, data: unknown) => {
    file.writes++;
    if (file.fails) throw new Error("disk full");
    file.text = JSON.stringify(data);
  },
  loadJsonFile: async () => (file.text === null ? null : JSON.parse(file.text)),
}));

const draft = (id: string, fields: Partial<Tab> = {}): Tab => ({ id, path: NEW_FILE, title: id, content: `<p>${id}</p>`, isUnsaved: true, ...fields });
const open = (left: Tab[], right: Tab[] = []) =>
  useAppStore.setState({ panes: [{ tabs: left, activeTabId: left[0]?.id ?? null }, { tabs: right, activeTabId: right[0]?.id ?? null }] });
const panes = () => useAppStore.getState().panes;

/** The module as a new start of the app has it. */
const start = () => {
  vi.resetModules();
  useAppStore.setState(useAppStore.getInitialState());
  vi.doMock("@/stores/app-store", async (original) => ({ ...(await original<object>()), useAppStore }));
  return import("./drafts");
};

describe("drafts", () => {
  beforeEach(() => {
    Object.assign(file, { text: null, writes: 0, fails: false });
  });

  it("opens again, after a crash, the documents that had no file", async () => {
    let drafts = await start();
    const script = { kind: "code", codeLanguage: "python", content: "print(1)" } as const;
    open([draft("a", { frontmatter: "---\nx: 1\n---\n" })], [draft("b.py", script)]);
    await drafts.keepDrafts(drafts.draftsOf(panes()));

    drafts = await start();
    await drafts.reopenDrafts();
    expect(panes()[0].tabs).toMatchObject([
      { title: "a", content: "<p>a</p>", frontmatter: "---\nx: 1\n---\n", isUnsaved: true, path: NEW_FILE },
      { title: "b.py", ...script, isUnsaved: true },
    ]);
  });

  it("keeps the extension of an MDX file, or it would be saved as Markdown", async () => {
    const { codeLanguageForPath } = await import("@/lib/code-languages");
    const drafts = await start();
    const path = "/x/pagina.mdx";
    const content = "<Grafico />\n";
    open([draft("pagina", { path, saveFailed: true, kind: "code", codeLanguage: codeLanguageForPath(path), content })]);
    await drafts.keepDrafts(drafts.draftsOf(panes()));
    expect(JSON.parse(file.text!).documents).toMatchObject([{ title: "pagina.mdx", codeLanguage: "mdx", content }]);
  });

  it("leaves out what has a file, what is empty, and the second view of a document", async () => {
    const { draftsOf } = await start();
    open(
      [draft("a", { twinKey: "k" }), draft("file", { path: "/x/file.md" }), draft("vuoto", { content: "<p></p>" }), draft("saved", { isUnsaved: false })],
      [draft("a2", { twinKey: "k" })],
    );
    expect(draftsOf(panes()).map((d) => d.title)).toEqual(["a"]);
  });

  it("takes also the changes of a file that cannot be written", async () => {
    const { draftsOf } = await start();
    open([draft("disco staccato", { path: "/x/uno.md", saveFailed: true }), draft("tornato", { path: "/x/due.md", saveFailed: true, isUnsaved: false })]);
    expect(draftsOf(panes()).map((d) => d.title)).toEqual(["disco staccato"]);
  });

  it("takes also the changes of a file, if the user saves by hand", async () => {
    let drafts = await start();
    useAppStore.setState((s) => ({ settings: { ...s.settings, autoSaveInterval: 0 } }));
    open([draft("uno", { path: "/x/uno.md" }), draft("saved", { path: "/x/due.md", isUnsaved: false })], [draft("uno di là", { path: "/x/uno.md" })]);
    await drafts.keepDrafts(drafts.draftsOf(panes()));
    drafts = await start();
    await drafts.reopenDrafts();
    // The file is not touched: it is the user who compares the two.
    expect(panes()[0].tabs).toMatchObject([{ title: "uno", content: "<p>uno</p>", isUnsaved: true, path: NEW_FILE }]);
  });

  it("writes only what changed, and forgets a document that was saved or closed", async () => {
    const { draftsOf, keepDrafts } = await start();
    await keepDrafts([]);
    expect(file.writes).toBe(0);
    open([draft("a")]);
    await keepDrafts(draftsOf(panes()));
    await keepDrafts(draftsOf(panes()));
    expect(file.writes).toBe(1);
    open([]);
    await keepDrafts(draftsOf(panes()));
    expect(JSON.parse(file.text!)).toEqual({ version: 1, documents: [] });
  });

  it("does not put them aside again once the user has closed the window", async () => {
    const { draftsOf, dropDrafts, keepDrafts } = await start();
    open([draft("a")]);
    await keepDrafts(draftsOf(panes()));
    await dropDrafts();
    await keepDrafts(draftsOf(panes()));
    expect(JSON.parse(file.text!)).toEqual({ version: 1, documents: [] });
  });

  it("tries again after a write that failed", async () => {
    const { draftsOf, keepDrafts } = await start();
    vi.spyOn(console, "error").mockImplementation(() => {});
    open([draft("a")]);
    file.fails = true;
    await keepDrafts(draftsOf(panes()));
    file.fails = false;
    await keepDrafts(draftsOf(panes()));
    expect(JSON.parse(file.text!).documents).toHaveLength(1);
  });

  it("does not stop at a file that is not its own", async () => {
    file.text = '{"documents":[null,{"title":1},{"title":"b","content":"<p>b</p>"}]}';
    const { reopenDrafts } = await start();
    await reopenDrafts();
    expect(panes()[0].tabs.map((tab) => tab.title)).toEqual(["b"]);
  });
});
