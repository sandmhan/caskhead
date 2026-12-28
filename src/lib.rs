//! Caskhead's local application and its adapters.

/// Shared use cases and transaction boundaries for CLI and web clients.
pub mod application;
/// Business invariants, independent of HTTP and persistence.
pub mod domain;
pub mod media;
pub mod retail;
pub mod storage;

pub mod cli;
pub mod config;
pub mod desktop;
pub mod web;

#[cfg(test)]
#[path = "../tests/owner/ui_process.rs"]
mod ui_process;

#[cfg(test)]
async fn native_ui_subprocess(module: &str, test: &str, mode: Option<&str>) -> bool {
    if ui_process::in_mode(mode) {
        return false;
    }
    #[cfg(unix)]
    let _guard = PROCESS_FIXTURE_LOCK.lock().await;
    ui_process::ui_subprocess(module, test, mode)
}

// In this test binary, a concurrent spawn can inherit an open script writer
// until exec, making another fixture's freshly written helper fail with ETXTBSY.
// Hold this across executable creation and spawn, including unrelated spawns.
#[cfg(all(test, unix))]
static PROCESS_FIXTURE_LOCK: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
