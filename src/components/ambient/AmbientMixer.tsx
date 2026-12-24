import { useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import * as DropdownMenu from "@radix-ui/react-dropdown-menu";
import {
  AudioWaveform,
  Bookmark,
  BookmarkPlus,
  ChevronDown,
  CloudLightning,
  CloudRain,
  Coffee,
  Download,
  Droplets,
  Flame,
  LoaderCircle,
  Pause,
  Play,
  TriangleAlert,
  Waves,
  type LucideIcon,
} from "lucide-react";
import { cn } from "@/lib/utils";
import { Button } from "@/components/ui/Button";
import { SegmentedControl } from "@/components/ui/SegmentedControl";
import { Slider } from "@/components/ui/Slider";
import {
  AMBIENT_CHANNELS,
  ambientDownloadSize,
  isRecordedAmbient,
  type AmbientChannelDef,
  type AmbientVariant,
  type ChannelId,
} from "@/lib/ambient-sounds";
import { MAX_SAVED_MIXES, findActiveMix } from "@/lib/ambient-mix";
import { useAmbientRuntime } from "@/lib/ambient-engine";
import { useAmbientDownloads } from "@/hooks/useAmbientDownloads";
import { useAppStore } from "@/stores/app-store";
import { SaveMixDialog } from "./SaveMixDialog";

const CHANNEL_ICONS: Record<ChannelId, LucideIcon> = {
  rain: CloudRain,
  storm: CloudLightning,
  fireplace: Flame,
  stream: Droplets,
  waves: Waves,
  cafe: Coffee,
  noise: AudioWaveform,
};

/**
 * The ambient sound mixer: play/pause and master volume, the saved mixes,
 * and one row per channel (switch, take, volume). The same component sits in
 * the status bar panel and in Settings; `context` only changes its layout.
 * It edits the mix in the store; the main window's engine plays it.
 */
export function AmbientMixer({ context }: { context: "panel" | "settings" }) {
  const { t, i18n } = useTranslation();
  const mix = useAppStore((s) => s.settings.ambientMix);
  const playing = useAppStore((s) => s.settings.ambientPlaying);
  const volume = useAppStore((s) => s.settings.ambientVolume);
  const savedMixes = useAppStore((s) => s.settings.ambientMixes);
  const setChannel = useAppStore((s) => s.setAmbientChannel);
  const setPlaying = useAppStore((s) => s.setAmbientPlaying);
  const setVolume = useAppStore((s) => s.setAmbientVolume);
  const applyMix = useAppStore((s) => s.applyAmbientMix);
  const status = useAmbientRuntime((s) => s.status);
  const downloads = useAmbientDownloads();
  const [saveOpen, setSaveOpen] = useState(false);
  const [announcement, setAnnouncement] = useState("");
  // What a failed download was for, so Retry repeats exactly that.
  const retries = useRef(new Map<AmbientVariant, () => void>());

  const megabytes = new Intl.NumberFormat(i18n?.language, { maximumFractionDigits: 1 });
  const anyOn = Object.values(mix).some((c) => c.on);
  const activeMix = findActiveMix(mix, savedMixes);
  const canSave = anyOn && savedMixes.length < MAX_SAVED_MIXES;

  /** Applies a change that needs `variant`, downloading it first if it must. */
  const withSound = (channel: AmbientChannelDef, variant: AmbientVariant, apply: () => void) => {
    const name = t(channel.labelKey);
    const needsDownload = isRecordedAmbient(variant) && !downloads.downloaded.has(variant);
    const run = () => {
      retries.current.delete(variant);
      if (needsDownload) setAnnouncement(t("ambient.downloadDone", { channel: name }));
      apply();
    };
    retries.current.set(variant, () => withSound(channel, variant, apply));
    if (needsDownload) setAnnouncement(t("ambient.downloadStarted", { channel: name }));
    downloads.ensure(variant, run);
  };

  const toggle = (channel: AmbientChannelDef) => {
    const state = mix[channel.id];
    if (state.on) {
      setChannel(channel.id, { on: false });
      return;
    }
    withSound(channel, state.variant, () => {
      setChannel(channel.id, { on: true });
      if (!useAppStore.getState().settings.ambientPlaying) setPlaying(true);
    });
  };

  const chooseVariant = (channel: AmbientChannelDef, variant: AmbientVariant) => {
    // Also the take it has: it forgets another one that did not come.
    if (variant === mix[channel.id].variant && variant === (downloads.wanted[channel.id] ?? variant)) return;
    withSound(channel, variant, () => setChannel(channel.id, { variant }));
  };

  const mixName = activeMix?.name ?? t("ambient.customMix");

  return (
    <div className={cn("space-y-4", context === "panel" ? "text-caption" : "text-xs")}>
      {/* Header: play/pause and master volume */}
      <div className="flex items-center gap-3">
        <Button
          variant={playing ? "primary" : "outline"}
          size="icon-lg"
          onClick={() => setPlaying(!playing)}
          aria-label={playing ? t("ambient.pause") : t("ambient.play")}
          aria-pressed={playing}
        >
          {playing ? <Pause size={16} aria-hidden="true" /> : <Play size={16} aria-hidden="true" />}
        </Button>
        <Slider
          label={t("ambient.masterVolume")}
          valueText={`${Math.round(volume * 100)}%`}
          value={volume}
          min={0}
          max={1}
          step={0.01}
          onChange={setVolume}
          className="flex-1"
        />
        <span aria-hidden="true" className="w-8 text-right tabular-nums text-muted-foreground">
          {Math.round(volume * 100)}%
        </span>
      </div>

      {/* Saved mixes */}
      <DropdownMenu.Root>
        <DropdownMenu.Trigger asChild>
          <button
            type="button"
            aria-label={t("ambient.mixMenu", { name: mixName })}
            className="flex w-full items-center gap-2 rounded-md border border-control bg-background px-2 py-1.5 text-left text-foreground transition-colors hover:border-primary focus:outline-none focus:border-primary focus:ring-1 focus:ring-ring"
          >
            <Bookmark size={13} aria-hidden="true" className="shrink-0 text-muted-foreground" />
            <span className="flex-1 truncate">{mixName}</span>
            <ChevronDown size={13} aria-hidden="true" className="shrink-0 text-muted-foreground" />
          </button>
        </DropdownMenu.Trigger>
        <DropdownMenu.Portal>
          <DropdownMenu.Content
            align="start"
            sideOffset={4}
            collisionPadding={8}
            className="z-(--z-popover) min-w-[var(--radix-dropdown-menu-trigger-width)] max-h-[min(18rem,var(--radix-dropdown-menu-content-available-height))] overflow-y-auto rounded-md border border-border bg-popover p-1 text-xs shadow-lg"
          >
            {savedMixes.length === 0 && (
              <div className="px-2 py-1.5 text-muted-foreground">{t("ambient.noSavedMixesInMenu")}</div>
            )}
            {savedMixes.map((m) => (
              <DropdownMenu.Item
                key={m.id}
                onSelect={() => applyMix(m.id)}
                className={cn(
                  "flex cursor-pointer items-center rounded-sm px-2 py-1.5 text-foreground outline-hidden data-[highlighted]:bg-foreground/10",
                  activeMix?.id === m.id && "font-medium text-primary",
                )}
              >
                <span className="truncate">{m.name}</span>
              </DropdownMenu.Item>
            ))}
            <DropdownMenu.Separator className="my-1 h-px bg-border" />
            <DropdownMenu.Item
              disabled={!canSave}
              onSelect={() => setSaveOpen(true)}
              className="flex cursor-pointer flex-col items-start gap-0.5 rounded-sm px-2 py-1.5 text-foreground outline-hidden data-[disabled]:cursor-not-allowed data-[highlighted]:bg-foreground/10"
            >
              <span className={cn("flex items-center gap-2", !canSave && "opacity-50")}>
                <BookmarkPlus size={13} aria-hidden="true" />
                {t("ambient.saveMix")}
              </span>
              {!canSave && (
                <span className="text-caption text-muted-foreground">
                  {anyOn ? t("ambient.limitReached") : t("ambient.nothingToSave")}
                </span>
              )}
            </DropdownMenu.Item>
          </DropdownMenu.Content>
        </DropdownMenu.Portal>
      </DropdownMenu.Root>

      {/* Channels */}
      <ul className={cn("space-y-3", context === "settings" && "grid gap-x-6 gap-y-4 space-y-0 sm:grid-cols-2")}>
        {AMBIENT_CHANNELS.map((channel) => {
          const state = mix[channel.id];
          const name = t(channel.labelKey);
          const Icon = CHANNEL_ICONS[channel.id];
          // Another take, while it is on its way or if it did not come: until
          // then the channel keeps the one it has.
          const wanted = downloads.wanted[channel.id];
          const pending =
            wanted !== undefined &&
            isRecordedAmbient(wanted) &&
            (downloads.progress[wanted] !== undefined || downloads.failed.has(wanted));
          const variant = pending ? wanted : state.variant;
          const fraction = isRecordedAmbient(variant) ? downloads.progress[variant] : undefined;
          const downloading = fraction !== undefined;
          const failed = isRecordedAmbient(variant) && downloads.failed.has(variant);
          const toDownload = isRecordedAmbient(variant) && !downloads.downloaded.has(variant) && !downloading;
          const sizeNote = isRecordedAmbient(variant)
            ? t("ambient.toDownload", { size: `${megabytes.format(ambientDownloadSize(variant) / 1e6)} MB` })
            : "";
          const runtime = state.on && playing ? status[channel.id] : undefined;

          return (
            <li key={channel.id} className="flex items-start gap-3">
              <button
                type="button"
                data-channel-name={name}
                onClick={() => toggle(channel)}
                aria-pressed={state.on}
                aria-busy={downloading || undefined}
                title={toDownload ? `${name}, ${sizeNote}` : name}
                className={cn(
                  "relative flex h-9 w-9 shrink-0 items-center justify-center rounded-lg border transition-colors",
                  state.on
                    ? "border-primary/40 bg-primary/10 text-primary"
                    : "border-border text-muted-foreground hover:border-muted-foreground hover:text-foreground",
                )}
              >
                <Icon size={17} aria-hidden="true" />
                <span className="sr-only">
                  {name}
                  {toDownload ? `, ${sizeNote}` : ""}
                </span>
                {toDownload && (
                  <Download
                    size={9}
                    aria-hidden="true"
                    className="absolute -right-1 -bottom-1 rounded-full bg-background p-px text-muted-foreground"
                  />
                )}
              </button>

              <div className="min-w-0 flex-1 space-y-1.5">
                <div className="flex items-center gap-1.5">
                  <span className={cn("font-medium", state.on ? "text-foreground" : "text-muted-foreground")}>
                    {name}
                  </span>
                  {runtime === "loading" && (
                    <LoaderCircle size={12} aria-label={t("ambient.loading")} className="animate-spin text-muted-foreground" />
                  )}
                  {runtime === "error" && (
                    <span data-channel-error={channel.id} className="inline-flex items-center gap-1 text-destructive">
                      <TriangleAlert size={12} aria-hidden="true" />
                      <span className={context === "panel" ? "sr-only" : undefined}>{t("ambient.error")}</span>
                    </span>
                  )}
                </div>

                <SegmentedControl
                  fill={context === "panel"}
                  label={t("ambient.channelVariant", { channel: name })}
                  value={variant}
                  onChange={(v) => chooseVariant(channel, v as AmbientVariant)}
                  options={channel.variants.map((v) => ({ value: v.id, label: t(v.labelKey) }))}
                />

                {downloading ? (
                  <div
                    role="progressbar"
                    aria-label={t("ambient.downloading", { channel: name })}
                    aria-valuemin={0}
                    aria-valuemax={100}
                    aria-valuenow={Math.round(fraction * 100)}
                    className="h-1.5 w-full overflow-hidden rounded-full bg-foreground/10"
                  >
                    <div className="h-full rounded-full bg-primary transition-[width]" style={{ width: `${fraction * 100}%` }} />
                  </div>
                ) : (
                  <Slider
                    label={t("ambient.channelVolume", { channel: name })}
                    valueText={`${Math.round(state.volume * 100)}%`}
                    value={state.volume}
                    min={0}
                    max={1}
                    step={0.01}
                    disabled={!state.on}
                    onChange={(v) => setChannel(channel.id, { volume: v })}
                  />
                )}

                {failed && (
                  <div className="flex items-center gap-2">
                    <span role="alert" className="text-destructive">
                      {t("ambient.downloadFailed")}
                    </span>
                    <Button variant="outline" size="sm" onClick={() => retries.current.get(variant)?.()}>
                      {t("ambient.retry")}
                    </Button>
                  </div>
                )}
              </div>
            </li>
          );
        })}
      </ul>

      <p className="text-caption text-muted-foreground">{t("ambient.note")}</p>
      <div role="status" className="sr-only">
        {announcement}
      </div>

      <SaveMixDialog open={saveOpen} onOpenChange={setSaveOpen} />
    </div>
  );
}
