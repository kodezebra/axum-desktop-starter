use std::net::TcpStream;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::{webview::PageLoadEvent, Manager, State};

struct SavedHost {
    path: PathBuf,
}

fn saved_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|d| d.join("host-url.txt"))
}

#[tauri::command]
fn get_saved_url(state: State<'_, SavedHost>) -> Option<String> {
    std::fs::read_to_string(&state.path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

#[tauri::command]
fn set_saved_url(state: State<'_, SavedHost>, url: String) -> Result<(), String> {
    if let Some(parent) = state.path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::write(&state.path, url.trim()).map_err(|e| e.to_string())
}

/// Best-effort reachability check used before auto-connecting to the saved
/// host, so a dead saved address lands back on the prompt page (where the
/// user can fix it) instead of trapping the webview on an error page.
#[tauri::command]
fn check_url(url: String) -> bool {
    reachable(&url)
}

#[tauri::command]
fn start_local_server(app: tauri::AppHandle) -> Result<String, String> {
    local_server::start(&app)
}

fn reachable(url: &str) -> bool {
    let Some(rest) = url.split("://").nth(1) else {
        return false;
    };
    let authority = rest.split('/').next().unwrap_or("");
    let Some((host, port)) = authority.rsplit_once(':') else {
        return false;
    };
    let Ok(port) = port.parse::<u16>() else {
        return false;
    };
    use std::net::ToSocketAddrs;
    let Ok(mut addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    match addrs.next() {
        Some(addr) => TcpStream::connect_timeout(&addr, Duration::from_millis(700)).is_ok(),
        None => false,
    }
}

mod local_server;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Recovery from a dead host reached by manual entry: if a remote page
    // finishes loading but nothing answers on its host:port (WebKit shows a
    // bare error page with no way back), navigate back to the connect page.
    let connect_url: Arc<Mutex<Option<tauri::Url>>> = Arc::new(Mutex::new(None));

    tauri::Builder::default()
        .setup(|app| {
            if let Some(path) = saved_path(app.handle()) {
                app.manage(SavedHost { path });
            }
            Ok(())
        })
        .on_page_load(move |webview, payload| {
            let url = payload.url().clone();
            match payload.event() {
                PageLoadEvent::Finished => {
                    if url.path().ends_with("discovery.html") {
                        if let Ok(mut g) = connect_url.lock() {
                            *g = Some(url.clone());
                        }
                    } else if url.scheme() == "http" || url.scheme() == "https" {
                        let connect_page = connect_url.lock().ok().and_then(|g| g.clone());
                        let target_url = url.to_string();
                        let webview = webview.clone();
                        std::thread::spawn(move || {
                            if !reachable(&target_url) {
                                eprintln!("host {target_url} unreachable, returning to connect page");
                                if let Some(mut d) = connect_page {
                                    d.set_query(Some("error=connect"));
                                    let _ = webview.navigate(d);
                                }
                            }
                        });
                    }
                }
                PageLoadEvent::Started => {}
            }
        })
        .manage(local_server::LocalServer(std::sync::Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            get_saved_url,
            set_saved_url,
            check_url,
            start_local_server
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|handle, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                if let Some(state) = handle.try_state::<local_server::LocalServer>() {
                    if let Ok(mut guard) = state.0.lock() {
                        if let Some((child, _)) = guard.as_mut() {
                            let _ = child.kill();
                        }
                    }
                }
            }
        });
}
