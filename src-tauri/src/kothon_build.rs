//! Kothon: which build this is, so test builds are easy to tell apart.
//!
//! `KOTHON_BUILD` is the build number given at build time (`dev` when none
//! is), and `KOTHON_COMMIT` the short git commit; both come from `build.rs`.

use serde::Serialize;
use specta::Type;

/// The build number, or `dev`.
pub const BUILD: &str = env!("KOTHON_BUILD");
/// The short git commit the build was made from, or `unknown`.
pub const COMMIT: &str = env!("KOTHON_COMMIT");

#[derive(Debug, Clone, Serialize, Type)]
pub struct BuildInfo {
    pub build: String,
    pub commit: String,
}

/// "6 · fadbef8d": the build number and commit, for a version line.
pub fn short_label() -> String {
    format!("{BUILD} · {COMMIT}")
}

#[tauri::command]
#[specta::specta]
pub fn get_build_info() -> BuildInfo {
    BuildInfo {
        build: BUILD.to_string(),
        commit: COMMIT.to_string(),
    }
}
