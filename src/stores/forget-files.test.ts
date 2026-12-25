import { expect, it } from "vitest";
import { useAppStore } from "./app-store";

const recent = (path: string) => ({ path, name: "", folderPath: "", lastOpened: "" });

it("forgets a deleted file, and those of a deleted folder", () => {
  const { settings, closeDeletedTabs } = useAppStore.getState();
  const paths = ["/v/a.md", "/v/parte/b.md", "/v/parte due/c.md"];
  useAppStore.setState({ settings: { ...settings, recentFiles: paths.map(recent), pinnedFiles: paths } });
  const left = () => {
    const now = useAppStore.getState().settings;
    expect(now.recentFiles.map((file) => file.path)).toEqual(now.pinnedFiles);
    return now.pinnedFiles;
  };

  closeDeletedTabs("/v/parte");
  expect(left()).toEqual(["/v/a.md", "/v/parte due/c.md"]);
  closeDeletedTabs("/v/a.md");
  expect(left()).toEqual(["/v/parte due/c.md"]);
});
