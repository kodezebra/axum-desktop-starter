use std::sync::Arc;

use anyhow::anyhow;
use app_core::domain::{NewNote, UpdateNote};
use app_core::{CoreError, Services};
use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use tokio::sync::Notify;
use tracing::warn;

#[derive(Clone)]
pub struct AppState {
    pub services: Arc<Services>,
    pub shutdown: Arc<Notify>,
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/notes", get(list_notes).post(create_note))
        .route("/api/notes/{id}", get(get_note).put(update_note).delete(delete_note))
        .route("/api/system/quit", post(quit))
        .layer(middleware::from_fn(check_host))
        .with_state(state)
}

async fn check_host(headers: HeaderMap, request: axum::extract::Request, next: Next) -> Response {
    // Loopback bind alone does not stop DNS-rebinding from a malicious site:
    // only accept our own loopback host names.
    let ok = headers
        .get(axum::http::header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|host| {
            host == "localhost"
                || host.starts_with("localhost:")
                || host == "127.0.0.1"
                || host.starts_with("127.0.0.1:")
                || host == "[::1]"
                || host.starts_with("[::1]:")
        })
        .unwrap_or(false);
    if !ok {
        warn!("rejected request with unexpected Host header");
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "unexpected host" })),
        )
            .into_response();
    }
    next.run(request).await
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({
        "status": "ok",
        "appName": app_core::identity::APP_NAME,
        "version": env!("CARGO_PKG_VERSION"),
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
    let created = tokio::task::spawn_blocking(move || state.services.create_note(input))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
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
    let updated = tokio::task::spawn_blocking(move || state.services.update_note(id, input))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(Json(updated))
}

async fn delete_note(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<impl IntoResponse, ApiError> {
    tokio::task::spawn_blocking(move || state.services.delete_note(id))
        .await
        .map_err(|e| ApiError(anyhow!(e)))??;
    Ok(StatusCode::NO_CONTENT)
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
