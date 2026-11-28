import React, { useState } from "react";
import { useTranslation } from "react-i18next";
import { RefreshCw } from "lucide-react";
import { Tooltip } from "@/components/ui/Tooltip";
import { useModelStore } from "@/stores/modelStore";
import {
  ModelTable,
  useModelFilters,
  type TableSection,
} from "@/components/shared/modelTable/ModelTable";
import RetiredModelsNotice from "./RetiredModelsNotice";
import { ModelRow } from "./ModelRow";
import { Legend } from "./Legend";
import { useModelEntries } from "./modelEntries";

/** Kothon's own Bengali models; every other model folds under "Other models". */
const isKothon = (e: { id: string }) => e.id.startsWith("kothon-");
/** A Bengali model: Kothon's own, or a Bengali-only file found on disk.
 * Multilingual models that merely list Bengali (Whisper) are not. */
const isBengali = (e: { id: string; kind?: string; languages?: string[] }) =>
  isKothon(e) ||
  (e.kind === "custom" &&
    !!e.languages?.length &&
    e.languages.every((l) => l.split("-")[0] === "bn"));

/** An English-only model (multilingual picks like Qwen3-ASR wait behind the button). */
const isEnglishOnly = (e: { languages?: string[] }) =>
  !!e.languages?.length && e.languages.every((l) => l.split("-")[0] === "en");

/** Look for model files added outside Kothon: quiet, beside its section's name. */
const Rescan: React.FC = () => {
  const { t } = useTranslation();
  const rescanning = useModelStore((s) => s.isRescanning);
  return (
    <Tooltip text={t("settings.models.rescan.tooltip")}>
      <button
        type="button"
        onClick={() => useModelStore.getState().rescanLocalModels()}
        disabled={rescanning}
        aria-label={t("settings.models.rescan.tooltip")}
        className="ms-[6px] grid size-[22px] cursor-pointer place-items-center rounded-full text-ink-3 hover:bg-wash hover:text-text disabled:cursor-default focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
      >
        <RefreshCw
          className={`size-[12px] ${rescanning ? "animate-spin" : ""}`}
          aria-hidden="true"
        />
      </button>
    </Tooltip>
  );
};

interface ModelsSettingsProps {
  /** Where the languages are changed (General). */
  onChangeLanguages?: () => void;
}

/** The Models page: onboarding's model table, filling the window. */
export const ModelsSettings: React.FC<ModelsSettingsProps> = ({
  onChangeLanguages,
}) => {
  const { t } = useTranslation();
  const loading = useModelStore((s) => s.loading);
  const current = useModelStore((s) => s.currentModel);
  const { facts, lists, englishIds } = useModelEntries();
  const { filters, setFilters, searching, matches } = useModelFilters();
  const [others, setOthers] = useState(false);

  if (loading) {
    return (
      <div className="max-w-5xl w-full mx-auto">
        <div className="flex items-center justify-center py-16">
          <div className="w-8 h-8 border-2 border-logo-primary border-t-transparent rounded-full animate-spin" />
        </div>
      </div>
    );
  }

  const keep = (xs: typeof lists.yours) => xs.filter(matches);
  // At rest the page shows the preferred models, on disk or not: Bengali
  // first, then the English picks (for Auto English). Everything else waits
  // behind one button, models on this computer first.
  const all = [...lists.yours, ...lists.fits, ...lists.partial];
  const bengali = all
    .filter(isBengali)
    .sort(
      (a, b) =>
        Number(b.id === current) - Number(a.id === current) ||
        facts.rankOf(a) - facts.rankOf(b),
    );
  const englishRank = (e: (typeof all)[number]) =>
    e.model ? englishIds.indexOf(e.model.id) : -1;
  const english = all
    .filter((e) => !isBengali(e) && isEnglishOnly(e) && englishRank(e) >= 0)
    .sort((a, b) => englishRank(a) - englishRank(b));
  const preferred = new Set([...bengali, ...english].map((e) => e.id));
  const yoursOther = lists.yours.filter((e) => !preferred.has(e.id));
  const restOther = [...lists.fits, ...lists.partial].filter(
    (e) => !preferred.has(e.id),
  );
  const sections: TableSection[] = searching
    ? [
        {
          key: "yours",
          label: t("settings.models.sections.yours"),
          rows: keep(lists.yours),
        },
        {
          key: "fits",
          label: t("settings.models.sections.fits"),
          rows: keep(lists.fits),
        },
        {
          key: "partial",
          label: t("modelTable.missingLanguage"),
          rows: keep(lists.partial),
        },
        {
          key: "untested",
          label: t("settings.models.sections.untested"),
          rows: filters.query.trim() ? keep(lists.untested) : [],
          note: t("settings.models.untestedNote"),
        },
      ]
    : [
        {
          key: "bengali",
          label: (
            <>
              {t("settings.models.sections.bengali")}
              <Rescan />
            </>
          ),
          rows: bengali,
          note: t("settings.models.bengaliNote"),
        },
        {
          key: "english",
          label: t("settings.models.sections.english"),
          rows: english,
        },
        ...(others
          ? [
              {
                key: "yoursOther",
                label: t("settings.models.sections.yours"),
                rows: yoursOther,
              },
              {
                key: "fits",
                label: t("settings.models.sections.others"),
                rows: restOther,
              },
            ]
          : []),
      ];

  // Kothon is for Bengali: other languages' models wait behind one button.
  const otherCount = yoursOther.length + restOther.length;
  const othersButton = otherCount > 0 && (
    <button
      type="button"
      onClick={() => setOthers((o) => !o)}
      aria-expanded={others}
      className="flex h-[28px] cursor-pointer items-center gap-[8px] rounded-[7px] px-[2px] text-small font-medium text-ink-2 hover:text-text focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
    >
      {others
        ? t("settings.models.hideOthers")
        : t("settings.models.showOthers", { count: otherCount })}
      <span
        aria-hidden="true"
        className={`inline-block size-[6px] shrink-0 border-e-[1.5px] border-b-[1.5px] border-current ${others ? "mt-[3px] -rotate-[135deg]" : "-mt-[3px] rotate-45"}`}
      />
    </button>
  );

  return (
    <div className="mx-auto flex min-h-0 w-full max-w-5xl flex-1 flex-col">
      {/* The title, and across from it where to change the languages the
          grades are for. */}
      <div className="mb-[16px] flex flex-none items-center justify-between gap-[12px] px-[12px]">
        <h1 className="text-xl font-semibold">{t("settings.models.title")}</h1>
        {onChangeLanguages && (
          <button
            type="button"
            onClick={onChangeLanguages}
            className="shrink-0 cursor-pointer text-sm text-text underline decoration-line-strong underline-offset-[3px] hover:decoration-text focus:outline-none focus-visible:ring-1 focus-visible:ring-logo-primary"
          >
            {t("settings.models.changeLanguages")}
          </button>
        )}
      </div>
      <div className="mx-[12px] mb-[16px] flex-none empty:hidden">
        <RetiredModelsNotice />
      </div>
      <ModelTable
        grading={facts}
        filters={filters}
        setFilters={setFilters}
        // "Yours" always shows at rest; a search hides empty sections.
        sections={sections.filter(
          (s) => s.rows.length || (s.key === "bengali" && !searching),
        )}
        renderRow={(e) => <ModelRow key={e.id} entry={e} />}
        actionsHead={<Legend tier={facts.tier} />}
        footer={
          !searching &&
          (otherCount > 0 || lists.untested.length > 0) && (
            <div className="ps-[40px] pe-[12px]">
              {othersButton}
              {!others && otherCount > 0 && (
                <p className="pb-[6px] text-small text-ink-3">
                  {t("settings.models.othersNote")}
                </p>
              )}
              {(others || otherCount === 0) && lists.untested.length > 0 && (
                <p className="pt-[2px] pb-[6px] text-small text-ink-3">
                  {t("settings.models.untestedHidden", {
                    count: lists.untested.length,
                  })}
                </p>
              )}
            </div>
          )
        }
        thinEdge
      />
    </div>
  );
};
