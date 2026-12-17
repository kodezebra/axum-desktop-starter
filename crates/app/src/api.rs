use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::anyhow;
use app_core::domain::{ImportPayload, NewNote, NewUser, UpdateNote, UserPublic};
use app_core::{CoreError, Services};
use axum::{
    extract::{ConnectInfo, Extension, Path, Query, State},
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
    pub login_attempts: Arc<std::sync::Mutex<std::collections::HashMap<String, (u32, std::time::Instant)>>>,
    pub restart_exe: Option<std::path::PathBuf>,
    pub restart_args: Vec<String>,
}

/// Authenticated user attached to requests by the auth middleware.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionUser {
    pub id: String,
    pub username: String,
    pub display_name: String,
    pub role_name: String,
    pub permissions: Vec<String>,
}

impl From<&UserPublic> for SessionUser {
    fn from(u: &UserPublic) -> Self {
        Self {
            id: u.id.clone(),
            username: u.username.clone(),
            display_name: u.display_name.clone(),
            role_name: u.role_name.clone(),
            permissions: u.permissions.clone(),
        }
    }
}

fn require_permission(session: &SessionUser, permission: &str) -> Result<(), ApiError> {
    if session.permissions.iter().any(|p| p == permission) {
        Ok(())
    } else {
        Err(ApiError(anyhow!(CoreError::Forbidden(format!(
            "missing permission: {permission}"
        )))))
    }
}

async fn audit(
    state: &AppState,
    actor: Option<&SessionUser>,
    action: &str,
    entity: &str,
    entity_id: &str,
    detail: &str,
) {
    let services = state.services.clone();
    let actor_id = actor.map(|a| a.id.clone());
    let actor_name = actor.map(|a| a.username.clone()).unwrap_or_default();
    let action = action.to_string();
    let entity = entity.to_string();
    let entity_id = entity_id.to_string();
    let detail = detail.to_string();
    let _ = tokio::task::spawn_blocking(move || {
        services.record_audit(
            actor_id.as_deref(),
            &actor_name,
            &action,
            &entity,
            &entity_id,
            &detail,
        )
    })
    .await;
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
        .route("/api/auth/login", post(login))
        .route("/api/auth/logout", post(logout))
        .route("/api/auth/me", get(me))
        .route("/api/auth/setup", post(setup))
        .route("/api/auth/setup-status", get(setup_status))
        .route("/api/users", get(list_users).post(create_user))
        .route("/api/users/{id}", axum::routing::patch(update_user))
        .route("/api/roles", get(list_roles).post(create_role))
        .route("/api/roles/{id}/permissions", axum::routing::put(set_role_permissions))
        .route("/api/system/quit", post(quit))
        .route("/api/system/restart", post(restart))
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

    // Auth gate: everything except health and the auth endpoints themselves
    // requires a valid session cookie.
    let path = request.uri().path().to_string();
    let public = matches!(
        path.as_str(),
        "/api/health"
            | "/api/auth/login"
            | "/api/auth/setup"
            | "/api/auth/setup-status"
            | "/api/auth/logout"
    );
    if public {
        return next.run(request).await;
    }
    let token = headers
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|part| {
                let part = part.trim();
                part.strip_prefix("session=").map(str::to_string)
            })
        });
    let Some(token) = token else {
        return (
            StatusCode::UNAUTHORIZED,
            Json(serde_json::json!({ "error": "unauthorized" })),
        )
            .into_response();
    };
    let services = state.services.clone();
    let user = match tokio::task::spawn_blocking(move || services.user_for_token(&token)).await {
        Ok(Ok(Some(user))) => user,
        _ => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(serde_json::json!({ "error": "unauthorized" })),
            )
                .into_response();
        }
    };
    let mut request = request;
    request.extensions_mut().insert(SessionUser::from(&user));
    next.run(request).await
}

fn session_cookie_header(token: &str, max_age: u32) -> axum::http::HeaderValue {
    axum::http::HeaderValue::from_str(&format!(
        "session={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={max_age}"
    ))
    .unwrap_or_else(|_| axum::http::HeaderValue::from_static("session="))
}

fn login_response(user: &UserPublic, token: String) -> Response {
    (
        StatusCode::OK,
        [(axum::http::header::SET_COOKIE, session_cookie_header(&token, 43200))],
        Json(SessionUser::from(user)),
    )
        .into_response()
}

fn cookie_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get(axum::http::header::COOKIE)
        .and_then(|v| v.to_str().ok())
        .and_then(|cookies| {
            cookies.split(';').find_map(|part| {
                part.trim().strip_prefix("session=").map(str::to_string)
            })
        })
}

#[derive(Deserialize)]
pub struct LoginRequest {
    pub username: String,
    pub password: String,
}

async fn login(
    State(state): State<AppState>,
    Json(input): Json<LoginRequest>,
) -> Result<Response, ApiError> {
    let key = input.username.trim().to_lowercase();
    {
        let mut attempts = state.login_attempts.lock().unwrap();
        let entry = attempts.entry(key.clone()).or_insert((0, std::time::Instant::now()));
        if entry.1.elapsed() > std::time::Duration::from_secs(300) {
            *entry = (0, std::time::Instant::now());
        }
        if entry.0 >= 10 {
            return Err(ApiError(anyhow!(CoreError::TooManyRequests(
                "too many failed attempts, try again later".into()
            ))));
        }
    }
    let services = state.services.clone();
    let username = input.username.clone();
    let password = input.password.clone();
    let auth_result = tokio::task::spawn_blocking(move || services.authenticate(&username, &password)).await;
    let user = match auth_result {
        Ok(Ok(user)) => user,
        Ok(Err(e)) => {
            {
                let mut attempts = state.login_attempts.lock().unwrap();
                attempts.entry(key).or_insert((0, std::time::Instant::now())).0 += 1;
            }
            audit(&state, None, "login.failed", "user", "", &input.username).await;
            return Err(ApiError(anyhow!(e)));
        }
        Err(e) => return Err(ApiError(anyhow!(e))),
    };
    if let Ok(mut attempts) = state.login_attempts.lock() {
        attempts.remove(&user.username);
    }
    let services = state.services.clone();
    let user_id = user.id.clone();
    let token = tokio::task::spawn_blocking(move || services.create_session(&user_id))
        .await
        .map_err(|e| ApiError(anyhow!(e)))?
        .map_err(ApiError::from)?;
    let session = SessionUser::from(&user);
    audit(&state, Some(&session), "login.success", "user", &user.id, "").await;
    Ok(login_response(&user, token))
}

async fn logout(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> impl IntoResponse {
    if let Some(token) = cookie_token(&headers) {
        let services = state.services.clone();
        let _ = tokio::task::spawn_blocking(move || services.delete_session(&token)).await;
    }
    (
        StatusCode::OK,
        [(axum::http::header::SET_COOKIE, session_cookie_header("", 0))],
        Json(serde_json::json!({ "status": "logged out" })),
    )
}

async fn me(Extension(session): Extension<SessionUser>) -> impl IntoResponse {
    Json(session)
}

async fn setup_status(State(state): State<AppState>) -> Result<impl IntoResponse, ApiError> {
    let services = state.services.clone();
    let count = tokio::task::spawn_blocking(move || services.count_users())
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(serde_json::json!({ "needsSetup": count == 0 })))
}

async fn setup(
    State(state): State<AppState>,
    ConnectInfo(peer): ConnectInfo<std::net::SocketAddr>,
    Json(mut input): Json<NewUser>,
) -> Result<Response, ApiError> {
    if !peer.ip().is_loopback() {
        return Err(ApiError(anyhow!(CoreError::Forbidden(
            "initial setup is only allowed from this machine".into()
        ))));
    }
    let services = state.services.clone();
    let admin_role_id = tokio::task::spawn_blocking({
        let services = services.clone();
        move || {
            if services.count_users()? > 0 {
                return Err(CoreError::Forbidden("setup already complete".into()));
            }
            let roles = services.list_roles()?;
            roles
                .iter()
                .find(|r| r.name == "admin")
                .map(|r| r.id.clone())
                .ok_or_else(|| CoreError::Database("admin role missing".into()))
        }
    })
    .await
    .map_err(|e| ApiError(anyhow!(e)))??;
    input.role_id = admin_role_id;
    let user = tokio::task::spawn_blocking(move || services.create_user(input))
        .await
        .map_err(|e| ApiError(anyhow!(e)))?
        .map_err(ApiError::from)?;
    let services = state.services.clone();
    let user_id = user.id.clone();
    let token = tokio::task::spawn_blocking(move || services.create_session(&user_id))
        .await
        .map_err(|e| ApiError(anyhow!(e)))?
        .map_err(ApiError::from)?;
    let session = SessionUser::from(&user);
    audit(&state, Some(&session), "setup.admin_created", "user", &user.id, "").await;
    Ok(login_response(&user, token))
}

async fn list_users(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "users.manage")?;
    let services = state.services.clone();
    let users = tokio::task::spawn_blocking(move || services.list_users())
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(users))
}

async fn create_user(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Json(input): Json<NewUser>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "users.manage")?;
    let services = state.services.clone();
    let user = tokio::task::spawn_blocking(move || services.create_user(input))
        .await
        .map_err(|e| ApiError(anyhow!(e)))?
        .map_err(ApiError::from)?;
    audit(&state, Some(&session), "user.create", "user", &user.id, &user.username).await;
    Ok((StatusCode::CREATED, Json(user)))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateUserRequest {
    pub active: Option<bool>,
    pub role_id: Option<String>,
    pub password: Option<String>,
}

async fn update_user(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Path(id): Path<String>,
    Json(input): Json<UpdateUserRequest>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "users.manage")?;
    let services = state.services.clone();
    let target = id.clone();
    let updated = tokio::task::spawn_blocking(move || -> Result<UserPublic, CoreError> {
        let mut user = services
            .list_users()?
            .into_iter()
            .find(|u| u.id == target)
            .ok_or_else(|| CoreError::NotFound("user".into()))?;
        if let Some(role_id) = &input.role_id {
            user = services.set_user_role(&target, role_id)?;
        }
        if let Some(password) = &input.password {
            services.reset_password(&target, password)?;
        }
        if let Some(active) = input.active {
            user = services.set_user_active(&target, active)?;
        }
        Ok(user)
    })
    .await
    .map_err(|e| ApiError(anyhow!(e)))?
    .map_err(ApiError::from)?;
    audit(&state, Some(&session), "user.update", "user", &id, "").await;
    Ok(Json(updated))
}

async fn list_roles(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
) -> Result<impl IntoResponse, ApiError> {
    if !session.permissions.iter().any(|p| p == "users.manage" || p == "roles.manage") {
        return Err(ApiError(anyhow!(CoreError::Forbidden(
            "missing permission: roles.manage".into()
        ))));
    }
    let services = state.services.clone();
    let roles = tokio::task::spawn_blocking(move || services.list_roles())
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(serde_json::json!({
        "catalog": app_core::services::PERMISSION_CATALOG,
        "roles": roles,
    })))
}

#[derive(Deserialize)]
pub struct CreateRoleRequest {
    pub name: String,
}

async fn create_role(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Json(input): Json<CreateRoleRequest>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "roles.manage")?;
    let services = state.services.clone();
    let role = tokio::task::spawn_blocking(move || services.create_role(&input.name))
        .await
        .map_err(|e| ApiError(anyhow!(e)))?
        .map_err(ApiError::from)?;
    audit(&state, Some(&session), "role.create", "role", &role.id, &role.name).await;
    Ok((StatusCode::CREATED, Json(role)))
}

#[derive(Deserialize)]
pub struct SetPermissionsRequest {
    pub permissions: Vec<String>,
}

async fn set_role_permissions(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Path(id): Path<String>,
    Json(input): Json<SetPermissionsRequest>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "roles.manage")?;
    let services = state.services.clone();
    let role = tokio::task::spawn_blocking(move || services.set_role_permissions(&id, input.permissions))
        .await
        .map_err(|e| ApiError(anyhow!(e)))?
        .map_err(ApiError::from)?;
    audit(&state, Some(&session), "role.permissions", "role", &role.id, &role.name).await;
    Ok(Json(role))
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
    Extension(session): Extension<SessionUser>,
    Query(query): Query<SearchQuery>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "notes.read")?;
    let search = query.search;
    let notes = tokio::task::spawn_blocking(move || state.services.list_notes(search))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(notes))
}

async fn create_note(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Json(input): Json<NewNote>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "notes.create")?;
    let services = state.services.clone();
    let created = tokio::task::spawn_blocking(move || services.create_note(input))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    publish(&state, "note", &created.id, "created", None);
    audit(&state, Some(&session), "note.create", "note", &created.id, &created.title).await;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn get_note(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "notes.read")?;
    let note = tokio::task::spawn_blocking(move || state.services.get_note(id))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(note))
}

async fn update_note(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Path(id): Path<String>,
    Json(input): Json<UpdateNote>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "notes.edit")?;
    let services = state.services.clone();
    let updated = tokio::task::spawn_blocking(move || services.update_note(id, input))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    publish(&state, "note", &updated.id, "updated", None);
    audit(&state, Some(&session), "note.update", "note", &updated.id, &updated.title).await;
    Ok(Json(updated))
}

async fn delete_note(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "notes.delete")?;
    let event_id = id.clone();
    let services = state.services.clone();
    tokio::task::spawn_blocking(move || services.delete_note(id))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    publish(&state, "note", &event_id, "deleted", None);
    audit(&state, Some(&session), "note.delete", "note", &event_id, "").await;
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
    Extension(session): Extension<SessionUser>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "diagnostics.view")?;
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
    Extension(session): Extension<SessionUser>,
    Query(query): Query<LogsQuery>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "diagnostics.view")?;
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
        [(axum::http::header::CONTENT_TYPE, "text/plain; charset=utf-8")],
        text,
    ))
}

async fn backup(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
) -> Result<Response, ApiError> {
    require_permission(&session, "backup.create")?;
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
    Extension(session): Extension<SessionUser>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "backup.create")?;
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
    Extension(session): Extension<SessionUser>,
    Json(payload): Json<ImportPayload>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "import.apply")?;
    let services = state.services.clone();
    let preview = tokio::task::spawn_blocking(move || services.preview_import(payload))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(preview))
}

/// Apply a previously previewed import. Backs up first, always.
async fn import_apply(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    Json(payload): Json<ImportPayload>,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "import.apply")?;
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
    audit(&state, Some(&session), "import.apply", "import", "", &format!("created={} updated={} deleted={} skipped={}", report.creates, report.updates, report.deletes, report.skips)).await;
    Ok(Json(report))
}

/// Stage an uploaded database file. It takes effect on the next start
/// (this process shuts down; the pending file replaces app.db before the
/// new process opens it, after the current file is backed up).
async fn restore(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    body: axum::body::Bytes,
) -> Result<impl IntoResponse, ApiError> {
    require_permission(&session, "backup.restore")?;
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
    audit(&state, Some(&session), "backup.restore", "database", "", "staged").await;
    state.shutdown.notify_one();
    Ok(Json(serde_json::json!({
        "status": "staged",
        "message": "Restore staged. The server is restarting; reopen it in a few seconds."
    })))
}

fn require_local_admin(
    session: &SessionUser,
    headers: &HeaderMap,
) -> Result<(), ApiError> {
    require_permission(session, "diagnostics.view")?;
    let host = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if !is_loopback_host(host_without_port(host)) {
        return Err(ApiError(anyhow!(CoreError::Forbidden(
            "shutdown/restart is only allowed from this machine".into()
        ))));
    }
    Ok(())
}

async fn quit(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    require_local_admin(&session, &headers)?;
    audit(&state, Some(&session), "system.quit", "system", "", "").await;
    state.shutdown.notify_one();
    Ok(Json(serde_json::json!({ "status": "shutting down" })))
}

async fn restart(
    State(state): State<AppState>,
    Extension(session): Extension<SessionUser>,
    headers: HeaderMap,
) -> Result<impl IntoResponse, ApiError> {
    require_local_admin(&session, &headers)?;
    let Some(exe) = state.restart_exe.clone() else {
        return Err(ApiError(anyhow!(CoreError::Database(
            "cannot locate own executable to restart".into()
        ))));
    };
    let mut cmd = std::process::Command::new(exe);
    cmd.args(&state.restart_args).arg("--restart-child");
    // The replacement waits to acquire the single-instance lock (retrying
    // while this process still holds it), then takes over the same port.
    cmd.spawn()
        .map_err(|e| ApiError(anyhow!(CoreError::Database(format!("spawn replacement: {e}")))))?;
    audit(&state, Some(&session), "system.restart", "system", "", "").await;
    state.shutdown.notify_one();
    Ok(Json(serde_json::json!({ "status": "restarting" })))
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
                CoreError::Unauthorized(m) => (StatusCode::UNAUTHORIZED, m.as_str()),
                CoreError::Forbidden(m) => (StatusCode::FORBIDDEN, m.as_str()),
                CoreError::TooManyRequests(m) => (StatusCode::TOO_MANY_REQUESTS, m.as_str()),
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
