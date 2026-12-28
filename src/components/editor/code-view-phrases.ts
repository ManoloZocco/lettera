import type { TFunction } from "i18next";

/** The words of CodeMirror, that has them in English: its search, "Go to line", and what it tells the screen reader. */
export function codeViewPhrases(t: TFunction): Record<string, string> {
  return {
    Find: t("findReplace.searchInput"),
    Replace: t("findReplace.replaceInput"),
    next: t("codeSearch.next"),
    previous: t("codeSearch.previous"),
    all: t("codeSearch.all"),
    "match case": t("findReplace.matchCase"),
    regexp: t("find.regex"),
    "by word": t("findReplace.matchWholeWord"),
    replace: t("findReplace.replaceOne"),
    "replace all": t("findReplace.replaceAll"),
    close: t("findReplace.close"),
    "Go to line": t("codeSearch.goToLine"),
    go: t("codeSearch.go"),
    "current match": t("codeSearch.currentMatch"),
    "on line": t("codeSearch.onLine"),
    "replaced match on line $": t("codeSearch.replacedOnLine"),
    "replaced $ matches": t("codeSearch.replacedCount"),
  };
}
