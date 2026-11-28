import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";
import { PunctuationStatus } from "./PunctuationStatus";

interface EnglishPunctuationProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

export const EnglishPunctuation: React.FC<EnglishPunctuationProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();
    const enabled = getSetting("english_punctuation_enabled") ?? true;

    return (
      <ToggleSwitch
        checked={enabled}
        onChange={(nextEnabled) =>
          updateSetting("english_punctuation_enabled", nextEnabled)
        }
        isUpdating={isUpdating("english_punctuation_enabled")}
        label={t("settings.advanced.englishPunctuation.title")}
        description={t("settings.advanced.englishPunctuation.description")}
        descriptionMode={descriptionMode}
        grouped={grouped}
        status={enabled ? <PunctuationStatus language="en" /> : undefined}
      />
    );
  },
);
