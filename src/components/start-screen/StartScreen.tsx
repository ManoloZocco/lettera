import { useEffect, useMemo, useState, useRef } from "react";
import { useTranslation } from "react-i18next";
import { motion } from "@/lib/motion";
import { useAppStore } from "@/stores/app-store";
import { isDarkThemeId } from "@/lib/themes";
import {
  FilePlus,
  FolderOpen,
  FileText,
  Clock,
  LayoutTemplate,
  Download,
  Search,
  FolderOpen as FolderIcon,
  Loader2,
  Pin,
  ArrowRight,
  X,
} from "lucide-react";
import { TemplateSelector } from "@/components/editor/TemplateSelector";
import { markdownToHtml } from "@/lib/markdown";
import { getExtension, getFileName } from "@/lib/path-utils";
import { cn } from "@/lib/utils";
import { openSettingsWindow, prewarmSettingsWindow } from "@/lib/settings-window";
import { getDesktopPlatform } from "@/lib/platform";
import { toAriaKeyShortcuts } from "@/lib/keybindings";
import { markWriteReadyAfterPaint } from "@/lib/write-ready";

/* ── Morphing title animation system ──────────────────────────── */
/*
 * Instead of swapping DOM nodes, each letter is always a <span>.
 * We generate a CSSProperties object per letter and let
 * CSS `transition: all 500ms` handle the smooth morphing.
 * Superscript/subscript are simulated with translateY.
 * Colors are theme-aware: different palettes for dark/light mode.
 */

// Text colors: must be visible against the theme background
const LIGHT_TEXT_COLORS = [
  "#D94560", "#C9379D", "#7B3FBF", "#2E7DB5", "#1A8F6E",
  "#B87514", "#C04E2F", "#8854CC", "#3B7A57", "#A0522D",
  "#6C5EB5", "#D0694E", "#2980B9", "#8E44AD", "#D4812A",
];
const DARK_TEXT_COLORS = [
  "#FF8FA3", "#FFB3D9", "#C4A0FF", "#7EC8E3", "#7EE8B8",
  "#FFD580", "#FFA07A", "#B89AFF", "#87CEAB", "#FFB199",
  "#A899E6", "#FF9E7A", "#64B5F6", "#CE93D8", "#FFCC80",
];

// Highlight (background) colors: text on top must remain readable
const LIGHT_HIGHLIGHT_COLORS = [
  "#FFE0E5", "#FFE8D0", "#FFFFF0", "#D4FFE0", "#D0EEFF",
  "#F0D8F5", "#FFE8D8", "#DDE0F5", "#CCF0E2", "#FFF0D0",
];
const DARK_HIGHLIGHT_COLORS = [
  "#5C2030", "#5C3A1E", "#3A3A10", "#1E4D30", "#1E3A50",
  "#3D2850", "#4D2820", "#2A2D50", "#244D3A", "#504020",
];

function isDarkMode(): boolean {
  return isDarkThemeId(document.documentElement.getAttribute("data-theme"));
}

function getTextColor(): string {
  const palette = isDarkMode() ? DARK_TEXT_COLORS : LIGHT_TEXT_COLORS;
  return randomPick(palette);
}

function getHighlightColor(): string {
  const palette = isDarkMode() ? DARK_HIGHLIGHT_COLORS : LIGHT_HIGHLIGHT_COLORS;
  return randomPick(palette);
}

const TITLE = "Lettera";
const LETTERS = TITLE.split("");

const TRANSITION_CSS = "color 500ms ease, background-color 500ms ease, transform 500ms ease, font-size 500ms ease, font-weight 500ms ease, opacity 500ms ease, letter-spacing 500ms ease, text-decoration-color 500ms ease, padding 500ms ease";

function randomPick<T>(arr: T[]): T {
  return arr[Math.floor(Math.random() * arr.length)]!;
}

function randomInt(min: number, max: number) {
  return Math.floor(Math.random() * (max - min + 1)) + min;
}

/** Base / neutral style for a letter */
function neutralStyle(): React.CSSProperties {
  return {
    display: "inline-block",
    color: "inherit",
    backgroundColor: "transparent",
    transform: "translateY(0) rotate(0deg)",
    fontSize: "100%",
    fontWeight: "normal",
    fontStyle: "normal",
    opacity: 1,
    letterSpacing: "0px",
    padding: "0",
    borderRadius: "0",
    textDecoration: "none",
    textDecorationColor: "transparent",
    transition: TRANSITION_CSS,
  };
}

type LetterStyles = React.CSSProperties[];

/** Generate a complete set of target styles for all letters */
function generateTargetStyles(): LetterStyles {
  const scope = Math.random() < 0.35 ? "whole" : "letters";

  if (scope === "whole") {
    const wholeEffects = [
      "highlight", "underline", "strikethrough", "bold", "italic",
      "color", "letterSpacing", "neutral",
    ];
    const effect = randomPick(wholeEffects);

    // Start with neutral styles for all letters
    const styles = LETTERS.map(() => ({ ...neutralStyle() }));

    // Apply the whole-word effect to each letter
    for (const s of styles) {
      switch (effect) {
        case "highlight":
          s.backgroundColor = getHighlightColor();
          s.borderRadius = "4px";
          s.padding = "0 2px";
          break;
        case "underline":
          s.textDecoration = "underline";
          s.textDecorationColor = getTextColor();
          break;
        case "strikethrough":
          s.textDecoration = "line-through";
          s.textDecorationColor = getTextColor();
          break;
        case "bold":
          s.fontWeight = "bold";
          break;
        case "italic":
          s.fontStyle = "italic";
          break;
        case "color":
          s.color = getTextColor();
          break;
        case "letterSpacing":
          s.letterSpacing = `${randomInt(3, 8)}px`;
          break;
        case "neutral":
          // All letters stay neutral — a calm moment
          break;
      }
    }
    return styles;
  }

  // Per-letter mode: each letter independently gets random treatment
  const numAffected = randomInt(1, LETTERS.length);
  const indices = new Set<number>();
  while (indices.size < numAffected) {
    indices.add(randomInt(0, LETTERS.length - 1));
  }

  return LETTERS.map((_letter, i) => {
    const s = { ...neutralStyle() };

    if (!indices.has(i)) return s;

    const letterEffects = [
      "color", "bold", "italic", "superscript", "subscript",
      "highlight", "bigger", "smaller", "opacity", "rotate", "underline",
    ];
    const effect = randomPick(letterEffects);

    switch (effect) {
      case "color":
        s.color = getTextColor();
        break;
      case "bold":
        s.fontWeight = "bold";
        break;
      case "italic":
        s.fontStyle = "italic";
        break;
      case "superscript":
        s.transform = `translateY(-12px) rotate(0deg)`;
        s.fontSize = "75%";
        if (Math.random() > 0.5) s.color = getTextColor();
        break;
      case "subscript":
        s.transform = `translateY(12px) rotate(0deg)`;
        s.fontSize = "75%";
        if (Math.random() > 0.5) s.color = getTextColor();
        break;
      case "highlight":
        s.backgroundColor = getHighlightColor();
        s.borderRadius = "3px";
        s.padding = "0 2px";
        break;
      case "bigger":
        s.fontSize = `${randomInt(110, 140)}%`;
        break;
      case "smaller":
        s.fontSize = `${randomInt(60, 85)}%`;
        break;
      case "opacity":
        s.opacity = Math.random() * 0.4 + 0.3;
        break;
      case "rotate":
        s.transform = `translateY(0) rotate(${randomInt(-15, 15)}deg)`;
        if (Math.random() > 0.5) s.color = getTextColor();
        break;
      case "underline":
        s.textDecoration = "underline";
        s.textDecorationColor = getTextColor();
        break;
    }

    return s;
  });
}

/* ── Time-ago formatter ───────────────────────────────────────── */

function formatTimeAgo(isoDate: string, t: (key: string, opts?: Record<string, unknown>) => string): string {
  const now = Date.now();
  const then = new Date(isoDate).getTime();
  const diffMs = now - then;
  const diffMin = Math.floor(diffMs / 60_000);
  const diffHrs = Math.floor(diffMs / 3_600_000);
  const diffDays = Math.floor(diffMs / 86_400_000);

  if (diffMin < 1) return t("start.timeAgo.now");
  if (diffMin < 60) return t("start.timeAgo.minutesAgo", { count: diffMin });
  if (diffHrs < 24) return t("start.timeAgo.hoursAgo", { count: diffHrs });
  if (diffDays === 1) return t("start.timeAgo.yesterday");
  if (diffDays < 7) return t("start.timeAgo.daysAgo", { count: diffDays });
  const weeks = Math.floor(diffDays / 7);
  if (weeks === 1) return t("start.timeAgo.weeksAgo", { count: weeks });
  return t("start.timeAgo.weeksAgoPlural", { count: weeks });
}

/* ── StartScreen component ────────────────────────────────────── */

export function StartScreen() {
  const { t } = useTranslation();
  const recentFiles = useAppStore((s) => s.settings.recentFiles);
  const pinnedFiles = useAppStore((s) => s.settings.pinnedFiles);
  const openFile = useAppStore((s) => s.openFile);
  const newFile = useAppStore((s) => s.newFile);
  const setCurrentFolder = useAppStore((s) => s.setCurrentFolder);
  const setFileTree = useAppStore((s) => s.setFileTree);
  const setSidebarOpen = useAppStore((s) => s.setSidebarOpen);
  const vaultFolder = useAppStore((s) => s.settings.vaultFolder);
  const setVaultFolder = useAppStore((s) => s.setVaultFolder);
  const syncPromptDismissed = useAppStore((s) => s.settings.syncPromptDismissed);
  const setSyncPromptDismissed = useAppStore((s) => s.setSyncPromptDismissed);
  const importState = useAppStore((s) => s.importState);
  const setShortcutsOpen = useAppStore((s) => s.setShortcutsOpen);

  const [templateOpen, setTemplateOpen] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");

  const [isMac, setIsMac] = useState(false);
  useEffect(() => {
    void getDesktopPlatform().then((platform) => setIsMac(platform === "macos"));
  }, []);

  // The start screen is a first view too: what waits for the editor may start.
  useEffect(() => markWriteReadyAfterPaint(), []);

  const modKey = isMac ? "⌘" : "Ctrl+";
  const shiftKey = isMac ? "⇧" : "Shift+";

  const continueFile = recentFiles[0];

  // Morphing title — style objects update, CSS transitions handle the rest
  // The title plays for five seconds and then settles on the plain word: moving
  // content that starts by itself has to stop (WCAG 2.2.2), and with reduced
  // motion requested it never starts.
  const reducedMotion =
    typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const [letterStyles, setLetterStyles] = useState<LetterStyles>(() =>
    reducedMotion ? LETTERS.map(() => neutralStyle()) : generateTargetStyles(),
  );

  useEffect(() => {
    if (reducedMotion) return;
    const interval = setInterval(() => {
      setLetterStyles(generateTargetStyles());
    }, 2500); // Longer interval to let the 500ms morph play out
    const stop = setTimeout(() => {
      clearInterval(interval);
      setLetterStyles(LETTERS.map(() => neutralStyle()));
    }, 5000);
    return () => {
      clearInterval(interval);
      clearTimeout(stop);
    };
  }, [reducedMotion]);

  // Detect project names for recent files (async, non-blocking)
  const [projectNames, setProjectNames] = useState<Record<string, string>>({});
  const detectedFolders = useRef<Set<string>>(new Set());

  useEffect(() => {
    let cancelled = false;
    const detect = async () => {
      // Only check folders we haven't already checked
      const foldersToCheck = new Set<string>();
      for (const f of recentFiles) {
        if (!detectedFolders.current.has(f.folderPath)) {
          foldersToCheck.add(f.folderPath);
        }
      }
      if (foldersToCheck.size === 0) return;

      try {
        const { findProjectRoot } = await import("@/lib/binder");
        const results: Record<string, string> = {};
        for (const folder of foldersToCheck) {
          if (cancelled) return;
          try {
            const project = await findProjectRoot(folder);
            if (project) {
              // Map this folder → project folder name
              results[folder] = getFileName(project.dir);
            }
          } catch {
            // Detection failed for this folder — skip
          }
          detectedFolders.current.add(folder);
        }
        if (!cancelled && Object.keys(results).length > 0) {
          setProjectNames((prev) => ({ ...prev, ...results }));
        }
      } catch {
        // Binder module not available — skip
      }
    };
    detect();
    return () => { cancelled = true; };
  }, [recentFiles]);

  const filteredFiles = useMemo(() => {
    if (!searchQuery.trim()) return recentFiles;
    const q = searchQuery.toLowerCase();
    return recentFiles.filter(
      (f) =>
        f.name.toLowerCase().includes(q) ||
        f.folderPath.toLowerCase().includes(q),
    );
  }, [recentFiles, searchQuery]);

  const handleImportFile = async () => {
    try {
      const { handleOpenOrImportFlow } = await import("@/lib/import");
      await handleOpenOrImportFlow(t);
    } catch {
      // Dev mode fallback
    }
  };

  const handleOpenFolder = async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const { readDirectory } = await import("@/lib/tauri");
      const selected = await open({ directory: true });
      if (selected) {
        setCurrentFolder(selected as string);
        const tree = await readDirectory(selected as string);
        setFileTree(tree);
        setSidebarOpen(true);
        // Auto-detect Binder project
        try {
          const { loadProjectManifest } = await import("@/lib/binder");
          const manifest = await loadProjectManifest(selected as string);
          if (manifest) {
            useAppStore.getState().openProject(selected as string, manifest);
          }
        } catch {
          // Not a Binder project — that's fine
        }
      }
    } catch {
      // Dev mode fallback
    }
  };

  const handleTemplateSelect = (markdown: string) => {
    newFile();
    if (markdown) {
      const html = markdownToHtml(markdown);
      useAppStore.getState().setFileContent(html);
    }
  };

  const handlePickVault = async () => {
    try {
      const { open } = await import("@tauri-apps/plugin-dialog");
      const selected = await open({ directory: true, multiple: false });
      if (selected) setVaultFolder(selected as string);
    } catch (err) {
      console.error("Vault folder picker failed:", err);
    }
  };

  const actions = [
    {
      icon: FilePlus,
      label: t("start.newDocument"),
      desc: t("start.newDocumentDesc"),
      onClick: newFile,
      shortcut: `${modKey}N`,
    },
    {
      icon: importState === "importing" ? Loader2 : Download,
      label: importState === "importing" ? t("start.importing") : t("start.import"),
      desc: t("start.importDesc"),
      onClick: handleImportFile,
      disabled: importState === "importing",
      spin: importState === "importing",
      shortcut: `${modKey}O`,
    },
    {
      icon: FolderOpen,
      label: t("start.openFolder"),
      desc: t("start.openFolderDesc"),
      onClick: handleOpenFolder,
      shortcut: `${modKey}${shiftKey}O`,
    },
    {
      icon: LayoutTemplate,
      label: t("start.fromTemplate"),
      desc: t("start.fromTemplateDesc"),
      onClick: () => setTemplateOpen(true),
      shortcut: null,
    },
  ];

  return (
    <div className="size-full flex flex-col">
      {/* Main scrollable content */}
      <div className="flex-1 overflow-y-auto">
        <div className="max-w-2xl mx-auto px-6 pt-16 pb-12">
          {/* Header — centered, Literata font, morphing title */}
          <motion.div
            initial={{ opacity: 0, y: 10 }}
            animate={{ opacity: 1, y: 0 }}
            transition={{ delay: 0.05, type: "spring", stiffness: 300, damping: 30 }}
            className="mb-12"
          >
            <h1
              aria-label={TITLE}
              className="mb-1 text-center text-foreground"
              style={{ fontSize: "48px", fontFamily: "Literata, Georgia, serif", lineHeight: "1.2", height: "58px", overflow: "visible" }}
            >
              {LETTERS.map((letter, i) => (
                <span key={i} aria-hidden="true" style={letterStyles[i]}>
                  {letter}
                </span>
              ))}
            </h1>
            <p className="text-muted-foreground text-center mt-3">
              {t("start.subtitle")}
            </p>
          </motion.div>

          {/* Continue where you left off — only if a recent file exists */}
          {continueFile && (
            <motion.button
              initial={{ opacity: 0, y: 10 }}
              animate={{ opacity: 1, y: 0 }}
              transition={{ delay: 0.08, type: "spring", stiffness: 300, damping: 30 }}
              onClick={() => openFile(continueFile.path)}
              className="group w-full mb-6 flex items-center gap-4 p-5 rounded-xl border border-border/70 hover:border-border hover:bg-foreground/[0.03] transition-all text-left cursor-pointer"
            >
              <div className="flex items-center justify-center size-10 rounded-lg bg-foreground/[0.04] shrink-0">
                <Clock size={18} strokeWidth={1.5} className="text-muted-foreground group-hover:text-foreground transition-colors" aria-hidden="true" />
              </div>
              <div className="flex-1 min-w-0">
                <span className="text-caption uppercase tracking-wider text-muted-foreground block">
                  {t("start.continueWhereLeftOff")}
                </span>
                <span className="text-sm font-medium text-foreground truncate block mt-0.5">
                  {continueFile.name.replace(/\.[^.]+$/, "")}
                </span>
              </div>
              <span className="text-xs text-muted-foreground shrink-0 whitespace-nowrap">
                {formatTimeAgo(continueFile.lastOpened, t)}
              </span>
              <ArrowRight size={16} className="text-muted-foreground group-hover:text-foreground group-hover:translate-x-0.5 transition-all shrink-0" aria-hidden="true" />
            </motion.button>
          )}

          {/* Action cards — responsive grid */}
          <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-4 mb-12">
            {actions.map((action, i) => (
              <motion.button
                key={action.label}
                initial={{ opacity: 0, y: 10 }}
                animate={{ opacity: 1, y: 0 }}
                transition={{
                  delay: 0.1 + i * 0.05,
                  type: "spring",
                  stiffness: 300,
                  damping: 30,
                }}
                onClick={action.onClick}
                aria-keyshortcuts={action.shortcut ? toAriaKeyShortcuts(action.shortcut) : undefined}
                disabled={action.disabled}
                className={cn(
                  "relative flex flex-col items-start gap-6 p-5 rounded-xl border border-border/70 transition-all text-left group",
                  action.disabled ? "opacity-50 cursor-not-allowed" : "hover:border-border hover:bg-foreground/[0.03] cursor-pointer"
                )}
              >
                <action.icon
                  aria-hidden="true"
                  size={20}
                  strokeWidth={1.5}
                  className={cn(
                    "text-muted-foreground transition-colors",
                    !action.disabled && "group-hover:text-foreground",
                    action.spin && "animate-spin"
                  )}
                />
                <div>
                  <span className="text-sm font-medium text-foreground block">
                    {action.label}
                  </span>
                  <span className="text-xs text-muted-foreground mt-0.5 leading-snug block">
                    {action.desc}
                  </span>
                </div>
                {action.shortcut && (
                  <kbd
                    aria-hidden="true"
                    className="absolute top-5 right-3 inline-flex items-center gap-0.5 whitespace-nowrap text-[12px] sm:text-[13px] font-semibold font-mono tracking-[0.08em] text-muted-foreground bg-foreground/[0.05] border border-border/40 rounded-md px-2.5 py-1 leading-none transition-all group-hover:opacity-100 group-hover:bg-foreground/[0.08]"
                  >
                    {action.shortcut}
                  </kbd>
                )}
              </motion.button>
            ))}
          </div>

          {/* Pinned files — chips row, only if any pinned */}
          {pinnedFiles.length > 0 && (
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              transition={{ delay: 0.25 }}
              className="mb-10"
            >
              <h2 className="flex items-center gap-2 text-muted-foreground mb-3">
                <Pin size={14} aria-hidden="true" />
                <span className="text-sm">{t("start.pinned")}</span>
              </h2>
              <div className="flex flex-wrap gap-2">
                {pinnedFiles.map((path) => {
                  const name = getFileName(path).replace(/\.[^.]+$/, "");
                  return (
                    <button
                      key={path}
                      onClick={() => openFile(path)}
                      title={path}
                      className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-full border border-border/50 bg-foreground/[0.02] hover:bg-foreground/[0.05] hover:border-border text-xs text-foreground transition-colors cursor-pointer max-w-[220px]"
                    >
                      <Pin size={12} className="text-muted-foreground shrink-0" aria-hidden="true" />
                      <span className="truncate">{name}</span>
                    </button>
                  );
                })}
              </div>
            </motion.div>
          )}

          {/* Recent files */}
          {recentFiles.length > 0 && (
            <motion.div
              initial={{ opacity: 0 }}
              animate={{ opacity: 1 }}
              transition={{ delay: 0.3 }}
            >
              {/* Recent header + search */}
              <div className="flex items-center justify-between mb-6">
                <h2 className="flex items-center gap-2 text-muted-foreground">
                  <Clock size={16} aria-hidden="true" />
                  <span className="text-sm">{t("start.recent")}</span>
                </h2>
                <div role="search" className="relative">
                  <Search
                    size={16}
                    className="absolute left-3 top-1/2 -translate-y-1/2 text-muted-foreground" aria-hidden="true" />
                  <input
                    type="text"
                    value={searchQuery}
                    onChange={(e) => setSearchQuery(e.target.value)}
                    placeholder={t("start.searchPlaceholder")}
                    aria-label={t("start.searchLabel")}
                    className="pl-9 pr-4 py-2 rounded-lg bg-foreground/[0.03] border border-control text-sm w-48 focus:outline-none focus:border-primary/30 placeholder:text-muted-foreground transition-all"
                  />
                </div>
              </div>

              <p role="status" className="sr-only">
                {searchQuery.trim()
                  ? filteredFiles.length === 0
                    ? t("start.noResults")
                    : t("start.resultsCount", { count: filteredFiles.length })
                  : ""}
              </p>

              {/* File list — divide-y style */}
              <ul className="flex flex-col divide-y divide-border/40">
                {filteredFiles.map((file) => {
                  const ext = getExtension(file.path).toUpperCase();
                  return (
                    <li key={file.path}>
                    <button
                      onClick={() => openFile(file.path)}
                      className="flex items-center gap-4 py-4 px-2 hover:bg-foreground/[0.03] rounded-lg cursor-pointer transition-colors -mx-2 text-left w-[calc(100%+16px)]"
                    >
                      <FileText
                        size={20}
                        className="text-muted-foreground shrink-0" aria-hidden="true" />
                      <div className="flex-1 min-w-0">
                        <p className="text-sm font-medium text-foreground truncate">
                          {projectNames[file.folderPath] && (
                            <span className="text-caption text-muted-foreground font-medium mr-1.5 tracking-wide uppercase">
                              {projectNames[file.folderPath]} ›
                            </span>
                          )}
                          {file.name.replace(/\.[^.]+$/, "")}
                        </p>
                        <p className="text-xs text-muted-foreground truncate mt-0.5">
                          {file.folderPath}
                        </p>
                      </div>
                      <div className="flex items-center gap-3 shrink-0">
                        {ext && (
                          <span className="text-caption text-muted-foreground bg-muted/60 px-1.5 py-0.5 rounded-sm uppercase tracking-wider">
                            .{ext}
                          </span>
                        )}
                        <span className="text-xs text-muted-foreground w-16 text-right whitespace-nowrap">
                          {formatTimeAgo(file.lastOpened, t)}
                        </span>
                      </div>
                    </button>
                    </li>
                  );
                })}
                {filteredFiles.length === 0 && searchQuery && (
                  <li className="text-xs text-muted-foreground text-center py-4" aria-hidden="true">
                    {t("start.noResults")}
                  </li>
                )}
              </ul>
            </motion.div>
          )}
        </div>
      </div>

      <TemplateSelector
        visible={templateOpen}
        onClose={() => setTemplateOpen(false)}
        onSelect={handleTemplateSelect}
      />

      {/* Footer bar — sync prompt (if needed) + Settings/Shortcuts links */}
      <motion.div
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        transition={{ delay: 0.5 }}
        className="flex items-center justify-between gap-4 py-5 px-5 text-xs text-muted-foreground border-t border-border/30"
      >
        <div className="flex-1">
          {!vaultFolder && !syncPromptDismissed && (
            <span className="inline-flex items-center gap-1 group">
              <button
                onClick={handlePickVault}
                className="inline-flex items-center gap-2 hover:text-foreground transition-colors cursor-pointer"
              >
                <FolderIcon size={14} aria-hidden="true" />
                <span>{t("start.vaultPrompt")}</span>
              </button>
              <button
                onClick={() => setSyncPromptDismissed(true)}
                aria-label={t("start.vaultPromptDismiss", "Don't ask again")}
                title={t("start.vaultPromptDismiss", "Don't ask again")}
                className="p-1.5 rounded-sm opacity-0 group-hover:opacity-100 focus-visible:opacity-100 hover:text-muted-foreground hover:bg-foreground/5 transition-all cursor-pointer"
              >
                <X size={12} aria-hidden="true" />
              </button>
            </span>
          )}
        </div>
        <div className="flex items-center gap-4 shrink-0">
          <button
            onClick={() => void openSettingsWindow()}
            onPointerEnter={prewarmSettingsWindow}
            onFocus={prewarmSettingsWindow}
            className="text-sm hover:text-foreground transition-colors cursor-pointer"
          >
            {t("start.settings")}
          </button>
          <button
            onClick={() => setShortcutsOpen(true)}
            className="text-sm hover:text-foreground transition-colors cursor-pointer"
          >
            {t("start.shortcuts")}
          </button>
        </div>
      </motion.div>
    </div>
  );
}
