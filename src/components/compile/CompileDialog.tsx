import { useState, useEffect, useCallback, useMemo } from "react";
import { useTranslation } from "react-i18next";
import { X, GripHorizontal } from "lucide-react";
import { useAppStore } from "@/stores/app-store";
import { DEFAULT_COMPILE_CONFIG } from "@/lib/binder";
import type { CompileConfig } from "@/lib/binder";
import {
  flattenBinderTree,
  loadCompileDocuments,
  buildCompiledHtml,
  buildCompiledHtmlPage,
  compilePrintLayout,
  buildCompiledMarkdown,
  chaptersForOneFile,
  compileSelection,
  preparePdfDocuments,
} from "@/lib/compile";
import type { CompileDocument } from "@/lib/compile";
import { getFolderPath, joinPath, nameInFolder } from "@/lib/path-utils";
import { printHtml } from "@/lib/print";
import { embedLocalImages, writingLanguage } from "@/lib/standalone-html";
import { Dialog, DialogClose, DialogTitle } from "@/components/ui/Dialog";
import { CompileDocumentList } from "./CompileDocumentList";
import { CompilePreview } from "./CompilePreview";
import { CompileSettings } from "./CompileSettings";
import { ExportButton } from "./ExportButton";
import type { ExportFormat } from "./ExportButton";

export function CompileDialog() {
  const { t } = useTranslation();
  const open = useAppStore((s) => s.compileDialogOpen);
  const setOpen = useAppStore((s) => s.setCompileDialogOpen);
  const activeProjectDir = useAppStore((s) => s.activeProjectDir);
  const projectManifest = useAppStore((s) => s.projectManifest);

  // Local state
  const [allDocs, setAllDocs] = useState<CompileDocument[]>([]);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [docOrder, setDocOrder] = useState<string[]>([]);
  const [config, setConfig] = useState<CompileConfig>(DEFAULT_COMPILE_CONFIG);
  const [loading, setLoading] = useState(false);
  const [pdfPath, setPdfPath] = useState<string>("");
  const [compiling, setCompiling] = useState<boolean>(false);
  /** Whether Chrome, which prints the manuscript PDF, is installed; null until known. */
  const [pdfEngine, setPdfEngine] = useState<boolean | null>(null);

  useEffect(() => {
    if (!open || pdfEngine !== null) return;
    import("@/lib/tauri").then(({ pdfEngineAvailable }) => pdfEngineAvailable()).then(setPdfEngine, () => {});
  }, [open, pdfEngine]);

  // Load documents when dialog opens
  useEffect(() => {
    if (!open || !activeProjectDir || !projectManifest) return;

    // Initialize config from manifest or defaults
    setConfig(projectManifest.compileConfig ?? DEFAULT_COMPILE_CONFIG);

    setLoading(true);

    // Pick up text files created after the project was set up. When new
    // files are found the store manifest is refreshed, which re-runs this
    // effect once with the updated tree (and then stabilizes).
    import("@/lib/binder").then(({ syncManifestWithFolder }) =>
      syncManifestWithFolder(activeProjectDir, projectManifest).then(({ manifest, changed }) => {
        if (changed) void useAppStore.getState().openProject(activeProjectDir, manifest);
      }),
    ).catch(() => {});

    const items = flattenBinderTree(projectManifest.tree);

    loadCompileDocuments(activeProjectDir, items).then((docs) => {
      setAllDocs(docs);
      const { order, selected } = compileSelection(docs, projectManifest.compileConfig ?? {});
      setSelectedIds(selected);
      setDocOrder(order);
      setLoading(false);
    });
  }, [open, activeProjectDir, projectManifest]);

  // Ordered and filtered documents for display
  const orderedDocs = useMemo(() => {
    if (docOrder.length === 0) return allDocs;
    const map = new Map(allDocs.map((d) => [d.id, d]));
    const ordered: CompileDocument[] = [];
    for (const id of docOrder) {
      const doc = map.get(id);
      if (doc) ordered.push(doc);
    }
    // Add any docs not in the order (new files)
    for (const doc of allDocs) {
      if (!docOrder.includes(doc.id)) ordered.push(doc);
    }
    return ordered;
  }, [allDocs, docOrder]);

  // Filtered docs for preview (only selected, non-missing)
  const previewDocs = useMemo(
    () => orderedDocs.filter((d) => selectedIds.has(d.id)),
    [orderedDocs, selectedIds],
  );

  // The chapters as the PDF needs them (formulas, diagrams, images): they
  // depend on the documents only, not on the page settings.
  const pdfDocs = useMemo(
    () => (open && previewDocs.length > 0 ? preparePdfDocuments(previewDocs, activeProjectDir) : null),
    [open, previewDocs, activeProjectDir],
  );

  // Trigger PDF compile on config / previewDocs change with 750ms debounce
  useEffect(() => {
    if (!pdfDocs) {
      setPdfPath("");
      return;
    }

    setCompiling(true);

    const timer = setTimeout(async () => {
      try {
        const { compileProjectToPdf } = await import("@/lib/tauri");
        const path = await compileProjectToPdf(await pdfDocs, config);
        setPdfPath(path);
      } catch (err) {
        console.error("PDF preview compilation failed:", err);
      } finally {
        setCompiling(false);
      }
    }, 750);

    return () => clearTimeout(timer);
  }, [pdfDocs, config]);

  // Close dialog + save config, in the project and in its file
  const handleClose = useCallback(async () => {
    setOpen(false);
    if (!activeProjectDir || !projectManifest) return;
    const manifest = {
      ...projectManifest,
      compileConfig: { ...config, selectedDocIds: Array.from(selectedIds), docOrder } satisfies CompileConfig,
    };
    useAppStore.setState({ projectManifest: manifest });
    try {
      const { saveProjectManifest } = await import("@/lib/binder");
      await saveProjectManifest(activeProjectDir, manifest);
    } catch (err) {
      console.error("Failed to save compile config:", err);
    }
  }, [activeProjectDir, projectManifest, config, selectedIds, docOrder, setOpen]);

  // Toggle single doc
  const handleToggle = useCallback((id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }, []);

  // Toggle all
  const handleToggleAll = useCallback(() => {
    setSelectedIds((prev) => {
      const allSelected = allDocs.length > 0 && allDocs.every((d) => prev.has(d.id));
      if (allSelected) {
        return new Set();
      }
      return new Set(allDocs.map((d) => d.id));
    });
  }, [allDocs]);

  // Reorder
  const handleReorder = useCallback((fromIndex: number, toIndex: number) => {
    setDocOrder((prev) => {
      const next = [...prev];
      const [moved] = next.splice(fromIndex, 1);
      if (!moved) return prev;
      next.splice(toIndex, 0, moved);
      return next;
    });

    setAllDocs((prev) => {
      const next = [...prev];
      const [moved] = next.splice(fromIndex, 1);
      if (!moved) return prev;
      next.splice(toIndex, 0, moved);
      return next;
    });
  }, []);

  // Export handler
  const handleExport = useCallback(
    async (format: ExportFormat) => {
      if (previewDocs.length === 0) return;

      const title = projectManifest?.title ?? "Manuscript";

      try {
        const { writeFile, writeBinaryFile, pickSavePath, pdfEngineAvailable, compileProjectToPdf, copyFile } =
          await import("@/lib/tauri");

        switch (format) {
          case "pdf": {
            // With Chrome the PDF is the one in the preview, page numbers
            // included; without it, the system print dialog saves the PDF.
            if (!(pdfEngine ?? (await pdfEngineAvailable()))) {
              await printHtml(buildCompiledHtml(previewDocs, config, activeProjectDir), compilePrintLayout(config), { title });
              break;
            }
            const path = await pickSavePath({
              filters: [{ name: "PDF", extensions: ["pdf"] }],
              defaultPath: `${title}.pdf`,
            });
            if (!path) break;
            const pdf = pdfPath && !compiling ? pdfPath : await compileProjectToPdf((await pdfDocs) ?? { documents: [], stylesheet: "" }, config);
            await copyFile(pdf, path);
            break;
          }

          case "docx":
          case "odt": {
            const { exportCompiledDocument } = await import("@/lib/compile-export");
            const { settings } = useAppStore.getState();
            const buffer = await exportCompiledDocument(format, previewDocs, config, title, {
              projectDir: activeProjectDir,
              style: settings.exportDocxStyle,
              language: settings.spellcheckLanguage,
            });
            const path = await pickSavePath({
              filters:
                format === "odt"
                  ? [{ name: "OpenDocument Text", extensions: ["odt"] }]
                  : [{ name: "Word Document", extensions: ["docx"] }],
              defaultPath: `${title}.${format}`,
            });
            if (path) await writeBinaryFile(path, buffer);
            break;
          }

          case "html": {
            const html = buildCompiledHtmlPage(
              await embedLocalImages(buildCompiledHtml(previewDocs, config, activeProjectDir)),
              title,
              config,
              writingLanguage(),
            );
            const path = await pickSavePath({
              filters: [{ name: "HTML", extensions: ["html"] }],
              defaultPath: `${title}.html`,
            });
            if (path) await writeFile(path, html);
            break;
          }

          case "markdown": {
            const md = buildCompiledMarkdown(chaptersForOneFile(previewDocs), config);
            const path = await pickSavePath({
              filters: [{ name: "Markdown", extensions: ["md"] }],
              // In the project it would be one more chapter the next time.
              defaultPath: joinPath(getFolderPath(activeProjectDir ?? ""), `${nameInFolder(title)}.md`),
            });
            if (path) await writeFile(path, md);
            break;
          }
        }
      } catch (err) {
        console.error("Export failed:", err);
        const { toast } = await import("sonner");
        toast.error(t("export.failed"), { description: err instanceof Error ? err.message : String(err) });
      }
    },
    [previewDocs, config, projectManifest, activeProjectDir, pdfEngine, pdfPath, compiling, pdfDocs, t],
  );

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) void handleClose();
      }}
      className="flex h-[85vh] max-h-[min(800px,90vh)] w-[95vw] max-w-[1200px] flex-col bg-background/95 backdrop-blur-xl"
    >
      {/* Header */}
      <div
        className="flex items-center justify-between px-4 py-2 shrink-0"
        style={{
          borderBottom: "1px solid var(--border)",
          backgroundColor: "rgba(0,0,0,0.02)",
        }}
      >
        <div className="flex items-center gap-3 flex-1">
          <GripHorizontal aria-hidden="true" size={14} className="text-muted-foreground" />
          <DialogTitle className="text-xs uppercase tracking-wider select-none">
            {t("compile.title", "Compila Progetto")}
            {projectManifest?.title ? ` — ${projectManifest.title}` : ""}
          </DialogTitle>
        </div>
        <DialogClose
          className="p-1 rounded-md hover:bg-foreground/5 transition-colors text-muted-foreground hover:text-foreground"
          aria-label={t("common.close", "Close")}
        >
          <X aria-hidden="true" size={16} />
        </DialogClose>
      </div>

      {/* Body: three columns */}
      {loading ? (
        <div
          role="status"
          className="flex-1 flex items-center justify-center text-muted-foreground text-xs"
        >
          {t("common.loading", "Loading...")}
        </div>
      ) : (
        <div className="flex flex-1 min-h-0">
          {/* Left: Document list */}
          <div className="w-[280px] shrink-0" style={{ borderRight: "1px solid var(--border)" }}>
            <CompileDocumentList
              documents={orderedDocs}
              selectedIds={selectedIds}
              onToggle={handleToggle}
              onToggleAll={handleToggleAll}
              onReorder={handleReorder}
            />
          </div>

          {/* Center: Preview */}
          <div className="flex-1 min-w-0">
            <CompilePreview
              documents={previewDocs}
              config={config}
              pdfPath={pdfPath}
              compiling={compiling}
            />
          </div>

          {/* Right: Settings */}
          <div className="w-[280px] shrink-0" style={{ borderLeft: "1px solid var(--border)" }}>
            <CompileSettings config={config} onChange={setConfig} />
          </div>
        </div>
      )}

      {/* Footer: Export button */}
      <div
        className="flex items-center justify-end px-4 py-2 shrink-0"
        style={{
          borderTop: "1px solid var(--border)",
          backgroundColor: "rgba(0,0,0,0.02)",
        }}
      >
        <ExportButton disabled={previewDocs.length === 0} onExport={handleExport} />
      </div>
    </Dialog>
  );
}
