/**
 * Kothon's Bengali models, which live outside the @handy-computer/models
 * catalog. Registering their measured accuracy and speed lets the model table
 * grade them like catalog models instead of showing "?".
 * Error = WER % on the 911-clip FLEURS bn test (punctuation stripped, vowel
 * signs kept); speed = x realtime on an M2 Max (Metal / all CPU cores).
 */
import { catalog, type CatalogModel } from "@handy-computer/models";

const base = catalog.curatedModels.find(
  (m) => m.role === "asr",
) as CatalogModel;

const entry = (
  id: string,
  name: string,
  description: string,
  parameters: string,
  family: string,
  repository: string,
): CatalogModel =>
  ({
    ...base,
    id,
    name,
    description,
    parameters,
    family,
    repository,
    license: "apache-2.0",
    languages: ["bn"],
    capabilities: {
      streaming: false,
      translate: false,
      languageDetection: false,
      timestamps: false,
    },
    curated: true,
  }) as CatalogModel;

export const KOTHON_MODELS: Record<string, CatalogModel> = {
  "kothon-bn-conformer-120m": entry(
    "kothon-bn-conformer-120m",
    "Bangla Conformer (দ্রুত)",
    "Fast and accurate Bengali",
    "120M",
    "parakeet",
    "omnixima/bangla-conformer-ctc-120m-gguf",
  ),
  "kothon-bn-whisper-omikhan": entry(
    "kothon-bn-whisper-omikhan",
    "Bangla Whisper Medium (বিকল্প)",
    "Alternative Bengali model",
    "764M",
    "whisper",
    "omnixima/bangla-whisper-medium-omikhan-gguf",
  ),
};

type Results = Record<
  string,
  {
    accuracy: Record<string, { error: number }>;
    performance: { accelerated: number; cpu: number };
  }
>;
const results = (catalog.data as unknown as { results: Results }).results;
results["kothon-bn-conformer-120m"] = {
  accuracy: { bn: { error: 14.6 } },
  performance: { accelerated: 227, cpu: 46 },
};
results["kothon-bn-whisper-omikhan"] = {
  accuracy: { bn: { error: 15.4 } },
  performance: { accelerated: 18, cpu: 4 },
};

/** Bengali models with Kothon's live preview while recording (`live_preview`
 * in kothon.rs): the Conformer, not Whisper. */
export const KOTHON_LIVE_PREVIEW_MODELS: ReadonlySet<string> = new Set([
  "kothon-bn-conformer-120m",
]);

/** Whether a model shows your words live: it streams, or it is a Bengali model
 * with the live preview while that setting is on. */
export const showsLivePreview = (
  info: { id: string; supports_streaming: boolean },
  banglaLivePreview: boolean,
): boolean =>
  info.supports_streaming ||
  (banglaLivePreview && KOTHON_LIVE_PREVIEW_MODELS.has(info.id));
