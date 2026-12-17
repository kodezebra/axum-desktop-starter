use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{anyhow, Context};
use app_core::{identity, AppPaths, Services};
use tokio::net::TcpListener;
use tokio::sync::Notify;
use tracing::info;

use crate::{api, logging, platform, web};

struct Args {
    data_dir: Option<PathBuf>,
    port: Option<u16>,
    no_browser: bool,
    lan: bool,
}

fn parse_args() -> anyhow::Result<Args> {
    let mut args = Args {
        data_dir: None,
        port: None,
        no_browser: false,
        lan: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--no-browser" => args.no_browser = true,
            "--lan" => args.lan = true,
            "--data-dir" => {
                args.data_dir = Some(PathBuf::from(it.next().context("--data-dir needs a value")?))
            }
            "--port" => {
                let value = it.next().context("--port needs a value")?;
                args.port = Some(value.parse().context("--port must be a number")?);
            }
            "--help" | "-h" => {
                println!("Usage: app-server [--port N] [--data-dir PATH] [--no-browser] [--lan]");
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

    let _log_guard = logging::init(&paths.log_dir())?;

    let _lock = match platform::try_lock(&paths)? {
        Some(guard) => guard,
        None => {
            if platform::reopen_existing(&paths) {
                info!("{} is already running; opened it in your browser", identity::APP_NAME);
            } else {
                info!("{} is already running", identity::APP_NAME);
            }
            return Ok(());
        }
    };

    let services = Arc::new(Services::new(&paths).context("open database")?);
    let host_id = paths.host_id().context("read host id")?;
    let lan_hostname = crate::network::mdns::lan_hostname(&host_id);
    let bind_ip: &str = if args.lan { "0.0.0.0" } else { "127.0.0.1" };
    let preferred = args.port.unwrap_or(identity::DEFAULT_PORT);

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

    // LAN is opt-in. Discovery only announces the host; it grants no access.
    let _mdns_daemon = if args.lan {
        match crate::network::mdns::advertise(&host_id, &lan_hostname, port) {
            Ok(daemon) => {
                info!("advertising on LAN as {lan_hostname}:{port} (discovery only, no auth granted)");
                Some(daemon)
            }
            Err(e) => {
                tracing::warn!("mDNS advertise failed, LAN clients must use the IP manually: {e:#}");
                None
            }
        }
    } else {
        None
    };

    let shutdown = Arc::new(Notify::new());
    let state = api::AppState {
        services,
        shutdown: shutdown.clone(),
        lan: args.lan,
        lan_hostname: lan_hostname.clone(),
    };
    let app = axum::Router::new()
        .merge(api::router(state))
        .fallback(web::serve);

    let _local: SocketAddr = listener.local_addr()?;
    let url = format!("http://127.0.0.1:{port}");
    info!("{APP_NAME} listening on {url}", APP_NAME = identity::APP_NAME);

    if !args.no_browser && webbrowser::open(&url).is_err() {
        info!("open this URL in your browser: {url}");
    }

    let result = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => {}
                _ = shutdown.notified() => {}
            }
        })
        .await;

    platform::remove_runtime(&paths);
    result.map_err(anyhow::Error::from)
}
