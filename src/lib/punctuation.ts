export type PunctuationLanguage = "en" | "bn";

/** Download ids of the punctuation models (`EN_ID` / `BN_ID` in Rust). */
export const PUNCTUATION_IDS: Record<PunctuationLanguage, string> = {
  en: "kothon-punct-en",
  bn: "kothon-punct-bn",
};

/** The language of a punctuation model's download id, if it is one. */
export const punctuationLanguageOf = (
  id: string,
): PunctuationLanguage | undefined =>
  (Object.keys(PUNCTUATION_IDS) as PunctuationLanguage[]).find(
    (lang) => PUNCTUATION_IDS[lang] === id,
  );
