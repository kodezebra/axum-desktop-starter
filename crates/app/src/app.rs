use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::{anyhow, Context};
use app_core::{identity, AppPaths, Services};
use tokio::net::TcpListener;
use tokio::sync::watch;
use tracing::info;

use crate::{api, logging, platform, web};

struct Args {
    data_dir: Option<PathBuf>,
    port: Option<u16>,
    no_browser: bool,
    lan: bool,
    no_lan: bool,
    local_mode: bool,
    restart_child: bool,
}

fn parse_args() -> anyhow::Result<Args> {
    let mut args = Args {
        data_dir: None,
        port: None,
        no_browser: false,
        lan: false,
        no_lan: false,
        local_mode: false,
        restart_child: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--no-browser" => args.no_browser = true,
            "--lan" => args.lan = true,
            "--no-lan" => args.no_lan = true,
            "--offline-local" => args.local_mode = true,
            "--restart-child" => args.restart_child = true,
            "--data-dir" => {
                args.data_dir = Some(PathBuf::from(
                    it.next().context("--data-dir needs a value")?,
                ))
            }
            "--port" => {
                let value = it.next().context("--port needs a value")?;
                args.port = Some(value.parse().context("--port must be a number")?);
            }
            "--help" | "-h" => {
                println!("Usage: app-server [--port N] [--data-dir PATH] [--no-browser] [--lan] [--no-lan] [--offline-local]");
                std::process::exit(0);
            }
            other => return Err(anyhow!("unknown argument: {other}")),
        }
    }
    Ok(args)
}

pub async fn run() -> anyhow::Result<()> {
    let args = parse_args()?;
    let paths = match &args.data_dir {
        Some(dir) => AppPaths::with_data_dir(dir.clone())?,
        None => AppPaths::resolve()?,
    };

    let file_config = paths.load_file_config().context("load config.json")?;
    let _log_guard = logging::init(&paths.log_dir(), &file_config.log_level)?;

    // `--lan` is sticky: remember it in config.json so later plain launches
    // (Start-menu shortcut, autostart) stay in LAN mode. `--no-lan` remains
    // a per-run override and does not rewrite the saved setting.
    if args.lan && !file_config.lan {
        let mut enabled = file_config.clone();
        enabled.lan = true;
        if let Err(e) = paths.save_file_config(&enabled) {
            tracing::warn!("could not save LAN mode to config.json: {e:#}");
        }
    }

    // A restart replacement waits for the old process to release the lock.
    let mut lock_opt = platform::try_lock(&paths)?;
    if lock_opt.is_none() && args.restart_child {
        for _ in 0..50 {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            lock_opt = platform::try_lock(&paths)?;
            if lock_opt.is_some() {
                break;
            }
        }
    }
    let _lock = match lock_opt {
        Some(guard) => guard,
        None => {
            if platform::reopen_existing(&paths) {
                info!(
                    "{} is already running; opened it in your browser",
                    identity::APP_NAME
                );
            } else {
                info!("{} is already running", identity::APP_NAME);
            }
            return Ok(());
        }
    };

    // Apply a staged restore (if any) before opening the database: back up
    // the current file, drop stale WAL sidecars, swap the pending file in.
    // Rename the legacy database file first so the restore lands on the
    // same file the app opens.
    app_core::db::migrate_db_filename(&paths).context("rename database file")?;
    let pending = paths.data_dir.join("restore-pending.db");
    if pending.exists() {
        let backups = paths.data_dir.join("backups");
        std::fs::create_dir_all(&backups)?;
        let current = paths.db_path();
        if current.exists() {
            let dest = backups.join(format!("pre-restore-{}.db", app_core::db::now_ms()));
            std::fs::copy(&current, &dest).context("back up before restore")?;
        }
        for suffix in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", current.display()));
        }
        std::fs::rename(&pending, &current).context("apply staged restore")?;
        info!("applied staged database restore");
    }

    let services = Arc::new(Services::new(&paths).context("open database")?);
    let host_id = paths.host_id().context("read host id")?;
    let short: String = host_id.chars().take(6).collect();
    let lan_hostname = format!("{}-{short}.local.", identity::APP_SLUG);
    let lan_enabled = if args.no_lan {
        false
    } else if args.lan {
        true
    } else {
        file_config.lan
    };
    let bind_ip: &str = if lan_enabled { "0.0.0.0" } else { "127.0.0.1" };
    let preferred = args.port.unwrap_or(file_config.port);

    let mut last_err = None;
    let mut listener = None;
    let mut port = preferred;
    for candidate in preferred..preferred.saturating_add(20) {
        match TcpListener::bind((bind_ip, candidate)).await {
            Ok(l) => {
                listener = Some(l);
                port = candidate;
                break;
            }
            Err(e) => last_err = Some(e),
        }
    }
    let listener = listener.ok_or_else(|| {
        anyhow!("no free loopback port in {preferred}..{}", preferred + 20)
            .context(last_err.map(|e| e.to_string()).unwrap_or_default())
    })?;

    platform::write_runtime(&paths, port)?;

    // LAN is opt-in (trusted networks only; pairing/auth is a later phase).
    // Clients connect by entering this host's address once in the desktop
    // shell or browser; the shell remembers it.
    if lan_enabled {
        info!(
            "LAN mode on: http://{lan_hostname}:{port} (also reachable on this machine's LAN IP)"
        );
    }

    tokio::spawn(auto_backup_loop(services.clone(), paths.data_dir.clone()));

    let (shutdown, _shutdown_rx) = watch::channel(false);
    let (events, _events_rx) = tokio::sync::broadcast::channel(256);
    let state = api::AppState {
        clinic: services.clinic.clone(),
        services,
        shutdown: shutdown.clone(),
        lan: lan_enabled,
        lan_hostname: lan_hostname.clone(),
        events,
        seq: Arc::new(std::sync::atomic::AtomicU64::new(0)),
        paths: paths.clone(),
        port,
        started: std::time::Instant::now(),
        local_mode: args.local_mode,
        restart_exe: std::env::current_exe().ok(),
        restart_args: std::env::args().skip(1).collect(),
        host_id: host_id.clone(),
    };
    // Gzip for JSON + static assets (the embedded JS/CSS is ~3.5x
    // smaller compressed over LAN/Wi-Fi). tower-http's default
    // predicate skips text/event-stream, so SSE stays unbuffered.
    let app = axum::Router::new()
        .merge(api::router(state))
        .fallback(web::serve)
        .layer(tower_http::compression::CompressionLayer::new());

    let _local: SocketAddr = listener.local_addr()?;
    let url = format!("http://127.0.0.1:{port}");
    info!(
        "{APP_NAME} listening on {url}",
        APP_NAME = identity::APP_NAME
    );

    if !args.no_browser && webbrowser::open(&url).is_err() {
        info!("open this URL in your browser: {url}");
    }

    let mut shutdown_rx = shutdown.subscribe();
    let mut outer_shutdown_rx = shutdown.subscribe();
    let mut server = tokio::spawn(async move {
        axum::serve(
            listener,
            app.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = shutdown_rx.changed() => {}
            }
        })
        .await
    });

    // Wait for the server to finish on its own, or for a shutdown signal.
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        _ = outer_shutdown_rx.changed() => {}
        r = &mut server => {
            platform::remove_runtime(&paths);
            return match r {
                Ok(result) => result.map_err(anyhow::Error::from),
                Err(e) => Err(e.into()),
            };
        }
    }

    // Shutdown was requested (Ctrl+C or the quit/restart endpoints). Give
    // in-flight requests a bounded grace period; a second Ctrl+C or the
    // timeout forces exit instead of hanging on a stuck connection.
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            platform::remove_runtime(&paths);
            std::process::exit(130);
        }
        outcome = tokio::time::timeout(std::time::Duration::from_secs(10), &mut server) => {
            platform::remove_runtime(&paths);
            match outcome {
                Ok(Ok(result)) => result.map_err(anyhow::Error::from),
                Ok(Err(e)) => Err(e.into()),
                Err(_) => {
                    info!("graceful shutdown timed out; exiting anyway");
                    std::process::exit(0);
                }
            }
        }
    }
}

/// Daily verified backup (and one at startup when the newest is over a day
/// old), keeping the newest 7 backup files. Integrity of the host database
/// outranks convenience: no other scheduled work exists.
async fn auto_backup_loop(services: Arc<Services>, data_dir: PathBuf) {
    // Grace period after startup: the daily VACUUM INTO holds the DB lock,
    // and running it in the first seconds makes the server look hung while
    // the first pages load.
    tokio::time::sleep(std::time::Duration::from_secs(30)).await;
    loop {
        let services = services.clone();
        let dir = data_dir.clone();
        let outcome = tokio::task::spawn_blocking(move || backup_once(&services, &dir)).await;
        match outcome {
            Ok(Ok(())) => {}
            Ok(Err(e)) => tracing::warn!("auto-backup failed: {e:#}"),
            Err(e) => tracing::warn!("auto-backup task failed: {e}"),
        }
        tokio::time::sleep(std::time::Duration::from_secs(24 * 60 * 60)).await;
    }
}

fn backup_once(services: &Services, data_dir: &Path) -> anyhow::Result<()> {
    let backups = data_dir.join("backups");
    std::fs::create_dir_all(&backups)?;
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    let newest_age = backup_files(&backups)
        .iter()
        .filter_map(|p| std::fs::metadata(p).ok().and_then(|m| m.modified().ok()))
        .map(|t| t.elapsed().unwrap_or_default())
        .min();
    if newest_age.is_none_or(|age| age > day) {
        let dest = backups.join(format!("auto-{}.db", app_core::db::now_ms()));
        services.backup_to(dest)?;
        info!("auto-backup written");
    }
    prune_backups(&backups, 7);
    Ok(())
}

fn backup_files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "db"))
        .collect()
}

fn prune_backups(dir: &Path, keep: usize) {
    let mut files: Vec<(std::time::SystemTime, PathBuf)> = backup_files(dir)
        .into_iter()
        .filter_map(|p| {
            let modified = std::fs::metadata(&p).ok()?.modified().ok()?;
            Some((modified, p))
        })
        .collect();
    files.sort_by_key(|f| std::cmp::Reverse(f.0));
    for (_, path) in files.into_iter().skip(keep) {
        let _ = std::fs::remove_file(path);
    }
}
