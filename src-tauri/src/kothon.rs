//! Kothon: first-class Bengali speech models.
//!
//! The Bengali-tuned models, converted to GGUF for transcribe-cpp, are listed
//! here so they show up in the model picker with proper names, Bengali as their
//! only language, and the run settings each one needs. They download from
//! Kothon's Hugging Face repos (huggingface.co/omnixima); a copy already in
//! the models directory counts too (`scripts/kothon/install-bengali-models.sh`).

use std::collections::HashMap;
use std::path::Path;

use log::info;

use transcribe_cpp::{RunOptions, Task, TimestampKind};

use crate::managers::model::{ModelInfo, ModelSource};

/// The language every Kothon Bengali model is pinned to.
pub const BENGALI: &str = "bn";

pub struct BengaliModel {
    pub id: &'static str,
    /// Hugging Face repo the GGUF downloads from.
    pub repo_id: &'static str,
    pub filename: &'static str,
    pub size_mb: u64,
    pub name: &'static str,
    pub description: &'static str,
    pub accuracy_score: f32,
    pub speed_score: f32,
    pub is_recommended: bool,
    /// Run without timestamps. The BengaliAI Whisper fine-tune has no timestamp
    /// tokens, so Whisper's default segment-timestamp decoding must be off.
    pub no_timestamps: bool,
    /// Fast enough on the CPU for a live preview while the user speaks.
    pub live_preview: bool,
}

pub const BENGALI_MODELS: &[BengaliModel] = &[
    BengaliModel {
        id: "kothon-bn-conformer-120m",
        repo_id: "omnixima/bangla-conformer-ctc-120m-gguf",
        filename: "bangla-conformer-ctc-120m-Q8_0.gguf",
        size_mb: 145,
        name: "Bangla Conformer (দ্রুত)",
        description: "Bengali only. 120M Conformer CTC (kazalbrur Bhatiyali, Apache-2.0). Fast, and more accurate than the FastConformer: about 14% WER vs 21% on Google SVQ Bangladesh.",
        accuracy_score: 0.86,
        speed_score: 0.95,
        is_recommended: true,
        no_timestamps: false,
        live_preview: true,
    },
    BengaliModel {
        id: "kothon-bn-whisper-omikhan",
        repo_id: "omnixima/bangla-whisper-medium-omikhan-gguf",
        filename: "omikhan-bangla-whisper-medium-Q8_0.gguf",
        size_mb: 793,
        name: "Bangla Whisper Medium (বিকল্প)",
        description: "Bengali only. Whisper-medium fine-tune by OmiKhan on BengaliAI's regional model (Apache-2.0). An alternative to the Conformer; slower, about 16% WER on Google SVQ Bangladesh.",
        accuracy_score: 0.84,
        speed_score: 0.55,
        is_recommended: false,
        no_timestamps: true,
        // Whisper medium takes ~2 s on the CPU per preview.
        live_preview: false,
    },
];

/// The FastConformer 116M that the Conformer replaced (more errors on every
/// Bengali test set); settings that still select it move to the Conformer.
pub const RETIRED_FAST_MODEL: &str = "kothon-bn-fastconformer-116m";
pub const FAST_MODEL: &str = "kothon-bn-conformer-120m";

/// Hugging Face repos of retired Kothon models, hidden if found in the cache.
pub fn is_retired_repo(repo_id: &str) -> bool {
    matches!(
        repo_id,
        "omnixima/bangla-fastconformer-ctc-116m-gguf" | "omnixima/bengaliai-whisper-medium-gguf"
    )
}

/// Files of retired Kothon models, hidden if found in the models directory.
pub fn is_retired_file(filename: &str) -> bool {
    filename.starts_with("bangla-fastconformer-ctc-116m") || filename.starts_with("bengali-whisper-medium")
}

/// A retired Kothon model id and the one that replaces it in settings.
pub fn replacement_for(model_id: &str) -> Option<&'static str> {
    match model_id {
        RETIRED_FAST_MODEL => Some(FAST_MODEL),
        "kothon-bn-whisper-medium" => Some("kothon-bn-whisper-omikhan"),
        _ => None,
    }
}

/// Whether `id` is a Bengali model with a live preview while recording.
pub fn live_preview_model(id: &str) -> bool {
    bengali_model(id).is_some_and(|m| m.live_preview)
}

pub fn bengali_model(id: &str) -> Option<&'static BengaliModel> {
    BENGALI_MODELS.iter().find(|m| m.id == id)
}

/// Add the Bengali models to the registry, downloadable from Hugging Face.
/// Runs before the custom-model scan, which then skips these filenames; the
/// download-status pass marks the ones already on disk.
pub fn seed_bengali_models(models_dir: &Path, available_models: &mut HashMap<String, ModelInfo>) {
    for m in BENGALI_MODELS {
        if available_models.contains_key(m.id) {
            continue;
        }
        let on_disk = models_dir.join(m.filename).exists();
        info!("Kothon: Bengali model {} (on disk: {})", m.id, on_disk);
        available_models.insert(
            m.id.to_string(),
            ModelInfo {
                id: m.id.to_string(),
                name: m.name.to_string(),
                description: m.description.to_string(),
                filename: m.filename.to_string(),
                source: ModelSource::HuggingFace {
                    repo_id: m.repo_id.to_string(),
                    revision: "main".to_string(),
                },
                size_mb: m.size_mb,
                is_downloaded: on_disk,
                is_downloading: false,
                partial_size: 0,
                accuracy_score: m.accuracy_score,
                speed_score: m.speed_score,
                supports_translation: false,
                is_recommended: m.is_recommended,
                supported_languages: vec![BENGALI.to_string()],
                supports_language_selection: false,
                is_custom: false,
                supports_streaming: false,
                supports_language_detection: false,
            },
        );
    }
}

/// Run settings a Bengali model needs: always Bengali, never translate, and no
/// timestamps for models without timestamp tokens. No-op for other models.
pub fn apply_run_overrides(model_id: &str, run: &mut RunOptions) {
    if let Some(bn) = bengali_model(model_id) {
        run.task = Task::Transcribe;
        run.language = Some(BENGALI.to_string());
        run.target_language = None;
        if bn.no_timestamps {
            run.timestamps = TimestampKind::None;
        }
    }
}
