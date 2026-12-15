import { useEffect, useState } from "react";
import { X, ExternalLink, Sparkles } from "lucide-react";
import { useTranslation } from "react-i18next";
import { useAppStore } from "@/stores/app-store";
import { RELEASE_NOTES, releaseNotesUpTo, type ReleaseTag } from "@/content/release-notes";
import { BUILD_DATE, CURRENT_VERSION } from "@/content/app-version";
import { Button } from "@/components/ui/Button";
import { openExternalUrl } from "@/lib/tauri";
import { RELEASES_URL } from "@/lib/repo-links";
import { Dialog, DialogClose, DialogTitle } from "@/components/ui/Dialog";


function tagToTone(tag: ReleaseTag): string {
  switch (tag) {
    // The tag is a word, so colour only has to separate "new" from the rest;
    // the tinted blue and green it used to have were under 4.5:1 on light themes.
    case "new":
      return "bg-primary text-primary-foreground border-primary";
    case "improved":
      return "bg-foreground/10 text-foreground border-border";
    case "fixed":
      return "bg-transparent text-foreground border-foreground/40";
  }
}

export function WhatsNewDialog() {
  const { t } = useTranslation();
  const open = useAppStore((s) => s.whatsNewOpen);
  const setOpen = useAppStore((s) => s.setWhatsNewOpen);
  const setLastSeenVersion = useAppStore((s) => s.setLastSeenVersion);

  // Prefer the runtime Tauri app version when we can resolve it; otherwise
  // fall back to the compile-time CURRENT_VERSION. It caps the list, so no
  // entry newer than the running build is shown, and is recorded as seen.
  const [resolvedVersion, setResolvedVersion] = useState<string>(CURRENT_VERSION);
  useEffect(() => {
    let cancelled = false;
    import("@tauri-apps/api/app")
      .then((mod) => mod.getVersion())
      .then((v) => {
        if (!cancelled && v) setResolvedVersion(v);
      })
      .catch(() => {
        /* non-Tauri / web dev — keep fallback */
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const notes = releaseNotesUpTo(RELEASE_NOTES, resolvedVersion);
  const latest = notes[0];
  // The header names the newest entry, not the running build: most releases
  // carry no entry, and "What's new in 0.2.82" over the 0.2.80 notes reads
  // as a mistake.
  const displayVersion = latest?.version ?? resolvedVersion;
  const headerDate = latest?.date ?? BUILD_DATE;

  const handleDismiss = () => {
    setLastSeenVersion(resolvedVersion);
    setOpen(false);
  };

  return (
    <Dialog
      open={open}
      onOpenChange={(next) => {
        if (!next) {
          // Persist "seen" whenever the dialog closes (Esc / overlay / X / Got it).
          setLastSeenVersion(resolvedVersion);
        }
        setOpen(next);
      }}
      className="flex max-h-[80vh] w-[92vw] max-w-[640px] flex-col rounded-2xl"
    >
      {/* Header */}
      <div
        className="flex items-start gap-3 px-6 pt-5 pb-4 shrink-0"
        style={{ borderBottom: "1px solid var(--border)" }}
      >
        <div className="shrink-0 mt-0.5 rounded-lg bg-primary/10 p-2 text-primary">
          <Sparkles size={18} aria-hidden />
        </div>
        <div className="flex-1 min-w-0">
          <DialogTitle className="text-base font-semibold">
            {t("whatsNew.title", "What's New in Lettera {{version}}", {
              version: displayVersion,
            })}
          </DialogTitle>
          {headerDate && (
            <p className="mt-0.5 text-caption text-muted-foreground">
              {new Date(headerDate).toLocaleDateString(undefined, {
                year: "numeric",
                month: "long",
                day: "numeric",
              })}
            </p>
          )}
        </div>
        <DialogClose
          className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md text-muted-foreground hover:bg-foreground/5 hover:text-foreground transition-colors"
          aria-label={t("common.close", "Close")}
        >
          <X aria-hidden="true" size={16} />
        </DialogClose>
      </div>

      {/* Body: grouped by version */}
      <div
        // Focusable so the list can be scrolled from the keyboard.
        tabIndex={0}
        role="region"
        aria-label={t("whatsNew.title", "What's New in Lettera {{version}}", { version: displayVersion })}
        className="flex-1 overflow-y-auto scrollbar-thin px-6 py-5 space-y-6 focus-visible:shadow-[inset_0_0_0_2px_var(--ring)]"
      >
        {notes.map((release) => (
          <section key={release.version}>
            <header className="flex items-baseline gap-2 mb-3">
              <h3 className="text-sm font-semibold text-foreground">
                v{release.version}
              </h3>
              <span className="text-caption text-muted-foreground">
                {new Date(release.date).toLocaleDateString(undefined, {
                  year: "numeric",
                  month: "short",
                  day: "numeric",
                })}
              </span>
            </header>
            <ul className="space-y-3">
              {release.highlights.map((h, idx) => (
                <li
                  key={`${release.version}-${idx}`}
                  className="flex items-start gap-3"
                >
                  {h.tag && (
                    <span
                      className={`shrink-0 mt-0.5 inline-flex items-center rounded-md border px-1.5 py-0.5 text-caption font-medium uppercase tracking-wider ${tagToTone(
                        h.tag,
                      )}`}
                    >
                      {t(`whatsNew.tag.${h.tag}`, h.tag)}
                    </span>
                  )}
                  <div className="min-w-0">
                    <p className="text-sm text-foreground">
                      {h.title}
                    </p>
                    <p className="mt-0.5 text-xs text-muted-foreground leading-relaxed">
                      {h.description}
                    </p>
                  </div>
                </li>
              ))}
            </ul>
          </section>
        ))}
      </div>

      {/* Footer */}
      <div
        className="flex items-center justify-between gap-3 px-6 py-3 shrink-0"
        style={{
          borderTop: "1px solid var(--border)",
          backgroundColor: "rgba(0,0,0,0.02)",
        }}
      >
        <a
          href={RELEASES_URL}
          onClick={(e) => {
            e.preventDefault();
            void openExternalUrl(RELEASES_URL).catch((err) => console.error("Failed to open URL:", err));
          }}
          className="inline-flex h-6 items-center gap-1.5 text-caption text-muted-foreground underline underline-offset-2 hover:text-foreground transition-colors"
        >
          {t("whatsNew.seeAll", "See all releases")}
          <ExternalLink aria-hidden="true" size={11} />
          <span className="sr-only">{t("common.opensInNewWindow")}</span>
        </a>
        <Button variant="primary" size="lg"
          onClick={handleDismiss}
          className="px-4 font-medium"
        >
          {t("whatsNew.gotIt", "Got it")}
        </Button>
      </div>
    </Dialog>
  );
}
