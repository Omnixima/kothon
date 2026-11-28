import React from "react";
import { useTranslation } from "react-i18next";
import { ToggleSwitch } from "../ui/ToggleSwitch";
import { useSettings } from "../../hooks/useSettings";

interface BanglaLivePreviewProps {
  descriptionMode?: "inline" | "tooltip";
  grouped?: boolean;
}

/** Kothon: Bengali text in the recording overlay while speaking. */
export const BanglaLivePreview: React.FC<BanglaLivePreviewProps> = React.memo(
  ({ descriptionMode = "tooltip", grouped = false }) => {
    const { t } = useTranslation();
    const { getSetting, updateSetting, isUpdating } = useSettings();
    const enabled = getSetting("bangla_live_preview") ?? true;

    return (
      <ToggleSwitch
        checked={enabled}
        onChange={(next) => updateSetting("bangla_live_preview", next)}
        isUpdating={isUpdating("bangla_live_preview")}
        label={t("settings.advanced.banglaLivePreview.title")}
        description={t("settings.advanced.banglaLivePreview.description")}
        descriptionMode={descriptionMode}
        grouped={grouped}
      />
    );
  },
);
