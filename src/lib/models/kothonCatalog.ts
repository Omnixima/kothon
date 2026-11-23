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
  "kothon-bn-whisper-medium": entry(
    "kothon-bn-whisper-medium",
    "Bangla Whisper Medium (নিখুঁত)",
    "Most accurate Bengali",
    "764M",
    "whisper",
    "omnixima/bengaliai-whisper-medium-gguf",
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
results["kothon-bn-whisper-medium"] = {
  accuracy: { bn: { error: 16.1 } },
  performance: { accelerated: 20, cpu: 4 },
};
