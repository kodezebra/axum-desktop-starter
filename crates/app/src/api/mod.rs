//! HTTP layer: clinic REST endpoints (`/api/v1/*`, handlers fashioned
//! from the Desktop egui product's Axum routes onto this server's
//! state) plus the template's operational endpoints (health, SSE
//! events, diagnostics, backup/restore, quit/restart).
//!
//! Auth: one app-user session (Desktop clinic users: fixed roles,
//! PIN/password). Transport is an HttpOnly cookie, with the
//! `x-app-session` header accepted for API clients. There is no
//! device-pairing layer.

pub mod accounts;
pub mod billing;
pub mod laboratory;
pub mod patients;
pub mod payroll;
pub mod pharmacy;
pub mod references;
pub mod staff;
pub mod users;
pub mod visits;

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use app_core::domain::users::{role_can, role_label, CurrentUser};
use app_core::{AppError, AppPaths, ClinicServices, Services};
use axum::{
    extract::{Extension, Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::sse::{Event, KeepAlive, Sse},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Serialize;
use tokio::sync::{broadcast, watch};
use tokio_stream::wrappers::ReceiverStream;
use tracing::{debug, warn};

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
}

#[derive(Clone)]
pub struct AppState {
    pub services: Arc<Services>,
    pub clinic: ClinicServices,
    /// Set to `true` to begin shutdown. A `watch` (not `Notify`) so every
    /// waiter — graceful shutdown and each SSE stream task — observes it.
    pub shutdown: watch::Sender<bool>,
    pub lan: bool,
    pub lan_hostname: String,
    pub events: broadcast::Sender<ChangeEvent>,
    pub seq: Arc<AtomicU64>,
    pub paths: AppPaths,
    pub port: u16,
    pub started: std::time::Instant,
    pub local_mode: bool,
    pub restart_exe: Option<std::path::PathBuf>,
    pub restart_args: Vec<String>,
    pub host_id: String,
}

pub fn publish(state: &AppState, entity: &str, id: &str, action: &str) {
    let seq = state.seq.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = state.events.send(ChangeEvent {
        seq,
        entity: entity.to_string(),
        id: id.to_string(),
        action: action.to_string(),
        room_id: None,
    });
}

/// API error wrapper: maps core errors to HTTP responses here, in the
/// server crate, so `app-core` stays HTTP-agnostic.
pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(e: AppError) -> Self {
        Self(e)
    }
}

impl From<std::io::Error> for ApiError {
    fn from(e: std::io::Error) -> Self {
        Self(AppError::Io(e))
    }
}

pub type ApiResult<T> = std::result::Result<T, ApiError>;

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match &self.0 {
            AppError::Validation(m) => (StatusCode::BAD_REQUEST, m.as_str()),
            AppError::Forbidden(m) => (StatusCode::FORBIDDEN, m.as_str()),
            AppError::Unauthorized(m) => (StatusCode::UNAUTHORIZED, m.as_str()),
            AppError::NotFound(_) => (StatusCode::NOT_FOUND, "not found"),
            AppError::Conflict(m) => (StatusCode::CONFLICT, m.as_str()),
            AppError::TooManyRequests(m) => (StatusCode::TOO_MANY_REQUESTS, m.as_str()),
            AppError::Db(_) | AppError::Io(_) => {
                tracing::error!("internal error: {}", self.0);
                (StatusCode::INTERNAL_SERVER_ERROR, "internal error")
            }
        };
        (status, Json(serde_json::json!({ "error": message }))).into_response()
    }
}

fn join_err(e: tokio::task::JoinError) -> ApiError {
    ApiError(AppError::Io(std::io::Error::other(format!("{e}"))))
}

/// Run synchronous clinic service work on a blocking thread. Handlers are
/// `async`; calling services inline pins Tokio workers on the DB mutex
/// whenever the database is busy (backup, integrity check, slow query),
/// starving timers, shutdown and new connections. Queueing on the blocking
/// pool keeps the runtime responsive while requests wait for the lock.
/// Admission bound for `blocking()` work: past this many concurrent
/// service calls, requests fail fast (429 after a short wait) instead
/// of queueing unboundedly on the DB mutex — a queued pile-up only
/// makes every request slower, including the ones that would have
/// been quick. The permit is held for the whole blocking call.
fn blocking_semaphore() -> &'static tokio::sync::Semaphore {
    static SEMAPHORE: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    SEMAPHORE.get_or_init(|| tokio::sync::Semaphore::new(64))
}

pub async fn blocking<T>(
    clinic: ClinicServices,
    f: impl FnOnce(ClinicServices) -> Result<T, AppError> + Send + 'static,
) -> ApiResult<T>
where
    T: Send + 'static,
{
    let _permit = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        blocking_semaphore().acquire(),
    )
    .await
    .map_err(|_| {
        ApiError(AppError::too_many_requests(
            "server busy — please retry in a moment",
        ))
    })?
    .map_err(|_| {
        ApiError(AppError::too_many_requests(
            "server busy — please retry in a moment",
        ))
    })?;
    Ok(tokio::task::spawn_blocking(move || f(clinic))
        .await
        .map_err(join_err)??)
}

pub(crate) fn idempotency_key(headers: &HeaderMap) -> Option<String> {
    headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Session token from the `session=` cookie (browser/SSE) or the
/// `x-app-session` header (API clients).
pub fn token_from(headers: &HeaderMap) -> Option<String> {
    if let Some(cookie) = headers
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
    {
        for part in cookie.split(';') {
            if let Some(tok) = part.trim().strip_prefix("session=") {
                if !tok.is_empty() {
                    return Some(tok.to_string());
                }
            }
        }
    }
    headers
        .get("x-app-session")
        .and_then(|v| v.to_str().ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

pub fn session_token(headers: &HeaderMap) -> ApiResult<String> {
    token_from(headers).ok_or_else(|| {
        ApiError(AppError::forbidden(
            "session expired or invalid — please log in again",
        ))
    })
}

pub fn session_cookie_header(token: &str, max_age: u32) -> axum::http::HeaderValue {
    axum::http::HeaderValue::from_str(&format!(
        "session={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}"
    ))
    .unwrap_or_else(|_| axum::http::HeaderValue::from_static("session="))
}

/// Paths that never need a session: health, login/bootstrap themselves,
/// and the public user picker used by the login screen.
fn is_open_path(path: &str) -> bool {
    matches!(
        path,
        "/api/health"
            | "/api/v1/health"
            | "/api/v1/auth/status"
            | "/api/v1/auth/users"
            | "/api/v1/auth/login"
            | "/api/v1/auth/bootstrap-admin"
    )
}

/// Workspace areas for a product path (first segment after /api/v1).
/// Server-side enforcement of the fixed role matrix (`role_can`).
/// Most paths belong to exactly one area; listing medicines is
/// shared because the consultation prescription picker loads the
/// same catalogue the pharmacy desk manages (creating medicines,
/// receiving stock and dispensing stay pharmacy-only).
fn areas_for_path(path: &str, method: &axum::http::Method) -> Option<&'static [&'static str]> {
    if path == "/api/v1/medicines" && *method == axum::http::Method::GET {
        return Some(&["pharmacy", "consultation"]);
    }
    if path.contains("/lab-results") {
        return Some(&["laboratory"]);
    }
    if path.contains("uncharged-charges") {
        return Some(&["billing"]);
    }
    if path.contains("cancel-pending-charge") {
        return Some(&["billing"]);
    }
    // Read-only visit-bill pill: clinical desks may look, never collect.
    if path.starts_with("/api/v1/encounters/") && path.ends_with("/bill") {
        return Some(&["consultation", "laboratory", "pharmacy", "billing"]);
    }
    if path.ends_with("/invoice") {
        return Some(&["billing"]);
    }
    let segment = path.strip_prefix("/api/v1/")?.split('/').next()?;
    Some(match segment {
        "patients" => &["patients"][..],
        "appointments" | "queue" => &["queue"][..],
        "encounters" | "clinical-notes" | "diagnoses" => &["consultation"][..],
        "medicines" | "prescriptions" | "stock-batches" | "stock-receipts" => &["pharmacy"][..],
        "lab-tests" | "lab-orders" => &["laboratory"][..],
        "invoices" | "payments" => &["billing"][..],
        "accounts" => &["accounts"][..],
        "staff" => &["staff"][..],
        "payroll" => &["payroll"][..],
        "users" => &["users"][..],
        _ => return None,
    })
}

fn role_allowed(role: &str, path: &str, method: &axum::http::Method) -> bool {
    match areas_for_path(path, method) {
        Some(areas) => areas.iter().any(|a| role_can(role, a)),
        None => true,
    }
}

pub fn router(state: AppState) -> Router {
    let middleware_state = state.clone();
    Router::new()
        .route("/api/health", get(health))
        .route("/api/v1/health", get(health_v1))
        .route("/api/events", get(events))
        .route("/api/diagnostics", get(diagnostics))
        .route("/api/diagnostics/logs", get(log_tail))
        .route("/api/backup", get(backup))
        .route(
            "/api/restore",
            post(restore).layer(axum::extract::DefaultBodyLimit::max(64 * 1024 * 1024)),
        )
        .route("/api/system/quit", post(quit))
        .route("/api/system/restart", post(restart))
        .merge(patients::routes())
        .merge(visits::routes())
        .merge(pharmacy::routes())
        .merge(billing::routes())
        .merge(laboratory::routes())
        .merge(accounts::routes())
        .merge(staff::routes())
        .merge(payroll::routes())
        .merge(users::routes())
        .merge(references::routes())
        .layer(middleware::from_fn_with_state(middleware_state, check_host))
        .layer(middleware::from_fn(request_id))
        .with_state(state)
}

fn host_without_port(host: &str) -> &str {
    if let Some(rest) = host.strip_prefix('[') {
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

async fn request_id(request: Request, next: Next) -> Response {
    let id = request
        .headers()
        .get("x-request-id")
        .and_then(|v| v.to_str().ok())
        .map(str::to_string)
        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
    let method = request.method().clone();
    let path = request.uri().path().to_string();
    let started = std::time::Instant::now();
    let mut response = next.run(request).await;
    // Timing log: slow API calls are the first signal of DB-mutex
    // contention (backup, heavy list, lock queue). Warn past 250ms.
    let elapsed_ms = started.elapsed().as_millis() as u64;
    if path.starts_with("/api/") {
        if elapsed_ms > 250 {
            warn!(method = %method, path = %path, status = %response.status(), ms = elapsed_ms, request_id = %id, "slow request");
        } else {
            debug!(method = %method, path = %path, status = %response.status(), ms = elapsed_ms, "request");
        }
    }
    if let Ok(value) = id.parse() {
        response.headers_mut().insert("x-request-id", value);
    }
    response
}

/// Host/Origin guard (DNS-rebinding + CSRF), then session + role gate.
async fn check_host(
    State(state): State<AppState>,
    headers: HeaderMap,
    mut request: Request,
    next: Next,
) -> Response {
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
    let is_mutation = !matches!(
        method,
        &axum::http::Method::GET | &axum::http::Method::HEAD | &axum::http::Method::OPTIONS
    );
    if is_mutation {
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

    let path = request.uri().path().to_string();
    if is_open_path(&path) {
        return next.run(request).await;
    }

    let Some(token) = token_from(&headers) else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    };
    let users = state.clinic.users.clone();
    let user = match tokio::task::spawn_blocking(move || users.validate_session(&token)).await {
        Ok(Ok(user)) => user,
        _ => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "unauthorized" })),
            )
                .into_response();
        }
    };
    if user.must_change
        && path != "/api/v1/auth/change-credential"
        && path != "/api/v1/auth/logout"
        && path != "/api/v1/auth/me"
    {
        return ApiError(AppError::forbidden(
            "credential change required — set a new PIN or password",
        ))
        .into_response();
    }
    if !role_allowed(&user.role, &path, method) {
        return ApiError(AppError::forbidden(format!(
            "{} role cannot access this workspace",
            role_label(&user.role)
        )))
        .into_response();
    }
    request.extensions_mut().insert(user);
    let response = next.run(request).await;
    // Entity-granular invalidation: the path segment names the
    // mutated entity, so clients can ignore resyncs that don't
    // affect what they're showing (e.g. a payment must not make
    // every consultation screen refetch its encounter detail).
    if is_mutation && path.starts_with("/api/v1/") && response.status().is_success() {
        publish(&state, entity_for_path(&path), "", "resync");
        // A triage-vitals save after the encounter started appends to
        // that encounter, so an open consultation must refetch too.
        if path.ends_with("/triage-vitals") {
            publish(&state, "encounter", "", "resync");
        }
    }
    response
}

/// Canonical entity name for a `/api/v1/...` path, used in SSE
/// resync events so clients refetch only affected screens.
fn entity_for_path(path: &str) -> &'static str {
    if path.contains("/lab-results") || path.contains("/lab-orders") {
        return if path.contains("/lab-results") {
            "lab_result"
        } else {
            "lab_order"
        };
    }
    match path
        .strip_prefix("/api/v1/")
        .and_then(|p| p.split('/').next())
    {
        Some("patients") => "patient",
        Some("appointments") => "appointment",
        Some("queue") => "queue",
        Some("encounters" | "clinical-notes" | "diagnoses" | "vitals") => "encounter",
        Some("medicines") => "medicine",
        Some("prescriptions") => "prescription",
        Some("stock-batches" | "stock-receipts") => "stock",
        Some("lab-tests") => "lab_test",
        Some("invoices") => "invoice",
        Some("accounts") => "account",
        Some("staff") => "staff",
        Some("payroll") => "payroll",
        Some("users" | "auth") => "user",
        Some("references") => "reference",
        _ => "*",
    }
}

fn require_admin(user: &CurrentUser) -> ApiResult<()> {
    if user.role != "ADMIN" {
        return Err(ApiError(AppError::forbidden("admin only")));
    }
    Ok(())
}

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "appName": app_core::identity::APP_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "mode": if state.local_mode { "local" } else { "host" },
    }))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HealthV1 {
    app_id: String,
    display_name: String,
    protocol_version: u32,
    host_id: String,
    host_name: String,
    app_version: String,
}

async fn health_v1(State(state): State<AppState>) -> Json<HealthV1> {
    Json(HealthV1 {
        app_id: "com.droryx.app".to_string(),
        display_name: app_core::identity::APP_NAME.to_string(),
        protocol_version: 1,
        host_id: state.host_id.clone(),
        host_name: state.lan_hostname.trim_end_matches('.').to_string(),
        app_version: env!("CARGO_PKG_VERSION").to_string(),
    })
}

/// SSE stream of change notifications. Clients reconnect automatically
/// (EventSource, cookie auth) and refetch state on `resync`.
async fn events(
    State(state): State<AppState>,
) -> Sse<impl tokio_stream::Stream<Item = Result<Event, std::convert::Infallible>>> {
    let mut rx = state.events.subscribe();
    let (tx, rx_stream) = tokio::sync::mpsc::channel(64);
    let mut shutdown_rx = state.shutdown.subscribe();
    tokio::spawn(async move {
        loop {
            // Break out on shutdown so the stream (and therefore axum's
            // graceful drain) can finish; otherwise this task waits on a
            // broadcast sender that only drops after drain completes.
            tokio::select! {
                _ = shutdown_rx.changed() => break,
                received = rx.recv() => match received {
                    Ok(event) => {
                        let data = serde_json::to_string(&event).unwrap_or_default();
                        if tx.send(Ok(Event::default().data(data))).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Lagged(_)) => {
                        let resync = r#"{"seq":0,"entity":"*","id":"","action":"resync"}"#.to_string();
                        if tx.send(Ok(Event::default().data(resync))).await.is_err() {
                            break;
                        }
                    }
                    Err(broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    });
    Sse::new(ReceiverStream::new(rx_stream)).keep_alive(
        KeepAlive::new()
            .interval(std::time::Duration::from_secs(20))
            .text("ping"),
    )
}

/// Preferred outbound IPv4 for the `lanUrl` hint shown to staff. A UDP
/// connect sends no packets; the kernel just picks the source address for
/// the default route. `None` when no usable (non-loopback) address exists.
fn preferred_lan_ip() -> Option<String> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("8.8.8.8:80").ok()?;
    match socket.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => {
            Some(ip.to_string())
        }
        _ => None,
    }
}

async fn diagnostics(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
) -> ApiResult<impl IntoResponse> {
    require_admin(&user)?;
    let services = state.services.clone();
    let (patient_count, integrity, reference_integrity, reference_datasets) =
        tokio::task::spawn_blocking(move || {
            Ok::<_, AppError>((
                services.clinic.patients.list(None, false)?.len(),
                services.integrity_check()?,
                services.references.integrity_check()?,
                services.references.datasets()?,
            ))
        })
        .await
        .map_err(join_err)??;
    let db_path = state.paths.db_path();
    let db_size = std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    let reference_path = state.paths.reference_db_path();
    let reference_size = std::fs::metadata(&reference_path).map(|m| m.len()).unwrap_or(0);
    Ok(Json(serde_json::json!({
        "appName": app_core::identity::APP_NAME,
        "version": env!("CARGO_PKG_VERSION"),
        "port": state.port,
        "lan": state.lan,
        "lanHostname": state.lan_hostname,
        "lanUrl": if state.lan {
            preferred_lan_ip().map(|ip| format!("http://{ip}:{}", state.port))
        } else {
            None::<String>
        },
        "mode": if state.lan { "host" } else if state.local_mode { "local" } else { "standalone" },
        "dataDir": state.paths.data_dir.to_string_lossy(),
        "dbPath": db_path.to_string_lossy(),
        "dbSizeBytes": db_size,
        "referenceDbPath": reference_path.to_string_lossy(),
        "referenceDbSizeBytes": reference_size,
        "referenceDatasets": reference_datasets,
        "patientCount": patient_count,
        "noteCount": patient_count,
        "integrity": integrity,
        "referenceIntegrity": reference_integrity,
        "uptimeSecs": state.started.elapsed().as_secs(),
    })))
}

#[derive(serde::Deserialize)]
pub struct LogsQuery {
    pub n: Option<usize>,
}

async fn log_tail(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    axum::extract::Query(query): axum::extract::Query<LogsQuery>,
) -> ApiResult<impl IntoResponse> {
    require_admin(&user)?;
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
    Ok((
        StatusCode::OK,
        [(
            axum::http::header::CONTENT_TYPE,
            "text/plain; charset=utf-8",
        )],
        text,
    ))
}

async fn backup(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
) -> ApiResult<Response> {
    require_admin(&user)?;
    let dest = state
        .paths
        .data_dir
        .join("backups")
        .join(format!("manual-{}.db", app_core::db::now_ms()));
    let services = state.services.clone();
    let dest_for_job = dest.clone();
    tokio::task::spawn_blocking(move || services.backup_to(dest_for_job))
        .await
        .map_err(join_err)??;
    let bytes = match tokio::task::spawn_blocking(move || std::fs::read(&dest)).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(e)) => return Err(ApiError(AppError::Io(e))),
        Err(e) => return Err(join_err(e)),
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

/// Stage an uploaded database file; it takes effect on next start.
async fn restore(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    body: axum::body::Bytes,
) -> ApiResult<impl IntoResponse> {
    require_admin(&user)?;
    const SQLITE_HEADER: &[u8] = b"SQLite format 3\0";
    if !body.starts_with(SQLITE_HEADER) {
        return Err(ApiError(AppError::validation("not a SQLite database file")));
    }
    let check_path = state.paths.data_dir.join("restore-upload-check.db");
    let write_path = check_path.clone();
    tokio::task::spawn_blocking(move || std::fs::write(&write_path, &body))
        .await
        .map_err(join_err)?
        .map_err(ApiError::from)?;
    let verify_path = check_path.clone();
    let verdict = tokio::task::spawn_blocking(move || Services::verify_db_file(&verify_path)).await;
    match verdict {
        Ok(Ok(result)) if result == "ok" => {}
        Ok(Ok(result)) => {
            let _ = std::fs::remove_file(&check_path);
            return Err(ApiError(AppError::validation(format!(
                "backup failed integrity check: {result}"
            ))));
        }
        Ok(Err(e)) => {
            let _ = std::fs::remove_file(&check_path);
            return Err(ApiError(e));
        }
        Err(e) => {
            let _ = std::fs::remove_file(&check_path);
            return Err(join_err(e));
        }
    }
    let dest = state.paths.data_dir.join("restore-pending.db");
    std::fs::rename(&check_path, &dest).map_err(ApiError::from)?;
    let _ = state.shutdown.send(true);
    Ok(Json(serde_json::json!({
        "status": "staged",
        "message": "Restore staged. The server is restarting; reopen it in a few seconds."
    })))
}

fn require_local_admin(user: &CurrentUser, headers: &HeaderMap) -> ApiResult<()> {
    require_admin(user)?;
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !is_loopback_host(host_without_port(host)) {
        return Err(ApiError(AppError::forbidden(
            "shutdown/restart is only allowed from this machine",
        )));
    }
    Ok(())
}

async fn quit(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
) -> ApiResult<impl IntoResponse> {
    require_local_admin(&user, &headers)?;
    let _ = state.shutdown.send(true);
    Ok(Json(serde_json::json!({ "status": "shutting down" })))
}

async fn restart(
    State(state): State<AppState>,
    Extension(user): Extension<CurrentUser>,
    headers: HeaderMap,
) -> ApiResult<impl IntoResponse> {
    require_local_admin(&user, &headers)?;
    let Some(exe) = state.restart_exe.clone() else {
        return Err(ApiError(AppError::conflict(
            "cannot locate own executable to restart",
        )));
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.args(&state.restart_args).arg("--restart-child");
    cmd.spawn()
        .map_err(|e| ApiError(AppError::conflict(format!("spawn replacement: {e}"))))?;
    let _ = state.shutdown.send(true);
    Ok(Json(serde_json::json!({ "status": "restarting" })))
}

#[cfg(test)]
mod tests {
    use super::{preferred_lan_ip, role_allowed};
    use axum::http::Method;

    #[test]
    fn preferred_lan_ip_is_none_or_a_usable_ipv4() {
        // Sandboxes without a default route legitimately get `None`.
        if let Some(ip) = preferred_lan_ip() {
            let parsed: std::net::Ipv4Addr = ip.parse().expect("ipv4 literal");
            assert!(!parsed.is_loopback() && !parsed.is_unspecified());
        }
    }

    #[test]
    fn medicine_listing_is_shared_and_clinician_has_pharmacy_access() {
        // The consultation prescription picker (clinician/nurse) and
        // the pharmacy desk both list the catalogue.
        for role in ["PHARMACY", "CLINICIAN", "NURSE", "ADMIN"] {
            assert!(
                role_allowed(role, "/api/v1/medicines", &Method::GET),
                "{role} should list medicines"
            );
        }
        // Clinicians hold the pharmacy area (catalogue writes, stock
        // receiving, the pending queue and dispensing included);
        // nurses can list for prescribing but stay off the pharmacy desk.
        for (path, method) in [
            ("/api/v1/medicines", Method::POST),
            ("/api/v1/stock-batches", Method::POST),
            ("/api/v1/stock-receipts", Method::POST),
            ("/api/v1/prescriptions", Method::GET),
            ("/api/v1/prescriptions/some-id/dispense", Method::POST),
        ] {
            assert!(
                role_allowed("CLINICIAN", path, &method),
                "CLINICIAN should access {method} {path}"
            );
            assert!(
                role_allowed("PHARMACY", path, &method),
                "PHARMACY should access {method} {path}"
            );
            assert!(
                !role_allowed("NURSE", path, &method),
                "NURSE should not access {method} {path}"
            );
        }
        // Creating a prescription on an encounter is consultation work.
        assert!(role_allowed(
            "CLINICIAN",
            "/api/v1/encounters/some-id/prescriptions",
            &Method::POST
        ));
        assert!(!role_allowed(
            "PHARMACY",
            "/api/v1/encounters/some-id/prescriptions",
            &Method::POST
        ));
    }
}
