import React, { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Laptop, Plus, Unlink } from "lucide-react";
import {
  checkComputers,
  selectComputer,
  unpair,
  type Computer,
  type LinkState,
  type Snapshot,
} from "../lib/link";
import { Sheet } from "./Sheet";

/** The chosen computer's state, in a word or two. */
const LINK_STATUS: Record<LinkState, string | null> = {
  unpaired: null,
  connecting: "link.connecting",
  connected: "link.connected",
  offline: "computers.unreachable",
  rejected: "link.notPaired",
  incompatible: "link.updateNeeded",
};

interface ComputersSheetProps {
  snapshot: Snapshot;
  onClose: () => void;
  onAdd: () => void;
}

/** The paired computers: which one to dictate to, pairing and unpairing. */
export const ComputersSheet: React.FC<ComputersSheetProps> = ({
  snapshot,
  onClose,
  onAdd,
}) => {
  const { t } = useTranslation();
  const [unpairing, setUnpairing] = useState<Computer | null>(null);
  // The ones not in use, by id. Missing until they were looked for.
  const [reachable, setReachable] = useState<Record<string, boolean>>({});

  useEffect(() => {
    let cancelled = false;
    checkComputers()
      .then((found) => {
        if (!cancelled) setReachable(found);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [snapshot.selected]);

  const nameOf = (computer: Computer) =>
    computer.name || t("link.yourComputer");

  const statusOf = (computer: Computer): string | null => {
    if (computer.id === snapshot.selected) {
      const status = LINK_STATUS[snapshot.link];
      return status && t(status);
    }
    const found = reachable[computer.id];
    if (found === undefined) return null;
    return t(found ? "computers.reachable" : "computers.unreachable");
  };

  if (unpairing) {
    const name = nameOf(unpairing);
    return (
      <Sheet title={t("settings.unpair")} onClose={onClose}>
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
              onClick={() => setUnpairing(null)}
              className="flex-1 rounded-2xl border border-line-strong px-4 py-3 text-base font-medium active:bg-wash"
            >
              {t("settings.cancel")}
            </button>
            <button
              type="button"
              onClick={() => {
                void unpair(unpairing.id);
                setUnpairing(null);
              }}
              className="flex-1 rounded-2xl bg-error px-4 py-3 text-base font-semibold text-background active:opacity-80"
            >
              {t("settings.confirm")}
            </button>
          </div>
        </div>
      </Sheet>
    );
  }

  return (
    <Sheet title={t("computers.title")} onClose={onClose}>
      <p className="text-sm text-ink-2">{t("computers.hint")}</p>

      <div
        role="radiogroup"
        aria-label={t("computers.title")}
        className="mt-4 space-y-2"
      >
        {snapshot.computers.map((computer) => {
          const selected = computer.id === snapshot.selected;
          const status = statusOf(computer);
          return (
            <div
              key={computer.id}
              className={`flex items-center rounded-2xl border ${
                selected ? "border-background-ui" : "border-line"
              }`}
            >
              <button
                type="button"
                role="radio"
                aria-checked={selected}
                onClick={() => {
                  void selectComputer(computer.id);
                  onClose();
                }}
                className="flex min-w-0 flex-1 items-center gap-3 rounded-2xl px-4 py-3 text-start active:bg-wash"
              >
                <Laptop
                  className={`h-6 w-6 shrink-0 ${
                    selected ? "text-background-ui" : "text-ink-2"
                  }`}
                />
                <span className="min-w-0">
                  <span className="block truncate text-base font-medium">
                    {nameOf(computer)}
                  </span>
                  <span className="block min-h-4 text-xs text-ink-3">
                    {status}
                    {selected &&
                      snapshot.desktop_version &&
                      ` · ${t("settings.version", {
                        version: snapshot.desktop_version,
                      })}`}
                  </span>
                </span>
              </button>
              <button
                type="button"
                onClick={() => setUnpairing(computer)}
                aria-label={`${t("settings.unpair")}: ${nameOf(computer)}`}
                className="me-2 rounded-full p-3 text-ink-3 active:bg-error-wash"
              >
                <Unlink className="h-5 w-5" />
              </button>
            </div>
          );
        })}
      </div>

      <button
        type="button"
        onClick={onAdd}
        className="mt-3 flex w-full items-center justify-center gap-2 rounded-2xl border border-line-strong px-4 py-3 text-base font-medium active:bg-wash"
      >
        <Plus className="h-5 w-5" />
        {t("computers.add")}
      </button>
    </Sheet>
  );
};
