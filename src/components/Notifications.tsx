import { useEffect, useRef, useSyncExternalStore } from "react";
import { useTranslation } from "react-i18next";
import { Toaster } from "sonner";
import { isDarkThemeId } from "@/lib/themes";

function onThemeChange(changed: () => void) {
  const observer = new MutationObserver(changed);
  observer.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  return () => observer.disconnect();
}

const isDark = () => isDarkThemeId(document.documentElement.getAttribute("data-theme"));

/** The messages at the bottom of a window, in the colours of the theme that is on. */
export function Notifications() {
  const { t } = useTranslation();
  const dark = useSyncExternalStore(onThemeChange, isDark);
  const ref = useRef<HTMLDivElement>(null);
  const close = t("common.close");

  // This version of Sonner has no option for the name of its close button, which is in English.
  useEffect(() => {
    const root = ref.current;
    if (!root) return;
    const name = () =>
      root.querySelectorAll("[data-close-button]").forEach((button) => button.setAttribute("aria-label", close));
    name();
    const observer = new MutationObserver(name);
    observer.observe(root, { childList: true, subtree: true });
    return () => observer.disconnect();
  }, [close]);

  return (
    <div ref={ref} className="contents">
      <Toaster
        theme={dark ? "dark" : "light"}
        position="bottom-center"
        richColors
        closeButton
        containerAriaLabel={t("toast.regionLabel")}
      />
    </div>
  );
}
