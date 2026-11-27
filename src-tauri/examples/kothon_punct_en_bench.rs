//! Transcribe recordings with the English model, then punctuate them with
//! Kothon's English punctuator, printing both texts and the timings.
//!
//!     cargo run --release --example kothon_punct_en_bench -- \
//!         EN_MODEL.gguf PUNCT_DIR A.wav [B.wav ...]
//!
//! PUNCT_DIR holds punct_cap_seg_en.onnx and spe_32k_lc_en.model.

use std::path::{Path, PathBuf};
use std::time::Instant;

use kothon_app_lib::audio_toolkit::audio::decode_audio_file;
use kothon_app_lib::engine_supervisor::{
    is_worker_invocation, run_worker, DeviceSelector, EngineSupervisor, LoadSpec,
};
use kothon_app_lib::kothon_punct_en::EnglishPunctuator;
use transcribe_cpp::{Backend, RunOptions};

fn main() -> anyhow::Result<()> {
    if is_worker_invocation() {
        std::process::exit(run_worker());
    }
    let a: Vec<String> = std::env::args().collect();
    let en = EngineSupervisor::new(true);
    en.load(LoadSpec {
        path: PathBuf::from(&a[1]),
        backend: Backend::Auto,
        device: DeviceSelector::Auto,
    })?;
    let t = Instant::now();
    let punct = EnglishPunctuator::load(Path::new(&a[2]))?;
    println!(
        "punctuator load {:.0} ms",
        t.elapsed().as_secs_f64() * 1000.0
    );
    let run = RunOptions {
        language: Some("en".into()),
        ..Default::default()
    };
    let warm = decode_audio_file(Path::new(&a[3]))?;
    let _ = en.transcribe(warm, run.clone());
    punct.punctuate("warm up the punctuator")?;
    for file in &a[3..] {
        let pcm = decode_audio_file(Path::new(file))?;
        let secs = pcm.len() as f64 / 16_000.0;
        let t = Instant::now();
        let text = en.transcribe(pcm, run.clone())?.text;
        let decode_ms = t.elapsed().as_secs_f64() * 1000.0;
        let t = Instant::now();
        let out = punct.punctuate(&text)?;
        let punct_ms = t.elapsed().as_secs_f64() * 1000.0;
        println!(
            "\n{} ({secs:.1} s): English decode {decode_ms:.0} ms, punctuation {punct_ms:.1} ms",
            Path::new(file)
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
        );
        println!("  before: {text}");
        println!("  after : {out}");
    }
    Ok(())
}
