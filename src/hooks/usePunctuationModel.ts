import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { commands, type PunctuationModel } from "@/bindings";
import { useModelStore } from "@/stores/modelStore";
import { PUNCTUATION_IDS, type PunctuationLanguage } from "@/lib/punctuation";

export type { PunctuationLanguage };

/**
 * A punctuation model's download state: on disk, downloading (and how far),
 * or failed. Failure notices come from the model store's listener.
 */
export const usePunctuationModel = (language: PunctuationLanguage) => {
  const id = PUNCTUATION_IDS[language];
  const [info, setInfo] = useState<PunctuationModel | null>(null);
  const [starting, setStarting] = useState(false);
  const [failed, setFailed] = useState(false);
  const progress = useModelStore((state) => state.downloadProgress[id]);

  const refresh = useCallback(
    () =>
      commands
        .getPunctuationModels()
        .then((models) => setInfo(models.find((m) => m.id === id) ?? null)),
    [id],
  );

  useEffect(() => {
    refresh();
    const unlistenComplete = listen<string>("model-download-complete", (e) => {
      if (e.payload === id) {
        setFailed(false);
        refresh();
      }
    });
    const unlistenFailed = listen<{ model_id: string }>(
      "model-download-failed",
      (e) => {
        if (e.payload.model_id === id) setFailed(true);
      },
    );
    return () => {
      unlistenComplete.then((stop) => stop());
      unlistenFailed.then((stop) => stop());
    };
  }, [id, refresh]);

  /** Download it now; resolves to whether it ended up on disk. */
  const download = useCallback(async () => {
    setFailed(false);
    setStarting(true);
    try {
      const result = await commands.downloadPunctuationModel(language);
      if (result.status === "error") setFailed(true);
    } finally {
      setStarting(false);
    }
    const models = await commands.getPunctuationModels();
    const now = models.find((m) => m.id === id) ?? null;
    setInfo(now);
    return now?.installed ?? false;
  }, [id, language]);

  return {
    id,
    installed: info?.installed ?? null,
    sizeMb: info?.size_mb ?? 0,
    downloading: starting || progress !== undefined,
    downloadedBytes: progress?.downloaded ?? 0,
    percent: Math.round(progress?.percentage ?? 0),
    failed,
    download,
  };
};
