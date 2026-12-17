use std::fs::File;

use anyhow::Context;
use app_core::config::AppPaths;
use fs2::FileExt;

/// Held for the lifetime of the process; released on drop.
pub struct LockGuard {
    _file: File,
}

/// Returns `Ok(None)` when another instance already holds the lock.
pub fn try_lock(paths: &AppPaths) -> anyhow::Result<Option<LockGuard>> {
    let file = File::create(paths.lock_path()).context("create lock file")?;
    match file.try_lock_exclusive() {
        Ok(()) => Ok(Some(LockGuard { _file: file })),
        Err(_) => Ok(None),
    }
}

pub fn write_runtime(paths: &AppPaths, port: u16) -> anyhow::Result<()> {
    let body = serde_json::json!({
        "pid": std::process::id(),
        "port": port,
        "app": app_core::identity::APP_SLUG,
    });
    let tmp = paths.data_dir.join("runtime.json.tmp");
    std::fs::write(&tmp, body.to_string()).context("write runtime file")?;
    std::fs::rename(&tmp, paths.runtime_path()).context("rename runtime file")?;
    Ok(())
}

pub fn remove_runtime(paths: &AppPaths) {
    let _ = std::fs::remove_file(paths.runtime_path());
}

/// If a previous instance recorded a port, open the browser to it.
/// Returns true when an existing instance was found.
pub fn reopen_existing(paths: &AppPaths) -> bool {
    let Ok(text) = std::fs::read_to_string(paths.runtime_path()) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
        return false;
    };
    let Some(port) = value.get("port").and_then(|p| p.as_u64()) else {
        return false;
    };
    let url = format!("http://127.0.0.1:{port}");
    webbrowser::open(&url).is_ok()
}
