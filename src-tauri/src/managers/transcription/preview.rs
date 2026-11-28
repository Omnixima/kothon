//! Kothon: a live preview of a Bengali dictation while it is spoken.
//!
//! Bengali models don't stream, so a recording is cut at pauses and each
//! chunk decoded once its cut is certain (`chunked.rs`). The preview shows
//! those decoded chunks as they land, and the audio after the last cut as
//! greyed text, re-decoded every ~0.6 s of new audio.
//!
//! The re-decodes run on a second, CPU-only engine in its own worker process,
//! so the GPU engine that makes the real text never waits for one: a preview
//! still running when the user stops is stopped, so it doesn't compete with
//! the final decode for the CPU either. One preview runs at a
//! time; a tick that finds one running is skipped. The preview is display
//! only: the pasted text comes from the chunk decodes as before.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use log::{debug, info, warn};
use tauri::AppHandle;
use transcribe_cpp::{Backend, RunOptions};

use super::emit_stream_text;
use crate::engine_supervisor::{DeviceSelector, EngineSupervisor, LoadSpec};

const RATE: usize = 16_000;
/// New audio between two previews.
const TICK_SAMPLES: usize = RATE * 6 / 10;
/// No preview of less audio than this.
const MIN_SAMPLES: usize = RATE / 2;
/// A preview decodes at most this much of the open segment, its end.
const MAX_WINDOW_SAMPLES: usize = 15 * RATE;

/// Whether `pending` samples (the open segment) call for a preview, given
/// its length at the last one.
fn due(pending: usize, last: usize) -> bool {
    pending >= MIN_SAMPLES && pending >= last + TICK_SAMPLES
}

/// The end of the open segment to decode, and whether its start was cut off.
fn window(pending: &[f32]) -> (&[f32], bool) {
    let start = pending.len().saturating_sub(MAX_WINDOW_SAMPLES);
    (&pending[start..], start > 0)
}

/// With Auto English on, how much audio a preview needs before its Bengali
/// text shows: until then a take that turns out English would flash Bengali
/// script.
const JUDGE_SAMPLES: usize = 2 * RATE;

/// Whether a preview's Bengali text should show. With Auto English on, a take
/// may be English, which the Bengali model decodes as low-confidence
/// transliteration: show it only once there is enough audio to judge and the
/// model is as sure as Auto English needs to stay in Bengali.
fn shows_bangla(auto_english: bool, samples: usize, bn_conf: Option<f32>) -> bool {
    !auto_english
        || (samples >= JUDGE_SAMPLES
            && bn_conf.is_some_and(|c| c >= crate::kothon_auto_english::KOTHON_BN_CONF_MAX))
}

/// The greyed text: the window's text, marked when it starts mid-segment.
fn tentative(text: &str, truncated: bool) -> String {
    let text = text.trim();
    if truncated && !text.is_empty() {
        format!("… {text}")
    } else {
        text.to_string()
    }
}

/// The CPU engine previews run on, kept loaded with the Bengali model.
/// Clones share it.
#[derive(Clone)]
pub(crate) struct Previewer {
    engine: Arc<EngineSupervisor>,
    loaded: Arc<Mutex<Option<PathBuf>>>,
    busy: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
}

impl Previewer {
    pub(crate) fn new() -> Self {
        Self {
            engine: Arc::new(EngineSupervisor::new(false)),
            loaded: Arc::new(Mutex::new(None)),
            busy: Arc::new(AtomicBool::new(false)),
            generation: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Load `model` on the CPU engine, unless it already is.
    pub(crate) fn load(&self, model: &Path) -> anyhow::Result<()> {
        let mut loaded = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
        if loaded.as_deref() == Some(model) {
            return Ok(());
        }
        let started = Instant::now();
        self.engine
            .load(LoadSpec {
                path: model.to_path_buf(),
                backend: Backend::Auto,
                device: DeviceSelector::Auto,
            })
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        info!(
            "Kothon: live preview engine loaded {:?} in {} ms",
            model.file_name().unwrap_or_default(),
            started.elapsed().as_millis()
        );
        *loaded = Some(model.to_path_buf());
        Ok(())
    }

    pub(crate) fn is_loaded(&self, model: &Path) -> bool {
        self.loaded
            .lock()
            .map(|l| l.as_deref() == Some(model))
            .unwrap_or(false)
    }

    pub(crate) fn unload(&self) {
        let mut loaded = self.loaded.lock().unwrap_or_else(|e| e.into_inner());
        if loaded.take().is_some() {
            self.generation.fetch_add(1, Ordering::SeqCst);
            let _ = self.engine.unload();
        }
    }

    /// A preview for one recording; dropping it discards any preview still
    /// running.
    pub(crate) fn session(
        &self,
        app: AppHandle,
        model_id: &str,
        auto_english: bool,
    ) -> PreviewSession {
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        let mut run = RunOptions {
            language: Some("bn".to_string()),
            ..Default::default()
        };
        crate::kothon::apply_run_overrides(model_id, &mut run);
        PreviewSession {
            app,
            engine: Arc::clone(&self.engine),
            busy: Arc::clone(&self.busy),
            generation: Arc::clone(&self.generation),
            mine: generation,
            run,
            last: 0,
            committed: Arc::new(Mutex::new(String::new())),
            auto_english,
        }
    }
}

pub(crate) struct PreviewSession {
    app: AppHandle,
    engine: Arc<EngineSupervisor>,
    busy: Arc<AtomicBool>,
    generation: Arc<AtomicU64>,
    mine: u64,
    run: RunOptions,
    /// The open segment's length at the last preview.
    last: usize,
    /// The decoded chunks' text, shown as final.
    committed: Arc<Mutex<String>>,
    /// Auto English may turn the take English: Bengali text shows only when
    /// it looks Bengali.
    auto_english: bool,
}

impl PreviewSession {
    /// Chunks were decoded (`samples` long, with the Bengali model's mean
    /// token confidence `bn_conf`): show their text as final; the open
    /// segment starts over.
    pub(crate) fn commit(&mut self, text: String, samples: usize, bn_conf: Option<f32>) {
        let text = if shows_bangla(self.auto_english, samples, bn_conf) {
            text
        } else {
            String::new()
        };
        emit_stream_text(&self.app, &text, "");
        *self.committed.lock().unwrap_or_else(|e| e.into_inner()) = text;
        self.last = 0;
    }

    /// Audio arrived; `pending` is the open segment. Starts a preview of it
    /// when due and none is running.
    pub(crate) fn tick(&mut self, pending: &[f32]) {
        if !due(pending.len(), self.last) {
            return;
        }
        if self.busy.swap(true, Ordering::SeqCst) {
            return; // the last preview is still running: skip this one
        }
        self.last = pending.len();
        let (audio, truncated) = window(pending);
        let audio = audio.to_vec();
        let (app, engine, busy) = (
            self.app.clone(),
            Arc::clone(&self.engine),
            Arc::clone(&self.busy),
        );
        let (generation, mine) = (Arc::clone(&self.generation), self.mine);
        let (committed, run) = (Arc::clone(&self.committed), self.run.clone());
        let (auto_english, samples) = (self.auto_english, audio.len());
        std::thread::spawn(move || {
            let started = Instant::now();
            let result = engine.transcribe(audio, run);
            if generation.load(Ordering::SeqCst) == mine {
                match result {
                    Ok(t) => {
                        let committed = committed.lock().unwrap_or_else(|e| e.into_inner()).clone();
                        let conf = crate::kothon_auto_english::mean_token_confidence(
                            std::slice::from_ref(&t),
                        );
                        // A take that sounds English shows no Bengali text:
                        // the overlay just listens.
                        let text = if shows_bangla(auto_english, samples, conf) {
                            tentative(&t.text, truncated)
                        } else {
                            String::new()
                        };
                        emit_stream_text(&app, &committed, &text);
                        debug!(
                            "Kothon: live preview in {} ms",
                            started.elapsed().as_millis()
                        );
                    }
                    Err(e) => warn!("Kothon: live preview failed: {e}"),
                }
            }
            busy.store(false, Ordering::SeqCst);
        });
    }
}

impl Drop for PreviewSession {
    fn drop(&mut self) {
        // The recording is over. A preview still running belongs to it: stop
        // it (its worker is killed; the next preview starts a fresh one), so
        // it doesn't compete with the final decode for the CPU.
        let ours = self
            .generation
            .compare_exchange(self.mine, self.mine + 1, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok();
        if ours && self.busy.load(Ordering::SeqCst) {
            self.engine.cancel();
            debug!("Kothon: live preview stopped with the recording");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bangla_shows_only_when_it_looks_bangla() {
        // Without Auto English everything shows, from the first preview.
        assert!(shows_bangla(false, RATE / 2, Some(0.2)));
        // With it: not before 2 s of audio, however sure.
        assert!(!shows_bangla(true, RATE, Some(0.99)));
        // Then only when the Bengali model is sure, as Auto English decides.
        assert!(shows_bangla(true, 2 * RATE, Some(0.95)));
        assert!(!shows_bangla(true, 3 * RATE, Some(0.53)), "English take");
        assert!(!shows_bangla(true, 3 * RATE, None));
    }

    #[test]
    fn previews_every_tick_of_new_audio() {
        assert!(!due(RATE / 4, 0), "too little audio");
        assert!(due(RATE * 6 / 10, 0));
        assert!(!due(RATE, RATE * 6 / 10), "not a tick since the last");
        assert!(due(RATE * 12 / 10, RATE * 6 / 10));
        // After a chunk is decoded the segment starts over from 0.
        assert!(due(RATE, 0));
    }

    #[test]
    fn decodes_only_the_end_of_a_long_segment() {
        let short = vec![0.0; 3 * RATE];
        let (w, cut) = window(&short);
        assert_eq!((w.len(), cut), (3 * RATE, false));
        let long = vec![0.0; 40 * RATE];
        let (w, cut) = window(&long);
        assert_eq!((w.len(), cut), (MAX_WINDOW_SAMPLES, true));
    }

    #[test]
    fn marks_a_window_that_starts_mid_segment() {
        assert_eq!(tentative(" আমি আসছি ", false), "আমি আসছি");
        assert_eq!(tentative("আসছি", true), "… আসছি");
        assert_eq!(tentative("  ", true), "");
    }
}
