import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";

interface BengaliSpellingProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

export const BengaliSpelling: React.FC<BengaliSpellingProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();
    const enabled = getSetting("bengali_standard_spelling") ?? true;

    return (
      <ToggleSwitch
        checked={enabled}
        onChange={(nextEnabled) =>
          updateSetting("bengali_standard_spelling", nextEnabled)
        }
        isUpdating={isUpdating("bengali_standard_spelling")}
        label={t("settings.advanced.bengaliSpelling.title")}
        description={t("settings.advanced.bengaliSpelling.description")}
        descriptionMode={descriptionMode}
        grouped={grouped}
      />
    );
  },
);
