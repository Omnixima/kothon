/**
 * Kothon's Bengali models, which live outside the @handy-computer/models
 * catalog. Registering their measured accuracy and speed lets the model table
 * grade them like catalog models instead of showing "?".
 * Measured on an M2 Max over 200 FLEURS bn clips (see kothon.rs).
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
  "kothon-bn-fastconformer-116m": entry(
    "kothon-bn-fastconformer-116m",
    "Bangla FastConformer (দ্রুত)",
    "Fast Bengali dictation",
    "116M",
    "parakeet",
    "omnixima/bangla-fastconformer-ctc-116m-gguf",
  ),
  "kothon-bn-whisper-medium": entry(
    "kothon-bn-whisper-medium",
    "Bangla Whisper Medium (নিখুঁত)",
    "Most accurate Bengali",
    "764M",
    "whisper",
    "omnixima/bengaliai-whisper-medium-gguf",
  ),
  // Experimental extras. No grade: their benchmark scores (read speech) are
  // better than the defaults', but they make more mistakes in everyday use.
  "kothon-bn-conformer-120m": entry(
    "kothon-bn-conformer-120m",
    "Bangla Conformer 120M (পরীক্ষামূলক)",
    "Experimental, best with clear audio",
    "120M",
    "parakeet",
    "omnixima/bangla-conformer-ctc-120m-gguf",
  ),
  "kothon-bn-whisper-omikhan": entry(
    "kothon-bn-whisper-omikhan",
    "Bangla Whisper OmiKhan (পরীক্ষামূলক)",
    "Experimental, best with clear audio",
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
results["kothon-bn-fastconformer-116m"] = {
  accuracy: { bn: { error: 9.0 } },
  performance: { accelerated: 325, cpu: 110 },
};
results["kothon-bn-whisper-medium"] = {
  accuracy: { bn: { error: 8.2 } },
  performance: { accelerated: 20, cpu: 4 },
};

/** Bengali models with Kothon's live preview while recording (`live_preview`
 * in kothon.rs): the CTC models, not Whisper. */
export const KOTHON_LIVE_PREVIEW_MODELS: ReadonlySet<string> = new Set([
  "kothon-bn-fastconformer-116m",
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
