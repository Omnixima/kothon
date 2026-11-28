import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { useModelStore } from "@/stores/modelStore";
import { getTranslatedModelName } from "@/lib/utils/modelTranslation";
import { Dropdown } from "../ui/Dropdown";
import { SettingContainer } from "../ui/SettingContainer";
import { SettingsGroup } from "../ui/SettingsGroup";
import { ProgressRing } from "../shared/ProgressRing";
import { ShortcutInput } from "./ShortcutInput";
import { useSettings } from "../../hooks/useSettings";
import { usePunctuationModel } from "../../hooks/usePunctuationModel";
import { BYTES_PER_MB } from "@/lib/utils/format";

/** Most accurate English model in the catalog (3.99% WER), and quick. */
export const RECOMMENDED_ENGLISH_MODEL = "parakeet-unified-en-0.6b";

const OFF = "off";

/**
 * Kothon: a second shortcut that always dictates in English, while the main
 * shortcut stays Bengali. Choosing a model turns it on; the model is loaded
 * only while the English shortcut is in use.
 */
export const EnglishDictation: React.FC = () => {
  const { t } = useTranslation();
  const { getSetting, updateSetting, isUpdating } = useSettings();
  const models = useModelStore((s) => s.models);
  const downloadModel = useModelStore((s) => s.downloadModel);
  const progress = useModelStore((s) => s.downloadProgress);
  const downloading = useModelStore((s) => s.downloadingModels);
  const [pending, setPending] = useState<string | null>(null);
  const [punctPhase, setPunctPhase] = useState(false);
  const selected = getSetting("english_dictation_model") ?? null;
  // Kothon: the English punctuation model comes along in the same download.
  const punct = usePunctuationModel("en");
  const withPunct =
    (getSetting("english_punctuation_enabled") ?? true) &&
    punct.installed === false;

  const english = models.filter(
    (m) =>
      !m.id.startsWith("kothon-bn-") &&
      m.supported_languages.some((l) => l.split("-")[0] === "en"),
  );
  const downloaded = english.filter((m) => m.is_downloaded);
  const recommended = english.find((m) => m.id === RECOMMENDED_ENGLISH_MODEL);

  const options = [
    { value: OFF, label: t("settings.englishDictation.off") },
    ...downloaded.map((m) => ({
      value: m.id,
      label: getTranslatedModelName(m, t),
    })),
  ];
  if (recommended && !recommended.is_downloaded) {
    options.push({
      value: recommended.id,
      label: t("settings.englishDictation.download", {
        model: getTranslatedModelName(recommended, t),
        size: Math.round(recommended.size_mb + (withPunct ? punct.sizeMb : 0)),
      }),
    });
  }

  const onSelect = async (value: string) => {
    if (value === OFF) {
      updateSetting("english_dictation_model", null);
      return;
    }
    const model = english.find((m) => m.id === value);
    if (model && !model.is_downloaded) {
      const fetchPunct = withPunct;
      setPending(value);
      const ok = await downloadModel(value);
      if (ok && fetchPunct) {
        // A failed punctuation download shows its own notice; dictation
        // works without it.
        setPunctPhase(true);
        await punct.download();
        setPunctPhase(false);
      }
      setPending(null);
      if (!ok) return;
    } else if (withPunct && !punct.downloading) {
      void punct.download();
    }
    updateSetting("english_dictation_model", value);
  };

  const busy =
    pending ?? Object.keys(downloading).find((id) => id === selected);
  // One ring for both: the model's bytes, then the punctuation model's.
  const busyModel = english.find((m) => m.id === busy);
  const modelBytes = (busyModel?.size_mb ?? 0) * BYTES_PER_MB;
  const punctBytes =
    pending && (withPunct || punctPhase) ? punct.sizeMb * BYTES_PER_MB : 0;
  const doneBytes = punctPhase
    ? modelBytes + punct.downloadedBytes
    : busy
      ? (progress[busy]?.downloaded ?? 0)
      : 0;
  const percent = !busy
    ? 0
    : modelBytes + punctBytes > 0
      ? Math.min(100, Math.round((doneBytes / (modelBytes + punctBytes)) * 100))
      : Math.round(progress[busy]?.percentage ?? 0);

  return (
    <SettingsGroup title={t("settings.englishDictation.title")}>
      <SettingContainer
        title={t("settings.englishDictation.model.title")}
        description={t("settings.englishDictation.model.description")}
        descriptionMode="inline"
        grouped
      >
        {busy ? (
          <span
            role="status"
            aria-label={t("modelSelector.downloading", { percentage: percent })}
            className="flex items-center gap-1.5 text-xs tabular-nums whitespace-nowrap text-ink-3"
          >
            <ProgressRing size={14} value={percent / 100} />
            {percent}%
          </span>
        ) : (
          <Dropdown
            options={options}
            selectedValue={selected ?? OFF}
            onSelect={(v) => void onSelect(v)}
            disabled={isUpdating("english_dictation_model")}
          />
        )}
      </SettingContainer>
      {selected && (
        <ShortcutInput
          shortcutId="transcribe_english"
          descriptionMode="tooltip"
          grouped
        />
      )}
    </SettingsGroup>
  );
};
