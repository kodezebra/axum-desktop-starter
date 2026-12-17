use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::anyhow;
use app_core::domain::{ImportPayload, NewNote, UpdateNote};
use app_core::{CoreError, Services};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::sse::{Event, KeepAlive, Sse},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, Notify};
use tokio_stream::wrappers::ReceiverStream;
use tracing::warn;

/// One realtime change notification. Clients treat events as hints and
/// refetch state; `seq` lets them detect gaps after a dropped connection.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeEvent {
    pub seq: u64,
    pub entity: String,
    pub id: String,
    pub action: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub room_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
}

#[derive(Clone)]
pub struct AppState {
    pub services: Arc<Services>,
    pub shutdown: Arc<Notify>,
    pub lan: bool,
    pub lan_hostname: String,
    pub events: broadcast::Sender<ChangeEvent>,
    pub seq: Arc<AtomicU64>,
    pub paths: app_core::AppPaths,
    pub port: u16,
    pub started: std::time::Instant,
    pub local_mode: bool,
}

fn publish(state: &AppState, entity: &str, id: &str, action: &str, room_id: Option<String>) {
    let seq = state.seq.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = state.events.send(ChangeEvent {
        seq,
        entity: entity.to_string(),
        id: id.to_string(),
        action: action.to_string(),
        room_id,
        assignee: None,
    });
}

pub fn router(state: AppState) -> Router {
    let middleware_state = state.clone();
    Router::new()
        .route("/api/health", get(health))
        .route("/api/notes", get(list_notes).post(create_note))
        .route("/api/notes/{id}", get(get_note).put(update_note).delete(delete_note))
        .route("/api/events", get(events))
        .route("/api/diagnostics", get(diagnostics))
        .route("/api/diagnostics/logs", get(log_tail))
        .route("/api/backup", get(backup))
        .route("/api/export", get(export_notes))
        .route(
            "/api/import/preview",
            post(import_preview).layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route(
            "/api/import/apply",
            post(import_apply).layer(axum::extract::DefaultBodyLimit::max(16 * 1024 * 1024)),
        )
        .route(
            "/api/restore",
            post(restore).layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route("/api/system/quit", post(quit))
        .layer(middleware::from_fn_with_state(middleware_state, check_host))
        .layer(middleware::from_fn(request_id))
        .with_state(state)
}

fn host_without_port(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[') {
        // IPv6 literal: [::1]:8899
        match rest.find(']') {
            Some(end) => &rest[..end],
            None => host,
        }
    } else {
        host.split(':').next().unwrap_or(host)
    }
}

fn is_loopback_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn is_private_ip_literal(host: &str) -> bool {
    host.parse::<std::net::Ipv4Addr>()
        .map(|ip| ip.is_private())
        .unwrap_or(false)
}

async fn request_id(request: axum::extract::Request, next: Next) -> Response {
    let id = request
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let mut response = next.run(request).await;
    if let Ok(value) = id.parse() {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

async fn check_host(
    State(state): State<AppState>,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: Next,
) -> Response {
    // Loopback bind alone does not stop DNS-rebinding from a malicious site:
    // only accept our own loopback names, plus (in opt-in LAN mode) our
    // advertised .local name and private-IP literals. Mutations additionally
    // require any Origin header to match the Host.
    let host_header = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let host = host_without_port(host_header);
    let advertised = state.lan_hostname.trim_end_matches('.');
    let ok = is_loopback_host(host)
        || (state.lan && (host == advertised || is_private_ip_literal(host)));
    if !ok {
        warn!("rejected request with unexpected Host header: {host_header}");
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "unexpected host" })),
        )
            .into_response();
    }

    let method = request.method();
    if !matches!(method, &axum::http::Method::GET | &axum::http::Method::HEAD | &axum::http::Method::OPTIONS) {
        if let Some(origin) = headers
            .get(axum::http::header::ORIGIN)
            .and_then(|v| v.to_str().ok())
        {
            let origin_host = origin
                .split("://")
                .nth(1)
                .unwrap_or(origin)
                .split('/')
                .next()
                .unwrap_or("");
            if origin_host != host_header {
                warn!("rejected cross-origin mutation: origin {origin} host {host_header}");
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "unexpected origin" })),
                )
                    .into_response();
            }
        }
    }
    next.run(request).await
}

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "appName": app_core::identity::APP_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "mode": if state.local_mode { "local" } else { "host" },
    }))
}

#[derive(Deserialize)]
pub struct SearchQuery {
    pub search: Option<String>,
}

async fn list_notes(
    State(state): State<AppState>,
    Query(query): Query<SearchQuery>,
) -> Result<impl IntoResponse, ApiError> {
    let search = query.search;
    let notes = tokio::task::spawn_blocking(move || state.services.list_notes(search))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(notes))
}

async fn create_note(
    State(state): State<AppState>,
    Json(input): Json<NewNote>,
) -> Result<impl IntoResponse, ApiError> {
    let services = state.services.clone();
    let created = tokio::task::spawn_blocking(move || services.create_note(input))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    publish(&state, "note", &created.id, "created", None);
    Ok((StatusCode::CREATED, Json(created)))
}

async fn get_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let note = tokio::task::spawn_blocking(move || state.services.get_note(id))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(note))
}

async fn update_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(input): Json<UpdateNote>,
) -> Result<impl IntoResponse, ApiError> {
    let services = state.services.clone();
    let updated = tokio::task::spawn_blocking(move || services.update_note(id, input))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    publish(&state, "note", &updated.id, "updated", None);
    Ok(Json(updated))
}

async fn delete_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    let event_id = id.clone();
    let services = state.services.clone();
    tokio::task::spawn_blocking(move || services.delete_note(id))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    publish(&state, "note", &event_id, "deleted", None);
    Ok(StatusCode::NO_CONTENT)
}

/// Server-Sent Events stream of change notifications. Clients reconnect
/// automatically (EventSource) and refetch state on `resync` or any doubt.
async fn events(
    State(state): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, std::convert::Infallible>>> {
    let mut rx = state.events.subscribe();
    let (tx, rx_stream) = tokio::sync::mpsc::channel(64);
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    let data = serde_json::to_string(&event).unwrap_or_default();
                    if tx.send(Ok(Event::default().data(data))).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    let resync =
                        r#"{"seq":0,"entity":"*","id":"","action":"resync"}"#.to_string();
                    if tx.send(Ok(Event::default().data(resync))).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
    Sse::new(ReceiverStream::new(rx_stream))
        .keep_alive(KeepAlive::new().interval(std::time::Duration::from_secs(20)).text("ping"))
}

async fn diagnostics(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, ApiError> {
    let services = state.services.clone();
    let (note_count, integrity) = tokio::task::spawn_blocking(move || {
        Ok::<_, CoreError>((services.note_count()?, services.integrity_check()?))
    })
    .await
    .map_err(|e| ApiError(anyhow!(e)))??;
    let db_path = state.paths.db_path();
    let db_size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    Ok(Json(serde_json::json!({
        "appName": app_core::identity::APP_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "port": state.port,
        "lan": state.lan,
        "lanHostname": state.lan_hostname,
        "dataDir": state.paths.data_dir.to_string_lossy(),
        "dbPath": db_path.to_string_lossy(),
        "dbSizeBytes": db_size,
        "noteCount": note_count,
        "integrity": integrity,
        "uptimeSecs": state.started.elapsed().as_secs(),
    })))
}

#[derive(Deserialize)]
pub struct LogsQuery {
    pub n: Option<usize>,
}

async fn log_tail(
    State(state): State<AppState>,
    Query(query): Query<LogsQuery>,
) -> impl IntoResponse {
    let n = query.n.unwrap_or(200).clamp(1, 1000);
    let path = state.paths.log_dir().join("app.log");
    let text = tokio::task::spawn_blocking(move || {
        let content = std::fs::read_to_string(&path).unwrap_or_default();
        let lines: Vec<&str> = content.lines().collect();
        let start = lines.len().saturating_sub(n);
        lines[start..].join("\n")
    })
    .await
    .unwrap_or_default();
    (
        StatusCode::OK,
        [(axum::http::header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        text,
    )
}

async fn backup(State(state): State<AppState>) -> Result<Response, ApiError> {
    let dest = state
        .paths
        .data_dir
        .join("backups")
        .join(format!("manual-{}.db", app_core::db::now_ms()));
    let services = state.services.clone();
    let dest_for_job = dest.clone();
    tokio::task::spawn_blocking(move || services.backup_to(dest_for_job))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    let bytes = match tokio::task::spawn_blocking(move || std::fs::read(&dest)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => return Err(ApiError(anyhow!(e))),
        Err(e) => return Err(ApiError(anyhow!(e))),
    };
    let filename = format!("app-backup-{}.db", app_core::db::now_ms());
    Ok((
        StatusCode::OK,
        [
            (axum::http::header::CONTENT_TYPE, "application/octet-stream"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                &format!("attachment; filename=\"{filename}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn export_notes(
    State(state): State<AppState>,
) -> Result<impl IntoResponse, ApiError> {
    let services = state.services.clone();
    let notes = tokio::task::spawn_blocking(move || services.list_notes(None))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    let services = state.services.clone();
    let deleted = tokio::task::spawn_blocking(move || services.list_tombstones())
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    let payload = serde_json::json!({
        "exportedAt": app_core::db::now_ms(),
        "app": app_core::identity::APP_NAME,
        "notes": notes,
        "deleted": deleted,
    });
    let bytes = serde_json::to_vec(&payload).map_err(|e| ApiError(anyhow!(e)))?;
    let filename = format!("notes-export-{}.json", app_core::db::now_ms());
    Ok((
        StatusCode::OK,
        [
            (axum::http::header::CONTENT_TYPE, "application/json"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                &format!("attachment; filename=\"{filename}\""),
            ),
        ],
        bytes,
    )
        .into_response())
}

async fn import_preview(
    State(state): State<AppState>,
    Json(payload): Json<ImportPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let services = state.services.clone();
    let preview = tokio::task::spawn_blocking(move || services.preview_import(payload))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(preview))
}

/// Apply a previously previewed import. Backs up first, always.
async fn import_apply(
    State(state): State<AppState>,
    Json(payload): Json<ImportPayload>,
) -> Result<impl IntoResponse, ApiError> {
    let backup_dest = state
        .paths
        .data_dir
        .join("backups")
        .join(format!("pre-import-{}.db", app_core::db::now_ms()));
    let services = state.services.clone();
    tokio::task::spawn_blocking(move || services.backup_to(backup_dest))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;

    let services = state.services.clone();
    let report = tokio::task::spawn_blocking(move || services.apply_import(payload))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    publish(&state, "*", "", "resync", None);
    Ok(Json(report))
}

/// Stage an uploaded database file. It takes effect on the next start
/// (this process shuts down; the pending file replaces app.db before the
/// new process opens it, after the current file is backed up).
async fn restore(
    State(state): State<AppState>,
    body: axum::body::Bytes,
) -> Result<impl IntoResponse, ApiError> {
    const SQLITE_HEADER: &[u8] = b"SQLite format 3\0";
    if !body.starts_with(SQLITE_HEADER) {
        return Err(ApiError(anyhow!(CoreError::InvalidInput(
            "not a SQLite database file".into()
        ))));
    }
    // Verify before staging: a corrupt upload must never become the database.
    let check_path = state.paths.data_dir.join("restore-upload-check.db");
    let write_path = check_path.clone();
    tokio::task::spawn_blocking(move || std::fs::write(&write_path, &body))
        .await
        .map_err(|e| ApiError(anyhow!(e)))?
        .map_err(|e| ApiError(anyhow!(e)))?;
    let verify_path = check_path.clone();
    let verdict = tokio::task::spawn_blocking(move || Services::verify_db_file(&verify_path)).await;
    match verdict {
        Ok(Ok(result)) if result == "ok" => {}
        Ok(Ok(result)) => {
            let _ = std::fs::remove_file(&check_path);
            return Err(ApiError(anyhow!(CoreError::InvalidInput(format!(
                "backup failed integrity check: {result}"
            )))));
        }
        Ok(Err(e)) => {
            let _ = std::fs::remove_file(&check_path);
            return Err(ApiError(anyhow!(CoreError::InvalidInput(format!(
                "backup failed integrity check: {e}"
            )))));
        }
        Err(e) => {
            let _ = std::fs::remove_file(&check_path);
            return Err(ApiError(anyhow!(e)));
        }
    }
    let dest = state.paths.data_dir.join("restore-pending.db");
    std::fs::rename(&check_path, &dest).map_err(|e| ApiError(anyhow!(e)))?;
    state.shutdown.notify_one();
    Ok(Json(serde_json::json!({
        "status": "staged",
        "message": "Restore staged. The server is restarting; reopen it in a few seconds."
    })))
}

async fn quit(State(state): State<AppState>) -> impl IntoResponse {
    state.shutdown.notify_one();
    Json(serde_json::json!({ "status": "shutting down" }))
}

struct ApiError(anyhow::Error);

impl From<CoreError> for ApiError {
    fn from(e: CoreError) -> Self {
        Self(anyhow!(e))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let err = self.0;
        if let Some(core) = err.downcast_ref::<CoreError>() {
            let (status, message) = match core {
                CoreError::NotFound(_) => (StatusCode::NOT_FOUND, "not found"),
                CoreError::Conflict(m) => (StatusCode::CONFLICT, m.as_str()),
                CoreError::InvalidInput(m) => (StatusCode::BAD_REQUEST, m.as_str()),
                _ => (StatusCode::INTERNAL_SERVER_ERROR, "internal error"),
            };
            if status == StatusCode::INTERNAL_SERVER_ERROR {
                tracing::error!("internal error: {err:#}");
            }
            return (status, Json(serde_json::json!({ "error": message }))).into_response();
        }
        tracing::error!("internal error: {err:#}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "internal error" })),
        )
            .into_response()
    }
}
