import React from "react";
import { useTranslation } from "react-i18next";
import { X } from "lucide-react";

/** A panel over the bottom of the screen. Tapping beside it closes it. */
export const Sheet: React.FC<{
  title: string;
  onClose: () => void;
  children: React.ReactNode;
}> = ({ title, onClose, children }) => {
  const { t } = useTranslation();
  return (
    <div
      className="fixed inset-0 z-20 flex items-end bg-black/50"
      onClick={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className="safe-bottom flex max-h-[85%] w-full flex-col rounded-t-3xl bg-background"
      >
        <div className="flex shrink-0 items-center justify-between px-6 pt-4">
          <h2 className="text-lg font-semibold">{title}</h2>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("settings.close")}
            className="-me-2 rounded-full p-2 text-ink-2 active:bg-wash"
          >
            <X className="h-5 w-5" />
          </button>
        </div>
        <div className="min-h-0 overflow-y-auto px-6 pb-5 pt-4">{children}</div>
      </div>
    </div>
  );
};
