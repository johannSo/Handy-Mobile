import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ChevronRight, Keyboard, Laptop } from "lucide-react";
import { reconnect, unpair, type Snapshot } from "../lib/link";
import { keyboardAvailable, setupStatus } from "../lib/setup";

/** Re-renders when the app comes back from Android's settings. */
const useVisibleTick = () => {
  const [, setTick] = useState(0);
  useEffect(() => {
    const onChange = () => {
      if (document.visibilityState === "visible") setTick((n) => n + 1);
    };
    document.addEventListener("visibilitychange", onChange);
    return () => document.removeEventListener("visibilitychange", onChange);
  }, []);
};

interface MainScreenProps {
  snapshot: Snapshot;
  onPairAgain: () => void;
  onKeyboardSetup: () => void;
}

export const MainScreen: React.FC<MainScreenProps> = ({
  snapshot,
  onPairAgain,
  onKeyboardSetup,
}) => {
  const { t } = useTranslation();
  const [confirming, setConfirming] = useState(false);
  useVisibleTick();

  const name = snapshot.desktop_name || t("link.yourComputer");
  const connected = snapshot.link === "connected";
  const status = setupStatus();

  const linkBanner =
    snapshot.link === "offline" ? (
      <div className="rounded-2xl bg-error-wash px-4 py-3">
        <p className="text-sm font-medium text-error">{t("link.offline")}</p>
        <p className="mt-1 text-sm text-ink-2">
          {t("link.offlineHint", { name })}
        </p>
        <button
          type="button"
          onClick={() => void reconnect()}
          className="mt-2 rounded-full border border-line-strong px-4 py-1.5 text-sm font-medium active:bg-wash"
        >
          {t("link.retry")}
        </button>
      </div>
    ) : snapshot.link === "rejected" || snapshot.link === "incompatible" ? (
      <div className="rounded-2xl bg-error-wash px-4 py-3">
        <p className="text-sm text-ink-2">
          {t(`link.${snapshot.link}`, { name })}
        </p>
        {snapshot.link === "rejected" && (
          <button
            type="button"
            onClick={onPairAgain}
            className="mt-2 rounded-full border border-line-strong px-4 py-1.5 text-sm font-medium active:bg-wash"
          >
            {t("link.pairAgain")}
          </button>
        )}
      </div>
    ) : null;

  return (
    <div className="safe-top safe-bottom flex h-full flex-col">
      <header className="flex h-14 shrink-0 items-center px-4">
        <h1 className="text-lg font-semibold">{t("settings.title")}</h1>
      </header>

      <main className="min-h-0 flex-1 space-y-3 overflow-y-auto px-4 py-3">
        {linkBanner}

        <div className="flex items-center gap-3 rounded-2xl border border-line px-4 py-3">
          <Laptop className="h-6 w-6 shrink-0 text-ink-2" />
          <div className="min-w-0 flex-1">
            <p className="text-xs text-ink-3">{t("settings.computer")}</p>
            <p className="truncate text-base font-medium">{name}</p>
            {snapshot.desktop_version && (
              <p className="text-xs text-ink-3">
                {t("settings.version", { version: snapshot.desktop_version })}
              </p>
            )}
          </div>
          <span className="flex shrink-0 items-center gap-1.5 text-xs text-ink-3">
            <span
              className={`h-2.5 w-2.5 rounded-full ${
                connected
                  ? "bg-moss"
                  : snapshot.link === "connecting"
                    ? "bg-warning"
                    : "bg-error"
              }`}
            />
            {connected
              ? t("link.connected")
              : snapshot.link === "connecting"
                ? t("link.connecting")
                : snapshot.link === "rejected"
                  ? t("link.notPaired")
                  : snapshot.link === "incompatible"
                    ? t("link.updateNeeded")
                    : t("link.offline")}
          </span>
        </div>

        {keyboardAvailable() && (
          <button
            type="button"
            onClick={onKeyboardSetup}
            className="flex w-full items-center gap-3 rounded-2xl border border-line px-4 py-3 text-start active:bg-wash"
          >
            <Keyboard className="h-6 w-6 shrink-0 text-ink-2" />
            <div className="min-w-0 flex-1">
              <p className="text-base font-medium">
                {t("keyboard.settingsRow")}
              </p>
              <p className="text-xs text-ink-3">
                {t(
                  status?.bubbleEnabled
                    ? "keyboard.settingsBubbleOn"
                    : "keyboard.settingsBubbleOff",
                )}
                {" · "}
                {t(
                  status?.keyboardEnabled
                    ? "keyboard.settingsKeyboardOn"
                    : "keyboard.settingsKeyboardOff",
                )}
              </p>
            </div>
            <ChevronRight className="h-5 w-5 shrink-0 text-ink-3" />
          </button>
        )}

        <div className="pt-2">
          {confirming ? (
            <div className="space-y-3">
              <p className="text-sm text-ink-2">
                {t("settings.unpairConfirm", { name })}
              </p>
              <p className="text-xs text-ink-3">
                {t("settings.unpairNote", { name })}
              </p>
              <div className="flex gap-3">
                <button
                  type="button"
                  onClick={() => setConfirming(false)}
                  className="flex-1 rounded-2xl border border-line-strong px-4 py-3 text-base font-medium active:bg-wash"
                >
                  {t("settings.cancel")}
                </button>
                <button
                  type="button"
                  onClick={() => void unpair()}
                  className="flex-1 rounded-2xl bg-error px-4 py-3 text-base font-semibold text-background active:opacity-80"
                >
                  {t("settings.confirm")}
                </button>
              </div>
            </div>
          ) : (
            <button
              type="button"
              onClick={() => setConfirming(true)}
              className="w-full rounded-2xl border border-line-strong px-4 py-3 text-base font-medium text-error active:bg-error-wash"
            >
              {t("settings.unpair")}
            </button>
          )}
        </div>
      </main>
    </div>
  );
};
