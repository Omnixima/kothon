//! Can a live Bengali preview run beside dictation without slowing it?
//! Times, per clip: the final GPU decode alone; a CPU preview decode of the
//! last 3/6/10/15 s; the final GPU decode while a CPU preview runs; and the
//! final GPU decode right after cancelling a running preview, as the app does
//! at stop.
//!
//!     cargo run --release --example kothon_live_preview_bench -- \
//!         BN_MODEL.gguf A.wav [B.wav ...]

use std::path::{Path, PathBuf};
use std::time::Instant;

use kothon_app_lib::audio_toolkit::audio::decode_audio_file;
use kothon_app_lib::engine_supervisor::{
    is_worker_invocation, run_worker, DeviceSelector, EngineSupervisor, LoadSpec,
};
use transcribe_cpp::{Backend, RunOptions};

fn load(gpu: bool, model: &str) -> anyhow::Result<EngineSupervisor> {
    let e = EngineSupervisor::new(gpu);
    e.load(LoadSpec {
        path: PathBuf::from(model),
        backend: Backend::Auto,
        device: DeviceSelector::Auto,
    })?;
    Ok(e)
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

fn main() -> anyhow::Result<()> {
    if is_worker_invocation() {
        std::process::exit(run_worker());
    }
    let a: Vec<String> = std::env::args().collect();
    let lang = std::env::var("LANG_HINT").unwrap_or_else(|_| "bn".into());
    let run = RunOptions {
        language: Some(lang),
        ..Default::default()
    };
    let t = Instant::now();
    let gpu = load(true, &a[1])?;
    println!("gpu load {:.0} ms", ms(t));
    let t = Instant::now();
    let cpu = load(false, &a[1])?;
    println!("cpu load {:.0} ms", ms(t));
    let warm = decode_audio_file(Path::new(&a[2]))?;
    let _ = gpu.transcribe(warm.clone(), run.clone());
    let _ = cpu.transcribe(warm, run.clone());
    for file in &a[2..] {
        let pcm = decode_audio_file(Path::new(file))?;
        let secs = pcm.len() as f64 / 16_000.0;
        let t = Instant::now();
        let text = gpu.transcribe(pcm.clone(), run.clone())?.text;
        let alone = ms(t);
        let mut windows = String::new();
        for w in [3usize, 6, 10, 15] {
            if pcm.len() < w * 16_000 / 2 {
                continue;
            }
            let tail = pcm[pcm.len().saturating_sub(w * 16_000)..].to_vec();
            let t = Instant::now();
            let _ = cpu.transcribe(tail, run.clone())?;
            windows.push_str(&format!(" {w}s:{:.0}", ms(t)));
        }
        // Final GPU decode with a CPU preview of the last 10 s running.
        let tail = pcm[pcm.len().saturating_sub(10 * 16_000)..].to_vec();
        let (with, _) = std::thread::scope(|s| {
            let p = s.spawn(|| cpu.transcribe(tail, run.clone()));
            std::thread::sleep(std::time::Duration::from_millis(5));
            let t = Instant::now();
            let _ = gpu.transcribe(pcm.clone(), run.clone());
            let with = ms(t);
            (with, p.join())
        });
        // As the app does at stop: cancel the running preview, then decode.
        let tail = pcm[pcm.len().saturating_sub(10 * 16_000)..].to_vec();
        let (stopped, _) = std::thread::scope(|s| {
            let p = s.spawn(|| cpu.transcribe(tail, run.clone()));
            std::thread::sleep(std::time::Duration::from_millis(5));
            let t = Instant::now();
            cpu.cancel();
            let _ = gpu.transcribe(pcm.clone(), run.clone());
            let stopped = ms(t);
            (stopped, p.join())
        });
        // The cancelled worker restarts on the next preview.
        let t = Instant::now();
        let _ = cpu.transcribe(pcm[..pcm.len().min(3 * 16_000)].to_vec(), run.clone());
        let restart = ms(t);
        println!(
            "{} ({secs:.1} s): final GPU {alone:.0} ms, with CPU preview running {with:.0} ms, preview cancelled at stop {stopped:.0} ms (next preview incl. restart {restart:.0} ms); CPU preview{windows} ms | {}",
            Path::new(file).file_name().unwrap_or_default().to_string_lossy(),
            text.chars().take(40).collect::<String>()
        );
    }
    Ok(())
}
