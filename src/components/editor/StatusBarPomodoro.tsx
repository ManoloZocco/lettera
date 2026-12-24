import { useState, useEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { useTranslation } from "react-i18next";
import { Timer, Play, Pause, Square } from "lucide-react";
import { motion, AnimatePresence } from "@/lib/motion";
import { useAppStore } from "@/stores/app-store";
import { usePomodoroStore } from "@/stores/pomodoro-store";
import { anchorAbove } from "@/lib/anchor";
import { cn } from "@/lib/utils";
import { STATUS_ITEM } from "./status-chrome";
import { Button } from "@/components/ui/Button";

/** Matches the popover's old `w-56`. */
const POMODORO_POPOVER_WIDTH = 224;

function formatMmSs(totalSeconds: number): string {
  const s = Math.max(0, Math.floor(totalSeconds));
  const mm = Math.floor(s / 60);
  const ss = s % 60;
  return `${mm.toString().padStart(2, "0")}:${ss.toString().padStart(2, "0")}`;
}

/**
 * The Pomodoro button of the status bar and its panel. A component of its own
 * so the countdown, which ticks every second, re-renders only this.
 */
export function StatusBarPomodoro() {
  const { t } = useTranslation();
  const {
    phase: pomodoroPhase,
    paused: pomodoroPaused,
    timeLeftSec: pomodoroTimeLeftSec,
    start: pomodoroStart,
    pause: pomodoroPause,
    stop: pomodoroStop,
    workSessionsInCycle,
  } = usePomodoroStore();
  const pomodoroSessionsUntilLongBreak = useAppStore((s) => s.settings.pomodoroSessionsUntilLongBreak);
  const setPomodoroWorkDuration = useAppStore((s) => s.setPomodoroWorkDuration);
  const setPomodoroShortBreakDuration = useAppStore((s) => s.setPomodoroShortBreakDuration);
  const setPomodoroLongBreakDuration = useAppStore((s) => s.setPomodoroLongBreakDuration);
  const setPomodoroSessionsUntilLongBreak = useAppStore((s) => s.setPomodoroSessionsUntilLongBreak);
  const pomodoroWorkDuration = useAppStore((s) => s.settings.pomodoroWorkDuration);
  const pomodoroShortBreakDuration = useAppStore((s) => s.settings.pomodoroShortBreakDuration);
  const pomodoroLongBreakDuration = useAppStore((s) => s.settings.pomodoroLongBreakDuration);
  const [pomodoroPopoverOpen, setPomodoroPopoverOpen] = useState(false);
  const pomodoroPopoverRef = useRef<HTMLDivElement>(null);
  const pomodoroButtonRef = useRef<HTMLButtonElement>(null);
  const [pomodoroPosition, setPomodoroPosition] = useState<{ bottom: number; left: number } | null>(null);
  // The popover is portalled out of the status bar, which scrolls and would
  // clip it, and placed above the button in fixed coordinates.
  const placePomodoroPopover = () => {
    const rect = pomodoroButtonRef.current?.getBoundingClientRect();
    if (!rect) return;
    setPomodoroPosition(
      anchorAbove(rect, POMODORO_POPOVER_WIDTH, { width: window.innerWidth, height: window.innerHeight }, "left"),
    );
  };
  useEffect(() => {
    if (!pomodoroPopoverOpen) return;
    const onResize = () => {
      const rect = pomodoroButtonRef.current?.getBoundingClientRect();
      if (!rect) return;
      setPomodoroPosition(
        anchorAbove(rect, POMODORO_POPOVER_WIDTH, { width: window.innerWidth, height: window.innerHeight }, "left"),
      );
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [pomodoroPopoverOpen]);

  // Close pomodoro popover on outside click
  useEffect(() => {
    if (!pomodoroPopoverOpen) return;
    const handler = (e: MouseEvent) => {
      if (
        pomodoroPopoverRef.current?.contains(e.target as Node) ||
        pomodoroButtonRef.current?.contains(e.target as Node)
      ) return;
      setPomodoroPopoverOpen(false);
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [pomodoroPopoverOpen]);
  // Esc closes the popover and hands the focus back to its button.
  useEffect(() => {
    if (!pomodoroPopoverOpen) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setPomodoroPopoverOpen(false);
        pomodoroButtonRef.current?.focus();
      }
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  }, [pomodoroPopoverOpen]);

  return (
    <div className="relative">
      <button
        ref={pomodoroButtonRef}
        onClick={() => {
          if (!pomodoroPopoverOpen) placePomodoroPopover();
          setPomodoroPopoverOpen((v) => !v);
        }}
        aria-haspopup="dialog"
        aria-expanded={pomodoroPopoverOpen}
        className={cn(
          "flex items-center gap-1.5 transition-colors group",
          STATUS_ITEM,
          pomodoroPhase === "work" && !pomodoroPaused && "text-warning bg-warning/5 hover:bg-warning/10",
          pomodoroPhase === "work" && pomodoroPaused && "text-warning bg-warning/5 hover:bg-warning/10",
          (pomodoroPhase === "break" || pomodoroPhase === "longBreak") && "text-success bg-success/5 hover:bg-success/10",
          pomodoroPhase === "idle" && "text-muted-foreground hover:text-foreground hover:bg-foreground/5"
        )}
      >
        <Timer size={10} className={cn(pomodoroPhase !== "idle" && !pomodoroPaused && "animate-pulse")} aria-hidden="true" />
        <div className="flex items-center gap-1.5 tabular-nums">
          <span className="font-medium">
            {pomodoroPhase === "idle" ? t("status.pomodoro") : formatMmSs(pomodoroTimeLeftSec)}
          </span>
          {pomodoroPhase !== "idle" && (
            <span className="text-caption font-normal border-l border-current pl-1.5">
              {workSessionsInCycle + (pomodoroPhase === "work" ? 1 : 0)}/{pomodoroSessionsUntilLongBreak}
            </span>
          )}
        </div>
      </button>

      {/* Pomodoro popover */}
      {createPortal(
      <AnimatePresence>
        {pomodoroPopoverOpen && pomodoroPosition && (
          <motion.div
            ref={pomodoroPopoverRef}
            role="dialog"
            aria-label={t("pomodoro.title")}
            initial={{ opacity: 0, y: 4, scale: 0.97 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 4, scale: 0.97 }}
            transition={{ duration: 0.12 }}
            style={{ bottom: pomodoroPosition.bottom, left: pomodoroPosition.left, width: POMODORO_POPOVER_WIDTH }}
            className="fixed z-(--z-popover) rounded-lg border border-border bg-background shadow-lg p-3 text-caption text-muted-foreground"
          >
            {/* Timer display */}
            <div className={cn(
              "text-center text-2xl font-mono font-semibold mb-2 tabular-nums",
              pomodoroPhase === "work" && "text-warning",
              (pomodoroPhase === "break" || pomodoroPhase === "longBreak") && "text-success",
              pomodoroPhase === "idle" && "text-muted-foreground",
            )}>
              {pomodoroPhase === "idle"
                ? formatMmSs(pomodoroWorkDuration * 60)
                : formatMmSs(pomodoroTimeLeftSec)}
            </div>

            {/* Phase label */}
            <div role="status" className="text-center text-muted-foreground mb-3 text-caption">
              {pomodoroPhase === "idle" && t("pomodoro.ready")}
              {pomodoroPhase === "work" && !pomodoroPaused && t("pomodoro.session", { current: workSessionsInCycle + 1, total: pomodoroSessionsUntilLongBreak })}
              {pomodoroPhase === "work" && pomodoroPaused && t("pomodoro.paused")}
              {pomodoroPhase === "break" && t("pomodoro.shortBreak")}
              {pomodoroPhase === "longBreak" && t("pomodoro.longBreak")}
            </div>

            {/* Controls */}
            <div className="flex items-center justify-center gap-2 mb-3">
              {pomodoroPhase === "idle" ? (
                <button
                  onClick={pomodoroStart}
                  className="flex items-center gap-1 px-3 py-1.5 rounded-sm bg-warning text-warning-foreground hover:bg-warning/90 transition-colors text-caption font-medium"
                >
                  <Play size={10} aria-hidden="true" />
                  {t("pomodoro.start")}
                </button>
              ) : (
                <>
                  <button
                    onClick={pomodoroPause}
                    className="flex items-center gap-1 px-2.5 py-1.5 rounded-sm bg-foreground/8 hover:bg-foreground/15 transition-colors text-foreground"
                    aria-label={pomodoroPaused ? t("pomodoro.resume") : t("pomodoro.pause")}
                    title={pomodoroPaused ? t("pomodoro.resume") : t("pomodoro.pause")}
                  >
                    {pomodoroPaused ? <Play size={10} aria-hidden="true" /> : <Pause size={10} aria-hidden="true" />}
                  </button>
                  <button
                    onClick={pomodoroStop}
                    className="flex items-center gap-1 px-2.5 py-1.5 rounded-sm bg-foreground/8 hover:bg-foreground/15 transition-colors text-foreground"
                    aria-label={t("pomodoro.stop")}
                    title={t("pomodoro.stop")}
                  >
                    <Square size={10} aria-hidden="true" />
                  </button>
                </>
              )}
            </div>

            {/* Settings */}
            <div className="border-t border-border pt-2 space-y-1.5">
              <PomodoroSetting
                label={t("pomodoro.workMinutes")}
                value={pomodoroWorkDuration}
                min={1} max={120}
                onChange={setPomodoroWorkDuration}
              />
              <PomodoroSetting
                label={t("pomodoro.shortBreakMinutes")}
                value={pomodoroShortBreakDuration}
                min={1} max={30}
                onChange={setPomodoroShortBreakDuration}
              />
              <PomodoroSetting
                label={t("pomodoro.longBreakMinutes")}
                value={pomodoroLongBreakDuration}
                min={1} max={60}
                onChange={setPomodoroLongBreakDuration}
              />
              <PomodoroSetting
                label={t("pomodoro.sessionsPerCycle")}
                value={pomodoroSessionsUntilLongBreak}
                min={1} max={10}
                onChange={setPomodoroSessionsUntilLongBreak}
              />
            </div>
          </motion.div>
        )}
      </AnimatePresence>,
      document.body,
      )}
    </div>
  );
}

// Small stepper control used inside the pomodoro popover
function PomodoroSetting({
  label, value, min, max, onChange,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  onChange: (v: number) => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex items-center justify-between gap-2">
      <span className="text-muted-foreground flex-1">{label}</span>
      <div className="flex items-center gap-1">
        <Button variant="ghost" size="icon"
          onClick={() => onChange(Math.max(min, value - 1))}
          aria-label={t("pomodoro.decrease", { label })}
          className="text-base leading-none"
        ><span aria-hidden="true">−</span></Button>
        <span className="w-6 text-center tabular-nums text-foreground" aria-live="polite">{value}</span>
        <Button variant="ghost" size="icon"
          onClick={() => onChange(Math.min(max, value + 1))}
          aria-label={t("pomodoro.increase", { label })}
          className="text-base leading-none"
        ><span aria-hidden="true">+</span></Button>
      </div>
    </div>
  );
}
