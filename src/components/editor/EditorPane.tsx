import { useEffect, useCallback, lazy, Suspense } from "react";
import { useTranslation } from "react-i18next";
import { useShallow } from "zustand/react/shallow";
import { useAppStore, isPreviewTab } from "@/stores/app-store";
import { NEW_FILE } from "@/lib/path-utils";
import { TipTapEditor } from "./TipTapEditor";
import { ImageViewer } from "./ImageViewer";
const CardModeView = lazy(() =>
  import("../card-mode/CardModeView").then((m) => ({ default: m.CardModeView }))
);
const CodeView = lazy(() => import("./CodeView").then((m) => ({ default: m.CodeView })));
const MarkdownPreview = lazy(() =>
  import("./MarkdownPreview").then((m) => ({ default: m.MarkdownPreview }))
);
import { PaneTabBar } from "./PaneTabBar";
import { cn } from "@/lib/utils";

interface EditorPaneProps {
  paneIndex: 0 | 1;
}

/** The active tab's content, read without subscribing (see the selector above). */
function readTabContent(paneIndex: 0 | 1): string {
  const pane = useAppStore.getState().panes[paneIndex];
  return pane.tabs.find((t) => t.id === pane.activeTabId)?.content ?? "";
}

export function EditorPane({ paneIndex }: EditorPaneProps) {
  const { t } = useTranslation();
  // Primitives only, compared shallowly: the active tab object is replaced on
  // every keystroke, and selecting it (or the pane) would re-render the whole
  // rich-text editor each time. Its content is selected only for the views
  // that draw from it; TipTapEditor reads it once on mount and then follows
  // the store by itself.
  const activeTab = useAppStore(
    useShallow((s) => {
      const pane = s.panes[paneIndex];
      const tab = pane.tabs.find((t) => t.id === pane.activeTabId);
      if (!tab) return null;
      const content = tab.content ?? "";
      const isImage = content.startsWith("__IMAGE__:") || content === "__IMAGE_ERROR__";
      const isCardMode = tab.isCardMode ?? false;
      const isCode = tab.kind === "code";
      const isPreview = isPreviewTab(tab);
      return {
        id: tab.id,
        path: tab.path,
        // Only a rich-text tab is loaded from disk here: code and preview tabs have
        // no content of their own to load, and images and Card Mode bring theirs.
        needsLoad: tab.kind === undefined && !tab.content && !isImage && !isCardMode,
        isImage,
        isCardMode,
        isCode,
        isPreview,
        previewSourceId: tab.previewSourceId,
        codeLanguage: tab.codeLanguage ?? "plain",
        // A code view reads its text once on mount and then follows the store.
        viewContent: isImage || isCardMode ? content : null,
      };
    }),
  );
  const activePaneIndex = useAppStore((s) => s.activePaneIndex);
  const setActivePaneIndex = useAppStore((s) => s.setActivePaneIndex);
  const splitMode = useAppStore((s) => s.splitMode);
  const isActive = activePaneIndex === paneIndex;
  const isSplit = splitMode !== "none";

  // Load file content when needed
  useEffect(() => {
    if (activeTab?.needsLoad && activeTab.path !== NEW_FILE) {
      useAppStore.getState().openFileInPane(activeTab.path, paneIndex);
    }
  }, [activeTab, paneIndex]);

  const handleClick = useCallback(() => {
    if (!isActive) setActivePaneIndex(paneIndex);
  }, [isActive, paneIndex, setActivePaneIndex]);

  if (!activeTab) {
    return (
      // eslint-disable-next-line jsx-a11y/click-events-have-key-events -- focus entering the pane activates it through onFocusCapture
      <div
        role={isSplit ? "region" : undefined}
        aria-label={isSplit ? t("split.paneLabel", { n: paneIndex + 1 }) : undefined}
        className={cn("editor-pane editor-pane-empty", isActive && isSplit && "editor-pane-active")}
        onClick={handleClick}
      >
        <span className="text-muted-foreground text-sm">{t("editor.noFileOpen")}</span>
      </div>
    );
  }


  // ImageViewer and CardModeView need a key per-tab so they remount on file change.
  // TipTapEditor must NOT remount on tab switch — it manages tabs internally via
  // paneIndex and the tabCacheRef. A stable pane-scoped key keeps the editor
  // mounted continuously so its ProseMirror state cache survives tab switches.
  const mediaKey = `${activeTab.id}-pane-${paneIndex}`;
  const tiptapKey = `tiptap-pane-${paneIndex}`;

  return (
    // eslint-disable-next-line jsx-a11y/click-events-have-key-events -- focus entering the pane activates it through onFocusCapture
    <div
      role={isSplit ? "region" : undefined}
      aria-label={isSplit ? t("split.paneLabel", { n: paneIndex + 1 }) : undefined}
      className={cn("editor-pane", isActive && isSplit && "editor-pane-active")}
      // Focus entering a pane (Tab, a tab switch) makes it the active one, as a click does.
      onFocusCapture={handleClick}
      onClick={handleClick}
    >
      {isSplit && <PaneTabBar paneIndex={paneIndex} />}
      {activeTab.isImage ? (
        <ImageViewer key={mediaKey} content={activeTab.viewContent ?? ""} filePath={activeTab.path} />
      ) : activeTab.isPreview ? (
        <Suspense fallback={<div role="status" className="flex-1 flex items-center justify-center text-muted-foreground text-sm">{t("common.loading")}</div>}>
          <MarkdownPreview
            key={mediaKey}
            sourceId={activeTab.previewSourceId ?? ""}
            path={activeTab.path}
          />
        </Suspense>
      ) : activeTab.isCode ? (
        <Suspense fallback={<div role="status" className="flex-1 flex items-center justify-center text-muted-foreground text-sm">{t("common.loading")}</div>}>
          <CodeView
            key={mediaKey}
            tabId={activeTab.id}
            paneIndex={paneIndex}
            path={activeTab.path}
            content={readTabContent(paneIndex)}
            language={activeTab.codeLanguage}
          />
        </Suspense>
      ) : activeTab.isCardMode ? (
        <Suspense fallback={<div role="status" className="flex-1 flex items-center justify-center text-muted-foreground text-sm">{t("common.loading")}</div>}>
          <CardModeView key={mediaKey} tabId={activeTab.id} content={activeTab.viewContent ?? ""} />
        </Suspense>
      ) : (
        <TipTapEditor key={tiptapKey} content={readTabContent(paneIndex)} paneIndex={paneIndex} />
      )}
    </div>
  );
}
