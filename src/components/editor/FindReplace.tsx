import { useState, useEffect, useCallback, useRef } from "react";
import { useTranslation } from "react-i18next";
import { AnimatePresence, motion } from "@/lib/motion";
import type { Editor } from "@tiptap/react";
import { X, ChevronDown, ChevronUp, Replace, ReplaceAll } from "lucide-react";
import { TextSelection, Plugin, PluginKey, type Transaction } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";
import { findInDocument, replaceResults, type FindResult } from "@/lib/find-in-document";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/Button";

interface FindReplaceProps {
  editor: Editor;
  visible: boolean;
  onClose: () => void;
  showReplace?: boolean;
}

export function FindReplace({
  editor,
  visible,
  onClose,
  showReplace: initialShowReplace = false,
}: FindReplaceProps) {
  const { t } = useTranslation();
  const [searchTerm, setSearchTerm] = useState("");
  const [replaceTerm, setReplaceTerm] = useState("");
  const [showReplace, setShowReplace] = useState(initialShowReplace);
  const [caseSensitive, setCaseSensitive] = useState(false);
  const [wholeWord, setWholeWord] = useState(false);
  const [useRegex, setUseRegex] = useState(false);
  const [results, setResults] = useState<FindResult[]>([]);
  const [currentIndex, setCurrentIndex] = useState(-1);
  const pluginRegistered = useRef(false);

  // Register the highlight plugin once
  useEffect(() => {
    if (pluginRegistered.current) return;
    if (!editor.view.state.plugins.some((p) => p.spec.key === findHighlightKey)) {
      const plugin = new Plugin({
        key: findHighlightKey,
        state: {
          init() { return DecorationSet.empty; },
          apply(tr, decos) {
            const meta = tr.getMeta(findHighlightKey);
            if (meta) return meta;
            return decos.map(tr.mapping, tr.doc);
          },
        },
        props: {
          decorations(state) {
            return this.getState(state);
          },
        },
      });
      editor.view.updateState(
        editor.view.state.reconfigure({ plugins: [...editor.view.state.plugins, plugin] })
      );
    }
    pluginRegistered.current = true;
  }, [editor]);

  // Set while the results are of a text that has changed since.
  const refresh = useRef<ReturnType<typeof setTimeout> | null>(null);
  const settle = useCallback(() => {
    if (refresh.current === null) return false;
    clearTimeout(refresh.current);
    refresh.current = null;
    return true;
  }, []);

  const show = useCallback((found: FindResult[], index: number, scroll: boolean) => {
    settle();
    setResults(found);
    setCurrentIndex(found.length > 0 ? index : -1);
    applyHighlights(editor, found, index);
    if (scroll && found[index]) scrollToResult(editor, found[index]);
  }, [editor, settle]);

  const find = useCallback(
    () => findInDocument(editor.state.doc, { text: searchTerm, caseSensitive, wholeWord, regex: useRegex }),
    [editor, searchTerm, caseSensitive, wholeWord, useRegex],
  );

  const search = useCallback(() => {
    if (searchTerm.trim()) {
      show(find(), 0, true);
    } else {
      setResults([]);
      setCurrentIndex(-1);
      clearHighlights(editor);
    }
  }, [searchTerm, editor, find, show]);

  // Debounce search to avoid lag while typing
  useEffect(() => {
    const timeout = setTimeout(search, 150);
    return () => clearTimeout(timeout);
  }, [search]);

  /** Looks again, from the cursor on. */
  const update = useCallback(() => {
    const found = find();
    show(found, Math.max(0, indexFrom(found, editor.state.selection.from)), false);
  }, [editor, find, show]);

  // The text can change while the panel is open: the old results would replace the wrong words.
  // Not the `update` event: a file read again from the disk does not send it.
  useEffect(() => {
    if (!visible || !searchTerm.trim()) return;
    const onTransaction = ({ transaction }: { transaction: Transaction }) => {
      if (!transaction.docChanged) return;
      settle();
      refresh.current = setTimeout(update, 150);
    };
    editor.on("transaction", onTransaction);
    return () => {
      editor.off("transaction", onTransaction);
      settle();
    };
  }, [visible, searchTerm, editor, settle, update]);

  useEffect(() => {
    setShowReplace(initialShowReplace);
  }, [initialShowReplace]);

  const goToNext = () => {
    if (refresh.current !== null) return void update();
    if (results.length === 0) return;
    const next = (currentIndex + 1) % results.length;
    setCurrentIndex(next);
    applyHighlights(editor, results, next);
    scrollToResult(editor, results[next]!);
  };

  const goToPrev = () => {
    if (refresh.current !== null) return void update();
    if (results.length === 0) return;
    const prev = (currentIndex - 1 + results.length) % results.length;
    setCurrentIndex(prev);
    applyHighlights(editor, results, prev);
    scrollToResult(editor, results[prev]!);
  };

  const handleReplace = () => {
    if (refresh.current !== null) return void update();
    const result = results[currentIndex];
    if (!result) return;
    editor.view.dispatch(replaceResults(editor.state.tr, [result], replaceTerm));
    const found = find();
    show(found, Math.max(0, indexFrom(found, result.from + replaceTerm.length)), true);
  };

  const handleReplaceAll = () => {
    const found = refresh.current !== null ? find() : results;
    if (found.length === 0) return;
    editor.view.dispatch(replaceResults(editor.state.tr, found, replaceTerm));
    search();
  };

  const handleClose = useCallback(() => {
    clearHighlights(editor);
    setSearchTerm("");
    setReplaceTerm("");
    setResults([]);
    setCurrentIndex(-1);
    onClose();
    // The text is where the user was: hand the focus back to it.
    editor.commands.focus();
  }, [editor, onClose]);

  // Handle Escape to close
  useEffect(() => {
    if (!visible) return;
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") handleClose();
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [visible, handleClose]);

  return (
    <AnimatePresence>
      {visible && (
        <motion.div
          initial={{ opacity: 0, y: -10, scale: 0.95 }}
          animate={{ opacity: 1, y: 0, scale: 1 }}
          exit={{ opacity: 0, y: -10, scale: 0.95 }}
          transition={{ type: "spring", stiffness: 400, damping: 30 }}
          role="search"
          aria-label={t("find.label")}
          className="absolute top-2 right-4 z-(--z-floating) bg-background border border-border rounded-lg shadow-lg p-3 min-w-[340px]"
        >
          {/* Search row */}
          <div className="flex items-center gap-1.5 mb-1.5">
            <input
              type="text"
              value={searchTerm}
              onChange={(e) => setSearchTerm(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  if (e.shiftKey) {
                    goToPrev();
                  } else {
                    goToNext();
                  }
                } else if (e.key === "ArrowDown" || (e.key === "ArrowRight" && e.altKey)) {
                  e.preventDefault();
                  goToNext();
                } else if (e.key === "ArrowUp" || (e.key === "ArrowLeft" && e.altKey)) {
                  e.preventDefault();
                  goToPrev();
                }
              }}
              placeholder={t("find.placeholder")}
              aria-label={t("findReplace.searchInput", "Find")}
              className="flex-1 h-7 px-2 text-sm rounded-sm border border-control bg-secondary text-foreground outline-hidden focus:border-primary"
              // eslint-disable-next-line jsx-a11y/no-autofocus -- the search field opens on the user's own action
              autoFocus
            />
            <span
              className="text-xs text-muted-foreground min-w-[50px] text-center"
              role="status"
              aria-live="polite"
              aria-atomic="true"
            >
              <span aria-hidden="true">
                {results.length > 0
                  ? `${currentIndex + 1}/${results.length}`
                  : "0/0"}
              </span>
              <span className="sr-only">
                {results.length > 0
                  ? t("find.resultOf", { current: currentIndex + 1, total: results.length })
                  : searchTerm.trim()
                    ? t("find.noMatches")
                    : ""}
              </span>
            </span>
            <Button variant="ghost" size="icon"
              onClick={goToPrev}
              onMouseDown={(e) => e.preventDefault()}
              aria-label={t("findReplace.previousMatch", "Previous match")}
             
              title={t("find.previous")}
            >
              <ChevronUp size={14} aria-hidden="true" />
            </Button>
            <Button variant="ghost" size="icon"
              onClick={goToNext}
              onMouseDown={(e) => e.preventDefault()}
              aria-label={t("findReplace.nextMatch", "Next match")}
             
              title={t("find.next")}
            >
              <ChevronDown size={14} aria-hidden="true" />
            </Button>
            <Button variant="ghost" size="icon"
              onClick={handleClose}
              aria-label={t("findReplace.close", "Close")}
              title={t("find.close")}
            >
              <X size={14} aria-hidden="true" />
            </Button>
          </div>

          {/* Options */}
          <div className="flex items-center gap-2 mb-1.5">
            <OptionButton
              label="Aa"
              active={caseSensitive}
              onClick={() => setCaseSensitive(!caseSensitive)}
              title={t("find.caseSensitive")}
              ariaLabel={t("findReplace.matchCase", "Match case")}
            />
            <OptionButton
              label="W"
              active={wholeWord}
              onClick={() => setWholeWord(!wholeWord)}
              title={t("find.wholeWord")}
              ariaLabel={t("findReplace.matchWholeWord", "Match whole word")}
            />
            <OptionButton
              label=".*"
              active={useRegex}
              onClick={() => setUseRegex(!useRegex)}
              title={t("find.regex")}
              ariaLabel={t("findReplace.useRegex", "Use regular expression")}
            />
            <button
              onClick={() => setShowReplace(!showReplace)}
              aria-expanded={showReplace}
              className="ml-auto py-1 text-xs text-muted-foreground hover:text-foreground"
            >
              {showReplace ? t("find.hideReplace") : t("find.replace")}
            </button>
          </div>

          {/* Replace row */}
          <AnimatePresence>
            {showReplace && (
              <motion.div
                initial={{ height: 0, opacity: 0 }}
                animate={{ height: "auto", opacity: 1 }}
                exit={{ height: 0, opacity: 0 }}
                transition={{ duration: 0.15 }}
                className="overflow-hidden"
              >
                <div className="flex items-center gap-1.5 mt-1">
                  <input
                    type="text"
                    value={replaceTerm}
                    onChange={(e) => setReplaceTerm(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter") handleReplace();
                    }}
                    placeholder={t("find.replacePlaceholder")}
                    aria-label={t("findReplace.replaceInput", "Replace with")}
                    className="flex-1 h-7 px-2 text-sm rounded-sm border border-control bg-secondary text-foreground outline-hidden focus:border-primary"
                  />
                  <Button variant="ghost" size="icon"
                    onClick={handleReplace}
                    aria-label={t("findReplace.replaceOne", "Replace one")}
                    title={t("find.replace")}
                  >
                    <Replace size={14} aria-hidden="true" />
                  </Button>
                  <Button variant="ghost" size="icon"
                    onClick={handleReplaceAll}
                    aria-label={t("findReplace.replaceAll", "Replace all")}
                    title={t("find.replaceAll")}
                  >
                    <ReplaceAll size={14} aria-hidden="true" />
                  </Button>
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </motion.div>
      )}
    </AnimatePresence>
  );
}

function OptionButton({
  label,
  active,
  onClick,
  title,
  ariaLabel,
}: {
  label: string;
  active: boolean;
  onClick: () => void;
  title: string;
  ariaLabel?: string;
}) {
  return (
    <button
      onClick={onClick}
      title={title}
      aria-label={ariaLabel ?? title}
      aria-pressed={active}
      className={cn(
        "px-1.5 py-0.5 text-xs rounded-sm font-mono transition-colors",
        active
          ? "bg-primary/15 text-primary"
          : "text-muted-foreground hover:bg-foreground/10"
      )}
    >
      {label}
    </button>
  );
}

/** The first result from a position on, or -1. */
function indexFrom(results: FindResult[], pos: number): number {
  return results.findIndex((result) => result.from >= pos);
}

function scrollToResult(editor: Editor, result: FindResult) {
  // Set selection via dispatch (without stealing focus from the search field)
  const { tr } = editor.state;
  tr.setSelection(TextSelection.create(editor.state.doc, result.from, result.to));
  editor.view.dispatch(tr);

  // Scroll the match into view using DOM coordinates
  requestAnimationFrame(() => {
    try {
      const coords = editor.view.coordsAtPos(result.from);
      // Walk up the DOM to find the scrollable container (overflow-y: auto/scroll)
      let scrollContainer: HTMLElement | null = editor.view.dom.parentElement;
      while (scrollContainer) {
        const overflow = getComputedStyle(scrollContainer).overflowY;
        if (overflow === "auto" || overflow === "scroll") break;
        scrollContainer = scrollContainer.parentElement;
      }
      if (!scrollContainer) return;

      const containerRect = scrollContainer.getBoundingClientRect();
      const isAbove = coords.top < containerRect.top;
      const isBelow = coords.bottom > containerRect.bottom;

      if (isAbove || isBelow) {
        const scrollTarget = scrollContainer.scrollTop + (coords.top - containerRect.top) - containerRect.height / 3;
        scrollContainer.scrollTo({
          top: scrollTarget,
          behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth",
        });
      }
    } catch {
      // coordsAtPos can fail for positions at doc boundaries
    }
  });
}

const findHighlightKey = new PluginKey("find-highlight");

function applyHighlights(editor: Editor, results: FindResult[], currentIdx: number) {
  const decorations = results.map((r, i) =>
    Decoration.inline(r.from, r.to, {
      class: i === currentIdx ? "find-highlight find-highlight-current" : "find-highlight",
    })
  );
  const { tr } = editor.state;
  tr.setMeta(findHighlightKey, DecorationSet.create(editor.state.doc, decorations));
  editor.view.dispatch(tr);
}

function clearHighlights(editor: Editor) {
  const { tr } = editor.state;
  tr.setMeta(findHighlightKey, DecorationSet.empty);
  editor.view.dispatch(tr);
}
