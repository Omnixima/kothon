//! Kothon: downloads of the punctuation models, reported the way model
//! downloads are (`model-download-progress`, `model-download-complete`,
//! `model-download-failed`), so the frontend shows a progress ring, a
//! "Downloading… N%" line, and a failure notice for them.
//!
//! Each file streams to `<name>.partial`, is checked against its SHA-256,
//! then renamed into place. The file listed last marks the model installed.

use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use log::{info, warn};
use serde::Serialize;
use specta::Type;
use tauri::{AppHandle, Emitter};

use crate::managers::model::DownloadProgress;

/// The progress id of the Bengali punctuation model.
pub const BN_ID: &str = "kothon-punct-bn";
/// The progress id of the English punctuation model.
pub const EN_ID: &str = "kothon-punct-en";

/// One file of a punctuation model.
pub struct RemoteFile {
    pub name: &'static str,
    pub size: u64,
    /// Checked after download when set.
    pub sha256: Option<&'static str>,
}

pub fn total_size(files: &[RemoteFile]) -> u64 {
    files.iter().map(|f| f.size).sum()
}

static APP: once_cell::sync::OnceCell<AppHandle> = once_cell::sync::OnceCell::new();

/// Record the app handle the download events go to (set once at startup).
pub fn set_app_handle(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

fn emit<S: Serialize + Clone>(event: &str, payload: S) {
    if let Some(app) = APP.get() {
        let _ = app.emit(event, payload);
    }
}

/// Download `files` from `base_url` into `dir`, reporting progress as `id`.
/// Files already in `dir` are kept. Emits `model-download-complete` or
/// `model-download-failed` for `id` when done.
pub async fn fetch(id: &str, base_url: &str, files: &[RemoteFile], dir: &Path) -> Result<()> {
    let result = fetch_files(id, base_url, files, dir).await;
    match &result {
        Ok(()) => {
            info!("Kothon: downloaded {id}");
            emit("model-download-complete", id.to_string());
        }
        Err(e) => {
            warn!("Kothon: couldn't download {id}: {e:#}");
            emit(
                "model-download-failed",
                serde_json::json!({ "model_id": id, "error": format!("{e:#}") }),
            );
        }
    }
    result
}

async fn fetch_files(id: &str, base_url: &str, files: &[RemoteFile], dir: &Path) -> Result<()> {
    use sha2::{Digest, Sha256};
    std::fs::create_dir_all(dir)?;
    let total = total_size(files);
    let mut done: u64 = files
        .iter()
        .filter(|f| dir.join(f.name).exists())
        .map(|f| f.size)
        .sum();
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut report = |downloaded: u64, force: bool| {
        if force || last_emit.elapsed() >= Duration::from_millis(200) {
            last_emit = Instant::now();
            emit(
                "model-download-progress",
                DownloadProgress {
                    model_id: id.to_string(),
                    downloaded,
                    total,
                    percentage: if total > 0 {
                        downloaded as f64 / total as f64 * 100.0
                    } else {
                        0.0
                    },
                    bytes_per_sec: None,
                },
            );
        }
    };
    report(done, true);
    let client = reqwest::Client::new();
    for file in files {
        let target = dir.join(file.name);
        if target.exists() {
            continue;
        }
        let url = format!("{base_url}/{}", file.name);
        let mut response = client.get(&url).send().await?.error_for_status()?;
        let partial = dir.join(format!("{}.partial", file.name));
        let mut out = std::fs::File::create(&partial)?;
        let mut hasher = Sha256::new();
        let mut got: u64 = 0;
        while let Some(chunk) = response.chunk().await? {
            out.write_all(&chunk)?;
            hasher.update(&chunk);
            got += chunk.len() as u64;
            report(done + got.min(file.size), false);
        }
        out.flush()?;
        drop(out);
        if let Some(want) = file.sha256 {
            let digest = format!("{:x}", hasher.finalize());
            if digest != want {
                let _ = std::fs::remove_file(&partial);
                return Err(anyhow!("checksum mismatch for {}", file.name));
            }
        }
        std::fs::rename(&partial, &target)?;
        done += file.size;
        report(done, true);
    }
    Ok(())
}

/// A punctuation model, as the settings show it.
#[derive(Debug, Clone, Serialize, Type)]
pub struct PunctuationModel {
    /// Its progress id (`kothon-punct-en` / `kothon-punct-bn`).
    pub id: String,
    /// `en` or `bn`.
    pub language: String,
    pub installed: bool,
    pub size_mb: f64,
}

/// The punctuation models and whether each is on disk.
#[tauri::command]
#[specta::specta]
pub fn get_punctuation_models() -> Vec<PunctuationModel> {
    let dir = crate::kothon_punct::models_dir();
    let installed = |f: fn(&Path) -> bool| dir.as_deref().is_some_and(f);
    let mb = |bytes: u64| bytes as f64 / (1024.0 * 1024.0);
    vec![
        PunctuationModel {
            id: EN_ID.to_string(),
            language: "en".to_string(),
            installed: installed(crate::kothon_punct_en::is_installed),
            size_mb: mb(crate::kothon_punct_en::download_size()),
        },
        PunctuationModel {
            id: BN_ID.to_string(),
            language: "bn".to_string(),
            installed: installed(crate::kothon_punct::is_installed),
            size_mb: mb(crate::kothon_punct::download_size()),
        },
    ]
}

/// Download a punctuation model (`en` or `bn`) now, then load it. Progress
/// and the outcome arrive as model download events for its id.
#[tauri::command]
#[specta::specta]
pub async fn download_punctuation_model(language: String) -> Result<(), String> {
    let dir = crate::kothon_punct::models_dir().ok_or("The models folder isn't set up")?;
    let result = match language.as_str() {
        "en" => crate::kothon_punct_en::download(&dir).await,
        "bn" => crate::kothon_punct::download(&dir).await,
        other => return Err(format!("No punctuation model for {other}")),
    };
    result.map_err(|e| format!("{e:#}"))?;
    let lang = language.clone();
    tauri::async_runtime::spawn_blocking(move || match lang.as_str() {
        "en" => crate::kothon_punct_en::preload(&dir),
        _ => crate::kothon_punct::preload(&dir),
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_add_up() {
        let files = [
            RemoteFile {
                name: "a",
                size: 3,
                sha256: None,
            },
            RemoteFile {
                name: "b",
                size: 4,
                sha256: Some("x"),
            },
        ];
        assert_eq!(total_size(&files), 7);
        assert_eq!(
            crate::kothon_punct_en::download_size(),
            587_902 + 209_532_928
        );
        assert_eq!(
            crate::kothon_punct::download_size(),
            837 + 849_237 + 127_012_976
        );
    }

    #[test]
    fn every_model_is_listed_with_its_size() {
        let models = get_punctuation_models();
        let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, [EN_ID, BN_ID]);
        assert!(models.iter().all(|m| m.size_mb > 100.0));
    }
}
