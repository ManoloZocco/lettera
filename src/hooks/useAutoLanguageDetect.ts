import { useEffect, useRef } from "react";
import type { Editor } from "@tiptap/react";
import { useAppStore } from "@/stores/app-store";
import { detectWritingLanguage, documentSample, isManualLanguageOverrideActive } from "@/lib/language-detect";

const DEBOUNCE_MS = 2000;

async function runDetection(editor: Editor) {
  if (isManualLanguageOverrideActive()) return;

  const detected = await detectWritingLanguage(documentSample(editor.state.doc));
  if (!detected || editor.isDestroyed || isManualLanguageOverrideActive()) return;

  const current = useAppStore.getState().settings.spellcheckLanguage;
  // Off is a choice too: a spell checker turned off does not come back by itself.
  if (current !== "disabled" && detected !== current) {
    useAppStore.getState().setSpellcheckLanguage(detected);
  }
}

/**
 * Automatically detects the writing language from the editor content and
 * keeps spellcheckLanguage in sync. Detection is debounced and suppressed
 * for 30 minutes after the user manually picks a language from the status bar.
 */
export function useAutoLanguageDetect(editor: Editor | null) {
  const timerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    if (!editor) return;

    // Initial pass: detect language when a document is opened
    const initialTimer = setTimeout(() => runDetection(editor), 800);

    const schedule = () => {
      if (timerRef.current) clearTimeout(timerRef.current);
      timerRef.current = setTimeout(() => runDetection(editor), DEBOUNCE_MS);
    };

    editor.on("update", schedule);
    return () => {
      clearTimeout(initialTimer);
      editor.off("update", schedule);
      if (timerRef.current) clearTimeout(timerRef.current);
    };
  }, [editor]);
}
