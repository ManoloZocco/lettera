import { useEffect, useRef } from "react";
import { Annotation, Compartment, EditorState, Transaction, type Text } from "@codemirror/state";
import {
  EditorView,
  keymap,
  lineNumbers,
  highlightActiveLine,
  highlightActiveLineGutter,
  drawSelection,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab, undo, redo } from "@codemirror/commands";
import { search, searchKeymap, openSearchPanel, gotoLine } from "@codemirror/search";
import { indentOnInput, syntaxHighlighting } from "@codemirror/language";
import { useAppStore, type Tab } from "@/stores/app-store";
import { useViewRequest } from "@/hooks/useViewRequest";
import { useCursorStore } from "@/stores/cursor-store";
import { loadCodeLanguage, type CodeLanguageId } from "@/lib/code-languages";
import { notifyCodeScroll, notifyCodeTextChange, registerCodeView, takePendingReveal } from "@/lib/code-view-registry";
import { useAutoSave } from "@/hooks/useAutoSave";
import { codeTwin, findTab } from "@/lib/tab-text";
import { eventToKeyCombo, getAction, resolveKeybindings } from "@/lib/keybindings";
import { isTauriDesktop, saveOrSaveAs } from "@/lib/tauri";
import { registerContentFlusher } from "@/lib/editor-content-flush";
import { detectLineSeparator } from "@/lib/line-separator";
import { codeViewHighlightStyle, codeViewTheme } from "./code-view-theme";
import { codeViewPhrases } from "./code-view-phrases";
import i18n from "@/i18n";
import { markWriteReadyAfterPaint } from "@/lib/write-ready";
import { codeMirrorKeySink, deliverEarlyKeys, mayTakeCaret } from "@/lib/early-keys";

interface CodeViewProps {
  tabId: string;
  paneIndex: 0 | 1;
  path: string;
  content: string;
  language: CodeLanguageId;
}

/** An edit that does not come from this view: from the disk, or from the view of the same file in the other pane. */
const fromOutside = Annotation.define<boolean>();

/** Of all the tabs that have this file as code: their views hold the same text. */
function patchTab(tabId: string, patch: Partial<Tab>): void {
  useAppStore.getState().updateTab(tabId, patch, { syncMatchingPath: true });
}

/** The change that puts `insert` in place of the whole text. */
const wholeText = (view: EditorView, insert: string | Text) => ({ from: 0, to: view.state.doc.length, insert });

function revealLine(view: EditorView, line: number): void {
  const target = view.state.doc.line(Math.min(Math.max(1, line), view.state.doc.lines));
  view.dispatch({ selection: { anchor: target.from }, scrollIntoView: true });
  view.focus();
}

function publishCursor(paneIndex: 0 | 1, state: EditorState): void {
  const { head } = state.selection.main;
  const line = state.doc.lineAt(head);
  useCursorStore.getState().setPaneCursorPosition(paneIndex, { line: line.number, col: head - line.from + 1 });
}

/** A plain-text or source file, shown and edited exactly as it is on disk. */
export function CodeView({ tabId, paneIndex, path, content, language }: CodeViewProps) {
  const hostRef = useRef<HTMLDivElement>(null);
  const viewRef = useRef<EditorView | null>(null);

  useAutoSave(paneIndex);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;

    // Save in the webview. On desktop the native menu's accelerator is the default combo,
    // so that one is left to the menu (it would otherwise save twice); a remapped one is ours.
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.defaultPrevented) return;
      const combo = resolveKeybindings(useAppStore.getState().keybindings)["file.save"];
      if (eventToKeyCombo(e) !== combo) return;
      if (isTauriDesktop() && combo === getAction("file.save")?.defaultKey) return;
      e.preventDefault();
      void saveOrSaveAs();
    };
    host.addEventListener("keydown", onKeyDown);

    const languageSlot = new Compartment();
    const editableSlot = new Compartment();
    const access = (readOnly: boolean) => [EditorState.readOnly.of(readOnly), EditorView.editable.of(!readOnly)];

    // The file can be on screen in the other pane, with edits that the store does not have yet.
    const text = codeTwin(tabId)?.getText() ?? content;
    const view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: text,
        extensions: [
          EditorState.lineSeparator.of(detectLineSeparator(text)),
          lineNumbers(),
          highlightActiveLineGutter(),
          highlightActiveLine(),
          drawSelection(),
          history(),
          indentOnInput(),
          search({ top: true }),
          EditorState.phrases.of(codeViewPhrases(i18n.t)),
          keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap, indentWithTab]),
          syntaxHighlighting(codeViewHighlightStyle),
          codeViewTheme,
          EditorView.contentAttributes.of({ spellcheck: "false", autocorrect: "off", autocapitalize: "off" }),
          // Markdown is prose: a paragraph is one long line, wrapped like the text it becomes.
          language === "markdown" || language === "mdx" ? EditorView.lineWrapping : [],
          languageSlot.of([]),
          editableSlot.of(access(useAppStore.getState().isUpdating)),
          EditorView.updateListener.of((update) => {
            if (update.docChanged) {
              if (!update.transactions.some((tr) => tr.annotation(fromOutside))) {
                codeTwin(tabId)?.follow?.(update.changes, update.state.doc);
                if (findTab(tabId)?.isUnsaved === false) patchTab(tabId, { isUnsaved: true });
              }
              notifyCodeTextChange(tabId);
            }
            if (update.docChanged || update.selectionSet) publishCursor(paneIndex, update.state);
          }),
        ],
      }),
    });
    viewRef.current = view;
    // The status bar still has the position in the file that was here before.
    publishCursor(paneIndex, view.state);
    // Like the Markdown editor, the view takes the caret when it opens, so a
    // file opened from the Finder can be typed in straight away. Not in the
    // other pane, and not away from a field the user is typing in.
    if (useAppStore.getState().activePaneIndex === paneIndex && mayTakeCaret(view.dom)) {
      view.focus();
      // Keys typed before the view existed (src/lib/early-keys.ts).
      deliverEarlyKeys(codeMirrorKeySink(view));
    }
    markWriteReadyAfterPaint();

    let cancelled = false;
    void loadCodeLanguage(language).then((ext) => {
      if (!cancelled && ext) view.dispatch({ effects: languageSlot.reconfigure(ext) });
    });

    // The tab's text is only written when the view goes; store actions that
    // copy or move the tab before then get it through flushEditorContent().
    const writeBack = () => {
      const text = view.state.sliceDoc();
      if (findTab(tabId) && findTab(tabId)?.content !== text) patchTab(tabId, { content: text });
    };
    const unregisterFlusher = registerContentFlusher(writeBack);

    const unregister = registerCodeView(paneIndex, tabId, {
      getText: () => view.state.sliceDoc(),
      undo: () => undo(view),
      redo: () => redo(view),
      openSearch: () => openSearchPanel(view),
      gotoLine: () => gotoLine(view),
      revealLine: (line) => revealLine(view, line),
      replaceText: (text) => view.dispatch({ changes: wholeText(view, text) }),
      follow: (changes, doc) =>
        view.dispatch({
          changes: changes.length === view.state.doc.length ? changes : wholeText(view, doc),
          annotations: [fromOutside.of(true), Transaction.addToHistory.of(false)],
        }),
      setReadOnly: (readOnly) =>
        view.dispatch({ effects: editableSlot.reconfigure(access(readOnly)) }),
    });

    // Scrolling reports the first visible line, at most once per animation frame.
    // A linked Markdown preview follows it; nothing listens otherwise.
    let scrollFrame: number | null = null;
    const onScroll = () => {
      if (scrollFrame !== null) return;
      scrollFrame = requestAnimationFrame(() => {
        scrollFrame = null;
        const block = view.lineBlockAtHeight(view.scrollDOM.scrollTop);
        const topLine = view.state.doc.lineAt(block.from).number;
        notifyCodeScroll(tabId, topLine, view.state.doc.lines);
      });
    };
    view.scrollDOM.addEventListener("scroll", onScroll);

    const pending = takePendingReveal(path);
    if (pending !== null) revealLine(view, pending);

    // A reload from disk replaces the text; a save only confirms it. When a
    // save lands after more typing, the tab must stay marked as edited.
    // The store changes on every keystroke (the cursor position goes through
    // it), and copying the document is linear in its size: it is read only
    // when this tab's text, saved state or disk version actually changed.
    const initial = findTab(tabId);
    let lastDiskVersion = initial?.diskVersion;
    let lastContent = initial?.content;
    let lastUnsaved = initial?.isUnsaved;
    const unsubscribe = useAppStore.subscribe((state) => {
      const tab = state.panes.flatMap((p) => p.tabs).find((t) => t.id === tabId);
      if (!tab) return;
      if (
        tab.diskVersion === lastDiskVersion &&
        tab.content === lastContent &&
        tab.isUnsaved === lastUnsaved
      ) {
        return;
      }
      const diskChanged = tab.diskVersion !== lastDiskVersion;
      lastDiskVersion = tab.diskVersion;
      lastContent = tab.content;
      lastUnsaved = tab.isUnsaved;
      if (!diskChanged && tab.isUnsaved) return;
      const text = view.state.sliceDoc();
      if (diskChanged) {
        if (tab.content !== text) {
          view.dispatch({
            changes: wholeText(view, tab.content),
            annotations: fromOutside.of(true),
          });
        }
        return;
      }
      if (tab.content !== text) patchTab(tabId, { isUnsaved: true });
    });

    return () => {
      cancelled = true;
      unsubscribe();
      unregister();
      unregisterFlusher();
      view.scrollDOM.removeEventListener("scroll", onScroll);
      host.removeEventListener("keydown", onKeyDown);
      if (scrollFrame !== null) cancelAnimationFrame(scrollFrame);
      writeBack();
      view.destroy();
      viewRef.current = null;
    };
    // The view is created once per tab (EditorPane keys it by tab id); later
    // content changes reach it through the store subscription above.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tabId, paneIndex]);

  // Find / go-to-line requests from the menu and the palette, as TipTapEditor handles them.
  useViewRequest(useAppStore((s) => s.findRequest), paneIndex, () => viewRef.current && openSearchPanel(viewRef.current));
  useViewRequest(useAppStore((s) => s.goToLineRequest), paneIndex, () => viewRef.current && gotoLine(viewRef.current));

  return <div ref={hostRef} className="code-view flex-1 min-h-0 overflow-hidden" data-testid="code-view" />;
}
