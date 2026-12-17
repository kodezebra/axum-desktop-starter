//! Platform seam for the desktop offline fallback.
//! Desktop: spawn the bundled `app-server` sidecar on loopback with a
//! separate local data directory. Mobile: not implemented yet (a phone
//! build would run Axum in-process instead of spawning a sibling exe);
//! the connect page surfaces the error honestly.

use std::process::Child;
use std::sync::Mutex;

pub struct LocalServer(pub Mutex<Option<(Child, String)>>);

#[cfg(desktop)]
pub fn start(app: &tauri::AppHandle) -> Result<String, String> {
    use tauri::Manager;

    let state = app.state::<LocalServer>();
    if let Ok(guard) = state.0.lock() {
        if let Some((_, url)) = guard.as_ref() {
            return Ok(url.clone());
        }
    }

    let exe_dir = std::env::current_exe()
        .map_err(|e| e.to_string())?
        .parent()
        .map(|p| p.to_path_buf())
        .ok_or_else(|| "cannot locate app directory".to_string())?;
    let sidecar = exe_dir
        .join("app-server")
        .with_extension(if cfg!(windows) { "exe" } else { "" });
    let sidecar = if sidecar.exists() {
        sidecar
    } else {
        exe_dir.join("app-server")
    };
    if !sidecar.exists() {
        return Err(format!(
            "bundled server not found next to the app (looked for {})",
            sidecar.display()
        ));
    }

    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("local-server");
    std::fs::create_dir_all(&data_dir).map_err(|e| e.to_string())?;

    let mut child = std::process::Command::new(&sidecar)
        .args(["--no-browser", "--offline-local", "--data-dir"])
        .arg(&data_dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("spawn local server: {e}"))?;

    // The server records its actual port in runtime.json inside the data dir
    // (it scans upward from the default when occupied).
    let runtime = data_dir.join("runtime.json");
    let port = (0..50).find_map(|_| {
        if let Ok(text) = std::fs::read_to_string(&runtime) {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(port) = value.get("port").and_then(|p| p.as_u64()) {
                    return Some(port);
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        None
    });
    let Some(port) = port else {
        let _ = child.kill();
        return Err("local server did not report a port".to_string());
    };
    let url = format!("http://127.0.0.1:{port}");

    if let Ok(mut guard) = state.0.lock() {
        *guard = Some((child, url.clone()));
    } else {
        let _ = child.kill();
    }
    Ok(url)
}

#[cfg(mobile)]
pub fn start(_app: &tauri::AppHandle) -> Result<String, String> {
    Err("Offline local mode is not available on mobile yet".to_string())
}
