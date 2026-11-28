import React from "react";
import { useTranslation } from "react-i18next";
import { formatModelSize } from "@/lib/utils/format";
import {
  usePunctuationModel,
  type PunctuationLanguage,
} from "@/hooks/usePunctuationModel";
import { ProgressRing } from "../shared/ProgressRing";

/**
 * Kothon: one quiet line under a punctuation toggle: not downloaded (with a
 * download link), downloading with a ring, ready, or failed (with retry).
 */
export const PunctuationStatus: React.FC<{ language: PunctuationLanguage }> = ({
  language,
}) => {
  const { t } = useTranslation();
  const model = usePunctuationModel(language);
  if (model.installed === null) return null;

  const action = (label: string) => (
    <button
      type="button"
      onClick={() => void model.download()}
      className="text-logo-primary hover:underline"
    >
      {label}
    </button>
  );

  let content: React.ReactNode;
  if (model.downloading) {
    content = (
      <span role="status" className="flex items-center gap-1.5 tabular-nums">
        <ProgressRing size={12} value={model.percent / 100} />
        {t("settings.advanced.punctuationModel.downloading", {
          percent: model.percent,
        })}
      </span>
    );
  } else if (model.installed) {
    content = t("settings.advanced.punctuationModel.ready");
  } else if (model.failed) {
    content = (
      <>
        {t("settings.advanced.punctuationModel.failed")} ·{" "}
        {action(t("settings.advanced.punctuationModel.retry"))}
      </>
    );
  } else {
    content = (
      <>
        {t("settings.advanced.punctuationModel.notDownloaded", {
          size: formatModelSize(model.sizeMb),
        })}{" "}
        · {action(t("settings.advanced.punctuationModel.download"))}
      </>
    );
  }

  return <div className="mt-0.5 text-xs text-ink-3">{content}</div>;
};
